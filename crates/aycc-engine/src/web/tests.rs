use super::*;

fn fake(url: &Url, _: Duration, tag: Option<&str>) -> Result<Response<Body>, Failure> {
    assert!(tag.is_none());
    let (status, body) = match url.path() {
        "/robots.txt" => (
            200,
            "User-agent: *\nDisallow: /private\nAllow: /private/help",
        ),
        "/private/help" => (200, "public"),
        "/move" => (302, "never replay"),
        "/busy" => (429, "never replay"),
        _ => panic!("unexpected page"),
    };
    Ok(Response::builder()
        .status(status)
        .header("Content-Type", "text/plain; charset=utf-8")
        .body(Body::builder().data(body))
        .unwrap())
}

fn session() -> (Session, Url) {
    let seed = target("https://shop.example/private/help?category=1#top").unwrap();
    assert_eq!(seed.fragment(), None);
    let mut session = Session::new(
        &seed,
        Limits {
            max_requests: 3,
            max_bytes: 1024,
            max_concurrency: 1,
            max_duration: Duration::from_secs(2),
        },
    );
    session.send = fake;
    session.delay = Duration::ZERO;
    (session, seed)
}

#[test]
fn scope_and_robots_are_checked_before_page_access() {
    let (mut job, seed) = session();
    assert!(matches!(
        job.get(&target("https://another.example/").unwrap()),
        Err(Failure::Disallowed)
    ));
    assert_eq!(job.usage().requests, 0);
    assert!(matches!(
        job.get(&seed.join("/private").unwrap()),
        Err(Failure::Disallowed)
    ));
    assert_eq!(job.usage().requests, 1);
    let page = job.get(&seed).unwrap();
    assert_eq!(page.body, b"public");
    assert_eq!(page.media_type, "text/plain");
    assert_eq!(job.usage().requests, 2);
    assert!(job.usage().bytes > 6);
}

#[test]
fn errors_and_budget_limits_never_produce_a_page() {
    for (path, status) in [("/move", 302), ("/busy", 429)] {
        let (mut job, seed) = session();
        assert!(
            matches!(job.get(&seed.join(path).unwrap()), Err(Failure::Status(n)) if n == status)
        );
        assert_eq!(job.usage().requests, 2);
    }
    let (mut job, seed) = session();
    job.limits.max_bytes = 1;
    assert!(matches!(
        job.get(&seed),
        Err(Failure::Limit(Resource::Bytes))
    ));
    assert_eq!(job.usage().requests, 1);
    let (mut job, seed) = session();
    job.limits.max_requests = 1;
    assert!(matches!(
        job.get(&seed),
        Err(Failure::Limit(Resource::Requests))
    ));
    let (mut job, seed) = session();
    job.delay = Duration::from_secs(10);
    assert!(matches!(
        job.get(&seed),
        Err(Failure::Limit(Resource::Duration))
    ));
    assert_eq!(job.usage().requests, 1);
}

#[test]
fn unavailable_or_denied_robots_is_not_permission() {
    let (mut job, seed) = session();
    job.send = |url, _, _| {
        assert_eq!(url.path(), "/robots.txt");
        Ok(Response::builder()
            .status(403)
            .body(Body::builder().data("denied"))
            .unwrap())
    };
    assert!(matches!(job.get(&seed), Err(Failure::Status(403))));
    assert_eq!(job.usage().requests, 1);
    let (mut job, seed) = session();
    job.send = |url, time, tag| {
        if url.path() == "/robots.txt" {
            Ok(Response::builder()
                .status(404)
                .body(Body::builder().data(""))
                .unwrap())
        } else {
            fake(url, time, tag)
        }
    };
    assert_eq!(job.get(&seed).unwrap().body, b"public");
    assert_eq!(job.usage().requests, 2);
}

