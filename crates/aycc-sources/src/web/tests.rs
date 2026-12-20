use super::*;

fn page(html: &str) -> Document {
    Document {
        body: html.as_bytes().to_vec(),
        media_type: "text/html".into(),
        follow: true,
    }
}

fn graph(url: &Url) -> Result<Document, Failure> {
    Ok(match url.path() {
        "/" => page(
            r##"<base href="/items/"><a href="a">A</a><a href="a#x">same</a>
            <a href="../items/b">B</a><a href="#x">top</a><a href="https://other.example/">offsite</a>
            <a href="http://shop.example/">downgrade</a><a download href="/file">download</a>
            <a rel="external NOFOLLOW" href="/no">denied</a>"##,
        ),
        "/items/a" => page(r#"<a href="/">loop</a><a href="/c">C</a>"#),
        "/items/b" => {
            page(r#"<meta name="robots" content="noindex,nofollow"><a href="/no">skip</a>"#)
        }
        "/c" => Document {
            follow: false,
            ..page(r#"<a href="/no">skip</a>"#)
        },
        _ => panic!("unexpected destination"),
    })
}

#[test]
fn json_rows_are_all_required_and_errors_are_redacted() {
    let mut request = Request::new("https://shop.example/").unwrap();
    request.projection = Projection::new(Some("/rows"), &["price".into()]).unwrap();
    for raw in [
        "payload-marker",
        "{}",
        r#"{"rows":[]}"#,
        r#"{"rows":[{"price":0},1]}"#,
        r#"{"rows":[{"price":0},{"price":null,"token":"payload-marker"}]}"#,
    ] {
        let err = replay(&request, "application/vnd.shop+json", raw.as_bytes()).unwrap_err();
        assert!(!err.to_string().contains("payload-marker"));
        assert_eq!(err.usage.requests, 0);
    }
    assert!(Projection::new(Some("items"), &[]).is_err());
    assert!(Projection::new(None, &["x=/price~3".into()]).is_err());
}

#[test]
fn link_scope_cycles_order_and_limits() {
    let mut request = Request::new("https://shop.example/").unwrap();
    for (count, depth, expected, limited) in [
        (1, 4, 1, false),
        (2, 4, 2, true),
        (10, 1, 3, true),
        (10, 4, 4, false),
    ] {
        request.max_pages = count;
        request.max_depth = depth;
        let (pages, truncated) = collect(&request, graph).unwrap();
        assert_eq!(truncated, limited);
        let urls: Vec<_> = pages
            .iter()
            .map(|p| p.url.trim_start_matches("https://shop.example"))
            .collect();
        assert_eq!(urls, &["/", "/items/a", "/items/b", "/c"][..expected]);
    }
}

#[test]
fn later_page_failure_discards_the_entire_result() {
    let mut request = Request::new("https://shop.example/").unwrap();
    request.max_pages = 5;
    let result = collect(&request, |url| {
        if url.path() == "/" {
            graph(url)
        } else {
            Err(Failure::Status(429))
        }
    });
    assert_eq!(result.unwrap_err(), Failure::Status(429));
}
