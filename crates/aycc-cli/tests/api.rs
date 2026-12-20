use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use serde_json::{Value, json};
use ureq::Agent;

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn loopback_jobs_use_the_cli_policy_and_reject_files_and_remote_origins() {
    let mut server = Server(
        Command::new(env!("CARGO_BIN_EXE_aycc"))
            .args(["serve", "--offline", "--port", "0"])
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut line = String::new();
    BufReader::new(server.0.stderr.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let address = line.trim().strip_prefix("AYCC listening on ").unwrap();
    assert!(address.starts_with("http://127.0.0.1:"));
    let client: Agent = Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(5)))
        .http_status_as_error(false)
        .build()
        .into();
    let response = client.get(format!("{address}/health")).call().unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let mut home = client.get(format!("{address}/")).call().unwrap();
    assert_eq!(home.status(), 200);
    let policy = home.headers()["content-security-policy"].to_str().unwrap();
    assert!(policy.contains("connect-src 'self'") && policy.contains("frame-ancestors 'none'"));
    assert!(
        home.body_mut()
            .read_to_string()
            .unwrap()
            .contains("Crawl workspace")
    );
    for (asset, media) in [
        ("app.css", "text/css"),
        ("app.mjs", "text/javascript"),
        ("aycc.mjs", "text/javascript"),
        ("mark.svg", "image/svg+xml"),
        ("dm-sans.woff2", "font/woff2"),
    ] {
        let response = client.get(format!("{address}/{asset}")).call().unwrap();
        assert_eq!(response.headers()["content-type"], media);
    }
    assert_eq!(
        client
            .get(format!("{address}/Cargo.toml"))
            .call()
            .unwrap()
            .status(),
        404
    );
    let post = |body: Value, origin: &str| {
        let mut response = client
            .post(format!("{address}/v1/crawl"))
            .header("Content-Type", "application/json")
            .header("Origin", origin)
            .send(body.to_string().as_bytes())
            .unwrap();
        let text = response.body_mut().read_to_string().unwrap();
        assert!(!text.contains("private-marker"));
        (
            response.status().as_u16(),
            serde_json::from_str::<Value>(&text).unwrap(),
        )
    };
    let url = "https://store.example/?private-marker";
    let input = json!({"url":url, "document":{"media_type":"text/html",
        "body":include_str!("../../../tests/fixtures/web/shop.html")}, "fields":["name","price"]});
    let (status, data) = post(input.clone(), address);
    assert_eq!(status, 200);
    assert_eq!(data["requests"], 0);
    assert_eq!(data["source_mode"], "imported");
    assert_eq!(data["pages"][0]["records"][1]["name"], "Teh Melati");
    assert_eq!(post(input.clone(), "https://other.example").0, 403);
    assert_eq!(post(json!({"url":url}), address).0, 403);
    let mut small = input;
    small["max_bytes"] = json!(20);
    let (status, error) = post(small, address);
    assert_eq!(status, 422);
    assert_eq!(error["requests"], 0);
    assert!(error.get("pages").is_none());
    for invalid in [
        json!({"url":"http://127.0.0.1/"}),
        json!({"url":url,"input":"private-marker"}),
        json!({"url":url,"output":"private-marker"}),
        json!({"url":url,"document":null}),
        json!({"url":url,"max_pages":1001}),
        json!({"url":url,"fields":["price"],"prompt":"get names"}),
    ] {
        assert!(matches!(post(invalid, address).0, 400 | 422));
    }
    let oversized =
        json!({"url":url,"document":{"media_type":"text/html","body":"x".repeat(5 * 1024 * 1024)}});
    assert_eq!(post(oversized, address).0, 413);
}
