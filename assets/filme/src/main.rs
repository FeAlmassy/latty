mod stats;

use std::{env, fs, process::ExitCode};

use stats::Summary;

fn main() -> ExitCode {
    let path = env::args().nth(1);
    let path = path.unwrap_or("data/latency.csv".into());
    let Ok(text) = fs::read_to_string(&path) else {
        eprintln!("não achei {path}");
        return ExitCode::FAILURE;
    };
    let times = text
        .lines()
        .skip(1)
        .filter_map(|l| l.split(',').nth(1)?.parse().ok());
    let s = Summary::new(times);

    println!("{} pedidos", s.len());
    println!("p50  {:>6.1} ms", s.percentile(0.50));
    println!("p95  {:>6.1} ms", s.percentile(0.95));

    ExitCode::SUCCESS
}
