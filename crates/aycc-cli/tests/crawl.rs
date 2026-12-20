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
