use std::process::{Command, Output};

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
