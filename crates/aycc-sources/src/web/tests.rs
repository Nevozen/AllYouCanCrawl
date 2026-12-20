use super::*;

fn page(html: &str) -> Document {
    Document {
        body: html.as_bytes().to_vec(),
        media_type: "text/html".into(),
        follow: true,
        validator: None,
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
fn prompt_does_not_guess_prices_or_interpret_record_values_as_instructions() {
    let mut request = Request::new("https://shop.example/").unwrap();
    request.projection = Projection::from_prompt(None, "ambil harga").unwrap();
    let input = br#"{"a":{"harga":10},"b":{"price":20}}"#;
    assert!(replay(&request, "application/json", input).is_err());
    let input = br#"{"note":"show id","id":100,"harga":0}"#;
    let result = replay(&request, "application/json", input).unwrap();
    assert_eq!(result.pages[0].records[0].len(), 1);
    assert_eq!(result.pages[0].records[0]["price"], 0);
}

#[test]
fn schema_distinguishes_missing_null_and_mixed_types_without_coercion() {
    let mut request = Request::new("https://shop.example/").unwrap();
    request.infer = true;
    let json = br#"{"payload":{"rows":[{"n":0,"x":false},{"n":"0","x":null},{"n":1.5}]}}"#;
    let report = replay(&request, "application/json", json).unwrap();
    let schema = report.schema.unwrap();
    assert_eq!(schema.rows, 3);
    assert_eq!(schema.fields["x"].missing, 1);
    assert_eq!(schema.fields["x"].nulls, 1);
    assert_eq!(
        schema.fields["n"].types.iter().copied().collect::<Vec<_>>(),
        ["integer", "number", "string"]
    );
    assert!(replay(&request, "application/json", br#"{"a":[{}],"b":[{}]}"#).is_err());
    let html = include_bytes!("../../../../tests/fixtures/web/shop.html");
    let report = replay(&request, "text/html", html).unwrap();
    assert_eq!(report.schema.unwrap().fields["image"].missing, 1);
    assert_eq!(report.pages[0].records[1]["price"], "12000");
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
fn next_links_skip_navigation_and_reject_ambiguous_or_external_continuations() {
    let mut request = Request::new("https://shop.example/list").unwrap();
    request.max_pages = 5;
    request.pagination = Pagination::new(Some("a[rel=next]"), None).unwrap();
    let (pages, limited) = collect(&request, |url| {
        Ok(match url.query() {
            None => page(r#"<a href="/other">ignored</a><a rel="next" href="?p=2">More</a>"#),
            Some("p=2") => page("<h1>Last</h1>"),
            _ => panic!("unexpected destination"),
        })
    })
    .unwrap();
    assert_eq!(pages.len(), 2);
    assert!(!limited);
    for html in [
        r#"<a rel="next" href="//other.example/">"#,
        r#"<a rel="next" href="/list">"#,
        r#"<a rel="next" href="/1"></a><a rel="next" href="/2"></a>"#,
    ] {
        assert!(collect(&request, |_| Ok(page(html))).is_err());
    }
}

#[test]
fn json_next_url_respects_the_page_cap_and_missing_is_not_the_end() {
    let mut request = Request::new("https://shop.example/list").unwrap();
    request.max_pages = 2;
    request.pagination = Pagination::new(Some("/next"), None).unwrap();
    let json = |s: &str| Document {
        media_type: "application/json".into(),
        ..page(s)
    };
    let (pages, limited) = collect(&request, |url| {
        Ok(json(if url.query().is_none() {
            r#"{"next":"?p=2"}"#
        } else {
            r#"{"next":"?p=3"}"#
        }))
    })
    .unwrap();
    assert_eq!(pages.len(), 2);
    assert!(limited);
    for body in [
        r#"{"next":"https://other.example/list"}"#,
        "{}",
        r#"{"next":true}"#,
    ] {
        assert!(collect(&request, |_| Ok(json(body))).is_err());
    }
}

#[test]
fn cursor_is_a_single_query_value_and_does_not_leak_into_provenance() {
    let mut request = Request::new("https://shop.example/list?lang=id&after=old").unwrap();
    request.max_pages = 3;
    request.projection = Projection::new(Some("/items"), &[]).unwrap();
    request.pagination = Pagination::new(Some("/next"), Some("after")).unwrap();
    let mut count = 0;
    let (pages, limited) = collect(&request, |url| {
        count += 1;
        let next = if count == 1 {
            Some("secret&extra=1")
        } else {
            assert_eq!(url.query(), Some("lang=id&after=secret%26extra%3D1"));
            None
        };
        Ok(Document {
            body: serde_json::json!({"items":[{"id":count}], "next":next})
                .to_string()
                .into_bytes(),
            media_type: "application/json".into(),
            follow: true,
            validator: None,
        })
    })
    .unwrap();
    assert_eq!(count, 2);
    assert!(!limited);
    assert_eq!(pages[1].records[0]["id"], 2);
    assert!(!serde_json::to_string(&pages).unwrap().contains("secret"));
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
