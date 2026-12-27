//! Escaneo desde la consola, sin ventana: `cargo run --release --example escanear [--todo]`

use gamevault::{control::ScanControl, scan, types::ScanOptions};

fn main() {
    let options = ScanOptions {
        include_heavy_folders: std::env::args().any(|a| a == "--todo"),
        ..Default::default()
    };
    // Los iconos van aparte para no tocar los datos de la app.
    let icons = std::env::temp_dir().join("gamevault-escanear");
    let started = std::time::Instant::now();
    let r = scan::run(&options, &ScanControl::default(), &icons, &|p| {
        // El analisis completo informa varias veces por segundo.
        if !p.phase.starts_with("Analizando") {
            eprintln!("{:>6} ms  {}", started.elapsed().as_millis(), p.phase);
        }
    });
    println!("{}", serde_json::to_string_pretty(&r).unwrap());
    eprintln!("{} juegos, {} pesados, {} ms", r.games.len(), r.heavy_items.len(), r.duration_ms);
    for e in &r.errors {
        eprintln!("[{}] {}", e.source, e.message);
    }
}
