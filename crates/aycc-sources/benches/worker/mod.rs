use std::io::{self, Write};
use std::time::Instant;

use serde_json::{Value, json};

pub fn wait(expected: &str) {
    let mut line = String::new();
    io::stdin().read_line(&mut line).expect("benchmark input");
    assert_eq!(line.trim(), expected);
}

pub fn measure(trial: impl FnOnce() -> Value) {
    println!("ready");
    io::stdout().flush().unwrap();
    wait("go");
    let started = Instant::now();
    let mut metrics = trial();
    metrics["elapsed_s"] = json!(started.elapsed().as_secs_f64());
    println!("{metrics}");
    io::stdout().flush().unwrap();
    wait("done");
}
