//! Orquesta un escaneo completo.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rayon::prelude::*;

use crate::control::ScanControl;
use crate::scanners::{custom, Ctx, SOURCES};
use crate::types::*;
use crate::walk::{heavy_items, HeavyProgress, HeavyRoot};
use crate::{disks, paths};

/// Parte de la barra que ocupan las fuentes cuando ademas hay analisis completo.
const SOURCES_SHARE: f64 = 0.05;

const HEAVY_TICK: Duration = Duration::from_millis(150);

pub fn run(options: &ScanOptions, ctl: &ScanControl, report: &(dyn Fn(ScanProgress) + Sync)) -> ScanResults {
    let started = Instant::now();
    let send = |phase: String, fraction: f64, detail: Option<String>, level: Level| {
        report(ScanProgress { phase, fraction, detail, level })
    };

    send("Leyendo discos".into(), 0.0, None, Level::Info);
    let disks = disks::list();

    let active: Vec<_> = SOURCES.iter().filter(|s| options.enabled(s.platform)).collect();
    let steps = active.len() + usize::from(!options.scan_paths.is_empty());
    let share = if options.include_heavy_folders { SOURCES_SHARE } else { 1.0 };
    let done = AtomicUsize::new(0);
    let step = |name: &str, found: usize, errors: &[ScanError]| {
        let n = done.fetch_add(1, Ordering::SeqCst) + 1;
        let fraction = n as f64 / steps.max(1) as f64 * share;
        match errors.first() {
            Some(e) => send(name.into(), fraction, Some(e.message.clone()), Level::Error),
            None => send(name.into(), fraction, Some(count(found, "juego", "juegos")), Level::Info),
        }
    };

    // Un fallo, incluso un panic, afecta solo a su fuente.
    let guarded = |name: &str, scan: &dyn Fn(&Ctx) -> Result<Vec<DetectedGame>, String>| {
        let ctx = Ctx::new(ctl, &disks);
        let result = catch_unwind(AssertUnwindSafe(|| scan(&ctx)))
            .unwrap_or_else(|_| Err("Error interno al leer esta fuente".into()));
        let mut errors: Vec<ScanError> = Vec::new();
        let games = result.unwrap_or_else(|message| {
            errors.push(ScanError { source: name.into(), message });
            Vec::new()
        });
        errors.extend(ctx.into_warnings().into_iter().map(|message| ScanError { source: name.into(), message }));
        step(name, games.len(), &errors);
        (games, errors)
    };

    let mut parts: Vec<_> = active
        .par_iter()
        .map(|s| guarded(s.name, &|ctx| (s.scan)(ctx).map(|games| without_steam_copies(s.platform, games))))
        .collect();
    if !options.scan_paths.is_empty() {
        parts.push(guarded("Carpetas propias", &|ctx| Ok(custom::scan(ctx, &options.scan_paths))));
    }

    let mut errors = Vec::new();
    let mut found = Vec::new();
    for (games, failed) in parts {
        found.extend(games);
        errors.extend(failed);
    }
    let games = deduplicate(found);

    let mut heavy = Vec::new();
    if options.include_heavy_folders && !ctl.cancelled() {
        match run_heavy(options, &disks, &games, ctl, &send) {
            Ok(items) => heavy = items,
            Err(message) => errors.push(ScanError { source: "Análisis completo".into(), message }),
        }
    }

    ScanResults {
        version: SCAN_RESULTS_VERSION,
        games,
        heavy_items: heavy,
        disks,
        scanned_at: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
        duration_ms: started.elapsed().as_millis() as u64,
        errors,
        cancelled: ctl.cancelled(),
    }
}

