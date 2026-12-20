use std::process::{Command, Output};

fn aycc(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aycc"))
        .args(args)
        .output()
        .expect("run the workspace binary")
}

#[test]
fn help_describes_the_available_options() {
    for flag in ["--help", "-h"] {
        let output = aycc(&[flag]);
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        let help = String::from_utf8(output.stdout).unwrap();
        assert!(help.contains("Usage: aycc"));
        assert!(help.contains("--help"));
        assert!(help.contains("--version"));
    }
}

#[test]
fn version_matches_the_cli_package() {
    for flag in ["--version", "-V"] {
        let output = aycc(&[flag]);
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        assert_eq!(
            output.stdout,
            concat!("aycc ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
        );
    }
}

#[test]
fn missing_unknown_and_extra_arguments_are_usage_errors() {
    for args in [&[][..], &["--unknown"], &["--help", "unexpected"]] {
        let output = aycc(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("Usage: aycc")
        );
    }
}