#[test]
fn revalidation_requires_robots_an_exact_tag_and_room_for_decoding() {
    fn conditional(
        url: &Url,
        timeout: Duration,
        tag: Option<&str>,
    ) -> Result<Response<Body>, Failure> {
        if url.path() == "/robots.txt" {
            return fake(url, timeout, tag);
        }
        let mut response = Response::builder().header("ETag", "\"v1\"");
        if let Some(tag) = tag {
            assert_eq!(tag, "\"v1\"");
            response = response.status(304).header("X-Robots-Tag", "nofollow");
        } else {
            response = response.header("Cache-Control", "public, max-age=0");
        }
        Ok(response
            .body(Body::builder().data(if tag.is_none() { "current" } else { "" }))
            .unwrap())
    }
    let (mut first, seed) = session();
    first.send = conditional;
    let prior = first.get(&seed).unwrap();
    let (mut second, _) = session();
    second.send = conditional;
    let cached = second.revalidate(&seed, Some(prior)).unwrap();
    assert_eq!(second.usage().requests, 2);
    assert_eq!(first.usage().bytes, second.usage().bytes);
    assert!(cached.validator.as_ref().unwrap().revalidated);
    assert_eq!(cached.body, b"current");
    assert!(!cached.follow);
    let (mut tight, _) = session();
    tight.send = conditional;
    tight.limits.max_bytes = first.usage().bytes - 1;
    assert!(matches!(
        tight.revalidate(&seed, Some(cached)),
        Err(Failure::Limit(Resource::Bytes))
    ));
}

#[test]
fn retention_is_explicit_and_bad_304_responses_are_not_hits() {
    for (key, value) in [
        ("cache-control", "PRIVATE"),
        ("cache-control", "no-store"),
        ("vary", "Accept"),
        ("X-Robots-Tag", "noarchive"),
        ("set-cookie", "test"),
        ("etag", "\"duplicate\""),
    ] {
        let r = Response::builder()
            .header("Cache-Control", "public")
            .header("ETag", "\"valid\"")
            .header(key, value)
            .body(())
            .unwrap();
        assert!(permitted_tag(r.headers(), false).is_none());
    }
    for (cc, tag) in [("max-age=0", "\"v1\""), ("public", "W/\"v1\"")] {
        let r = Response::builder()
            .header("Cache-Control", cc)
            .header("ETag", tag)
            .body(())
            .unwrap();
        assert!(permitted_tag(r.headers(), false).is_none());
    }
    for path in ["/mismatch", "/nonempty", "/revoked", "/unsolicited"] {
        let (mut job, seed) = session();
        job.send = |url, timeout, tag| {
            if url.path() == "/robots.txt" {
                return fake(url, timeout, tag);
            }
            Ok(Response::builder()
                .status(304)
                .header(
                    "ETag",
                    if url.path() == "/mismatch" {
                        "\"v2\""
                    } else {
                        "\"v1\""
                    },
                )
                .header(
                    "Cache-Control",
                    if url.path() == "/revoked" {
                        "no-store"
                    } else {
                        "public"
                    },
                )
                .body(Body::builder().data(if url.path() == "/nonempty" {
                    "invalid"
                } else {
                    ""
                }))
                .unwrap())
        };
        let prior = (path != "/unsolicited").then(|| Document {
            media_type: "text/plain".into(),
            body: b"never serve".to_vec(),
            follow: true,
            validator: Some(Validator {
                tag: "\"v1\"".into(),
                captured_at: SystemTime::now(),
                revalidated: false,
            }),
        });
        assert!(matches!(
            job.revalidate(&seed.join(path).unwrap(), prior),
            Err(Failure::Status(304))
        ));
    }
}

#[test]
fn deny_non_public_and_ambiguous_targets() {
    for input in [
        "http://shop.example",
        "file:///foo",
        "https://localhost",
        "https://a.local",
        "https://a.example:8443",
        "https://user:pass@shop.example",
        "https://127.1",
        "https://[::1]",
        "https://169.254.169.254",
        "https://0x7f000001",
    ] {
        assert!(target(input).is_err());
    }
    for ip in [
        "0.0.0.0",
        "127.0.0.1",
        "10.0.0.1",
        "100.64.0.1",
        "192.168.0.1",
        "169.254.169.254",
        "198.18.0.1",
        "192.0.2.1",
        "224.0.0.1",
        "::1",
    ] {
        assert!(!public_address(ip.parse().unwrap()));
    }
}