fn run_heavy(
    options: &ScanOptions,
    disks: &[DiskInfo],
    games: &[DetectedGame],
    ctl: &ScanControl,
    send: &(dyn Fn(String, f64, Option<String>, Level) + Sync),
) -> Result<Vec<DetectedGame>, String> {
    // Solo discos fijos reales: recorrer red o nube tardaria horas.
    let fixed: Vec<_> = disks.iter().filter(|d| d.drive_type == DriveType::Fixed).collect();
    let roots: Vec<_> = fixed
        .iter()
        .map(|d| HeavyRoot { path: format!("{}\\", d.drive), physical_disk: d.physical_disk })
        .collect();
    let used: u64 = fixed.iter().map(|d| d.used_bytes).sum();
    let known = games.iter().map(|g| paths::key(&g.path)).collect();

    let progress = HeavyProgress::default();
    let finished = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !finished.load(Ordering::Relaxed) {
                std::thread::sleep(HEAVY_TICK);
                let seen = progress.bytes.load(Ordering::Relaxed) as f64 / used.max(1) as f64;
                let current = progress.current.lock().unwrap().clone();
                let fraction = SOURCES_SHARE + (1.0 - SOURCES_SHARE) * seen.min(0.99);
                send("Analizando todo el disco".into(), fraction, Some(current), Level::Info);
            }
        });
        let result = catch_unwind(AssertUnwindSafe(|| {
            heavy_items(&roots, options.heavy_min_bytes, &known, ctl, &progress)
        }));
        finished.store(true, Ordering::Relaxed);
        result.unwrap_or_else(|_| Err("Error interno durante el análisis".into()))
    })
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Los juegos de EA o Ubisoft comprados en Steam se registran tambien en esas tiendas. Son
/// de Steam: si no se quitan, reaparecen con otra tienda al apagar Steam en Ajustes.
fn without_steam_copies(source: Platform, mut games: Vec<DetectedGame>) -> Vec<DetectedGame> {
    if source != Platform::Steam {
        games.retain(|g| !paths::key(&g.path).contains(r"\steamapps\common\"));
    }
    games
}

/// Una carpeta, una fila. Entre fuentes gana la tienda frente a la lista generica, que
/// ademas se descarta si contiene un juego ya detectado o esta dentro de uno.
fn deduplicate(found: Vec<DetectedGame>) -> Vec<DetectedGame> {
    // `found` llega en el orden de SOURCES, que es tambien el de prioridad.
    let mut by_path: HashMap<String, DetectedGame> = HashMap::new();
    for game in found {
        by_path.entry(paths::key(&game.path)).or_insert(game);
    }

    let specific: Vec<String> =
        by_path.iter().filter(|(_, g)| g.platform != Platform::Other).map(|(k, _)| k.clone()).collect();
    by_path.retain(|key, game| {
        game.platform != Platform::Other
            || !specific.iter().any(|s| paths::is_inside(s, key) || paths::is_inside(key, s))
    });

    let mut games: Vec<_> = by_path.into_values().collect();
    games.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then_with(|| a.name.cmp(&b.name)));
    games
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(name: &str, path: &str, platform: Platform) -> DetectedGame {
        DetectedGame::new(name, path, 1, platform)
    }

    #[test]
    fn la_tienda_gana_a_la_lista_generica() {
        let games = deduplicate(vec![
            game("FC 26", r"F:\Steam\common\FC 26", Platform::Steam),
            game("EA SPORTS FC", r"f:/steam/common/fc 26/", Platform::Ea),
            game("Biblioteca", r"F:\Steam", Platform::Other),
            game("Bin", r"F:\Steam\common\FC 26\bin", Platform::Other),
            game("LoL", r"C:\Riot Games\League of Legends", Platform::Other),
        ]);
        let mut names: Vec<_> = games.iter().map(|g| g.name.as_str()).collect();
        names.sort();
        assert_eq!(names, ["FC 26", "LoL"]);
    }

    #[test]
    fn un_juego_de_steam_no_vuelve_por_otra_tienda() {
        let found = |platform| {
            let games = vec![
                game("FC 26", r"F:\SteamLibrary\SteamApps\common\FC 26", platform),
                game("Anno 1800", r"D:\Ubisoft\Anno 1800", platform),
            ];
            without_steam_copies(platform, games).len()
        };
        assert_eq!((found(Platform::Steam), found(Platform::Ea), found(Platform::Ubisoft)), (2, 1, 1));
    }

    #[test]
    fn todo_apagado_no_encuentra_nada_ni_falla() {
        let options = ScanOptions {
            platform_toggles: SOURCES.iter().map(|s| (s.platform, false)).collect(),
            ..Default::default()
        };
        let r = run(&options, &ScanControl::default(), &|_| {});
        assert!(r.games.is_empty() && r.errors.is_empty() && !r.cancelled && !r.disks.is_empty());
    }

    #[test]
    fn carpeta_propia_inexistente_se_avisa() {
        let options = ScanOptions {
            platform_toggles: SOURCES.iter().map(|s| (s.platform, false)).collect(),
            scan_paths: vec![r"C:\no-existe-gamevault".into()],
            ..Default::default()
        };
        let r = run(&options, &ScanControl::default(), &|_| {});
        assert_eq!(r.errors.len(), 1);
        assert_eq!(r.errors[0].source, "Carpetas propias");
    }

    #[test]
    fn cancelado_antes_de_empezar_termina() {
        let ctl = ScanControl::default();
        ctl.cancel();
        let options = ScanOptions { include_heavy_folders: true, ..Default::default() };
        assert!(run(&options, &ctl, &|_| {}).cancelled);
    }
}
