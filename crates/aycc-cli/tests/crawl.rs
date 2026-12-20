use std::process::{Command, Output};

const SHOP: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/web/shop.html"
);

fn aycc(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aycc"))
        .arg("crawl")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn crawl_help_and_bad_destinations_need_no_network() {
    let help = aycc(&["--help"]);
    assert!(help.status.success());
    assert!(
        String::from_utf8(help.stdout)
            .unwrap()
            .contains("--max-bytes")
    );
    for args in [
        &[][..],
        &["http://example.org?key=private-marker"],
        &["https://private-marker@example.org/"],
        &["https://127.0.0.1/"],
        &["https://example.org/", "--max-bytes", "0"],
        &["https://example.org/", "--timeout", "301"],
        &["https://example.org/", "--max-pages", "0"],
        &["https://example.org/", "--max-pages", "1001"],
    ] {
        let out = aycc(args);
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert!(
            !String::from_utf8(out.stderr)
                .unwrap()
                .contains("private-marker")
        );
    }
}

#[test]
fn live_cache_is_opt_in_and_not_an_offline_source() {
    for flags in [
        &["--input", SHOP, "--incremental"][..],
        &["--render", "--incremental"],
        &["--cache-dir", "unused"],
    ] {
        let mut args = vec!["https://store.example/"];
        args.extend(flags);
        let output = aycc(&args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn rendering_is_opt_in_and_does_not_expand_the_network_scope() {
    let out = aycc(&[
        "https://store.example/",
        "--input",
        SHOP,
        "--wait-for",
        "article",
    ]);
    assert_eq!(out.status.code(), Some(2));
    let out = aycc(&["https://store.example/", "--render", "--max-pages", "2"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("0 requests")
    );
    let out = aycc(&[
        "https://store.example/",
        "--input",
        SHOP,
        "--render",
        "--wait-for",
        "[",
    ]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
#[ignore = "requires the optional Playwright Chromium installation"]
fn browser_executes_inline_dom_updates_without_subresource_access() {
    let input = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/web/dynamic.html"
    );
    let args = [
        "https://store.example/",
        "--input",
        input,
        "--css",
        "status=main",
    ];
    let plain = aycc(&args);
    assert!(String::from_utf8(plain.stdout).unwrap().contains("Pending"));
    let mut rendered = args.to_vec();
    rendered.extend(["--render", "--wait-for", ".ready"]);
    let output = aycc(&rendered);
    assert!(output.status.success(), "{output:?}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["requests"], 0);
    assert_eq!(report["pages"][0]["records"][0]["status"], "Ready offline");
    assert!(report["pages"][0]["rendered_bytes"].as_u64().unwrap() > 0);
    rendered.extend(["--timeout", "1"]);
    rendered[7] = ".will-not-exist";
    let error = aycc(&rendered);
    assert!(!error.status.success());
    assert!(error.stdout.is_empty());
}

#[test]
fn indonesian_and_english_prompts_use_real_fields_and_no_remote_model() {
    let input = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/web/menu.json"
    );
    let run = |prompt: &str| {
        aycc(&[
            "https://store.example/",
            "--input",
            input,
            "--prompt",
            prompt,
        ])
    };
    let local = run("Ambil semua nama produk, harga dan ketersediaan stok");
    assert!(local.status.success(), "{local:?}");
    assert_eq!(
        local.stdout,
        run("Extract product names, prices and stock").stdout
    );
    let report: serde_json::Value = serde_json::from_slice(&local.stdout).unwrap();
    assert_eq!(
        report["pages"][0]["records"][0],
        serde_json::json!({"name":"Kopi Susu","price":18000,"stock":0})
    );
    assert_eq!(report["requests"], 0);
    let unsupported = aycc(&[
        "https://store.example/",
        "--prompt",
        "ambil nama tanpa harga",
    ]);
    assert_eq!(unsupported.status.code(), Some(2));
    assert!(unsupported.stdout.is_empty());
}

#[test]
fn nested_json_rows_preserve_zero_and_false() {
    let input = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/web/menu.json"
    );
    let output = aycc(&[
        "https://store.example/",
        "--input",
        input,
        "--items",
        "/data/items",
        "--fields",
        "name,price=/offer/price,stock,available",
    ]);
    assert!(output.status.success(), "{output:?}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["requests"], 0);
    assert_eq!(
        report["pages"][0]["records"][0],
        serde_json::json!({
            "name": "Kopi Susu", "price": 18000, "stock": 0, "available": false
        })
    );
}

#[test]
fn css_and_xpath_stay_aligned_with_each_product() {
    let result = aycc(&[
        "https://store.example/",
        "--input",
        SHOP,
        "--row",
        ".product",
        "--css",
        "name=.name",
        "--xpath",
        "price=number(.//span)",
        "--css",
        "link=a::attr(href)",
    ]);
    assert!(result.status.success(), "{result:?}");
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    let rows = report["pages"][0]["records"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["name"], "Kopi Susu");
    assert_eq!(rows[1]["price"], 12000.0);
    assert_eq!(rows[0]["link"], "https://store.example/kopi");
    let result = aycc(&[
        "https://store.example/",
        "--input",
        SHOP,
        "--row-xpath",
        "//article",
        "--xpath",
        "sku=@data-id",
        "--css",
        "image=img::attr(src)",
    ]);
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
    assert!(
        String::from_utf8(result.stderr)
            .unwrap()
            .contains("row 2, column 1")
    );
}

#[test]
fn invalid_duplicate_and_ambiguous_fields_fail_closed() {
    for flags in [
        &["--css", "name=["][..],
        &["--xpath", "price=//["],
        &["--css", "x=h1", "--xpath", "x=//h2"],
    ] {
        let mut args = vec!["https://store.example/"];
        args.extend(flags);
        assert_eq!(aycc(&args).status.code(), Some(2));
    }
    let result = aycc(&[
        "https://store.example/",
        "--input",
        SHOP,
        "--css",
        "name=.name",
    ]);
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
}

#[test]
fn html_replay_is_deterministic_and_does_not_fetch_resources() {
    let args = ["https://store.example/menu/?query=marker", "--input", SHOP];
    let out = aycc(&args);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, aycc(&args).stdout);
    let data: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["source_mode"], "imported");
    assert_eq!(data["requests"], 0);
    assert_eq!(data["pages"][0]["url"], "https://store.example/menu/");
    assert!(data["pages"][0]["captured_at"].is_null());
    let row = &data["pages"][0]["records"][0];
    assert_eq!(row["title"], "Kedai Pagi & Co.");
    assert_eq!(row["description"], "Katalog minuman");
    assert_eq!(row["language"], "id");
    assert_eq!(
        row["images"][0]["src"],
        "https://store.example/menu/kopi.jpg"
    );
    assert_eq!(row["tables"][0][1][1], "250");
    let text = row["text"].as_str().unwrap();
    assert!(text.contains("Kopi Susu") && !text.contains("Hidden") && !text.contains("Dynamic"));
    let out = aycc(&[args[0], "--input", SHOP, "--max-bytes", "16"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
}
