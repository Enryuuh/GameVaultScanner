//! Escaneo desde la consola, sin ventana: `cargo run --release --example escanear [--todo]`

use gamevault::{control::ScanControl, scan, types::ScanOptions};

fn main() {
    let options = ScanOptions {
        include_heavy_folders: std::env::args().any(|a| a == "--todo"),
        ..Default::default()
    };
    let r = scan::run(&options, &ScanControl::default(), &|_| {});
    println!("{}", serde_json::to_string_pretty(&r).unwrap());
    eprintln!("{} juegos, {} pesados, {} ms", r.games.len(), r.heavy_items.len(), r.duration_ms);
    for e in &r.errors {
        eprintln!("[{}] {}", e.source, e.message);
    }
}
