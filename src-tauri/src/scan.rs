//! Orquesta un escaneo completo.

use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rayon::prelude::*;

use crate::control::ScanControl;
use crate::scanners::{custom, known, minecraft, Ctx, SOURCES};
use crate::types::*;
use crate::walk::{heavy_items, HeavyProgress, HeavyRoot};
use crate::{disks, icons, paths, registry};

/// Parte de la barra que ocupan las fuentes cuando ademas hay analisis completo.
const SOURCES_SHARE: f64 = 0.05;

const HEAVY_TICK: Duration = Duration::from_millis(150);

/// `icons_dir` es donde se guardan los iconos sacados de los ejecutables.
pub fn run(
    options: &ScanOptions,
    ctl: &ScanControl,
    icons_dir: &Path,
    report: &(dyn Fn(ScanProgress) + Sync),
) -> ScanResults {
    let started = Instant::now();
    let send = |phase: String, fraction: f64, detail: Option<String>, level: Level| {
        report(ScanProgress { phase, fraction, detail, level })
    };

    send("Leyendo discos".into(), 0.0, None, Level::Info);
    let disks = disks::list();

    let (active, off): (Vec<_>, Vec<_>) = SOURCES.iter().partition(|s| options.enabled(s.platform));
    let with_known = options.enabled(Platform::Other);
    let steps = active.len() + usize::from(!options.scan_paths.is_empty()) + usize::from(with_known);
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
        let ctx = Ctx::new(ctl, &disks).with_icons(icons_dir);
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
    let mut games = deduplicate(found);
    if with_known {
        // Lo ultimo: solo aporta lo que ninguna otra fuente haya visto.
        let hidden = || {
            let ctx = Ctx::new(ctl, &disks).without_sizes();
            off.par_iter().flat_map(|s| (s.scan)(&ctx).unwrap_or_default()).collect()
        };
        let (more, failed) = guarded("Otros juegos abiertos", &|ctx| Ok(known::scan(ctx, &games, &hidden)));
        games.extend(more);
        errors.extend(failed);
        sort(&mut games);
    }
    if games.iter().any(|g| g.cover.is_none()) && !ctl.cancelled() {
        icons::fill(&mut games, &registry::installed(), icons_dir);
    }
    minecraft::share_cover(&mut games);

    let mut heavy = None;
    if options.include_heavy_folders && !ctl.cancelled() {
        match run_heavy(options, &disks, &games, ctl, &send) {
            Ok(items) => heavy = Some(items),
            Err(message) => errors.push(ScanError { source: "Análisis completo".into(), message }),
        }
    }

    let scanned_at = now_ms();
    ScanResults {
        version: SCAN_RESULTS_VERSION,
        games,
        heavy_scanned_at: heavy.is_some().then_some(scanned_at),
        heavy_items: heavy.unwrap_or_default(),
        disks,
        scanned_at,
        duration_ms: started.elapsed().as_millis() as u64,
        errors,
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Una busqueda sin analisis completo conserva el ultimo que hubo, salvo lo que ahora ya
/// sale como juego.
pub fn keep_heavy(results: &mut ScanResults, last: ScanResults) {
    if results.heavy_scanned_at.is_some() {
        return;
    }
    let games = folders(&results.games);
    results.heavy_scanned_at = last.heavy_scanned_at;
    results.heavy_items = last.heavy_items;
    results.heavy_items.retain(|item| {
        let key = paths::key(&item.path);
        !games.iter().any(|g| *g == key || paths::is_inside(&key, g))
    });
}

/// Claves de todas las carpetas que pertenecen a algun juego.
pub fn folders(games: &[DetectedGame]) -> HashSet<String> {
    games
        .iter()
        .flat_map(|g| [Some(&g.path), g.workshop.as_ref().map(|w| &w.path)])
        .flatten()
        .map(|path| paths::key(path))
        .collect()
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
    let known = folders(games);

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
    sort(&mut games);
    games
}

fn sort(games: &mut [DetectedGame]) {
    games.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then_with(|| a.name.cmp(&b.name)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search(options: &ScanOptions, ctl: &ScanControl) -> ScanResults {
        let icons = tempfile::tempdir().unwrap();
        run(options, ctl, icons.path(), &|_| {})
    }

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
        let r = search(&options, &ScanControl::default());
        assert!(r.games.is_empty() && r.errors.is_empty() && !r.disks.is_empty());
        assert_eq!(r.heavy_scanned_at, None);
    }

    #[test]
    fn carpeta_propia_inexistente_se_avisa() {
        let options = ScanOptions {
            platform_toggles: SOURCES.iter().map(|s| (s.platform, false)).collect(),
            scan_paths: vec![r"C:\no-existe-gamevault".into()],
            ..Default::default()
        };
        let r = search(&options, &ScanControl::default());
        assert_eq!(r.errors.len(), 1);
        assert_eq!(r.errors[0].source, "Carpetas propias");
    }

    #[test]
    fn cancelado_antes_de_empezar_termina() {
        let ctl = ScanControl::default();
        ctl.cancel();
        let options = ScanOptions { include_heavy_folders: true, ..Default::default() };
        assert!(search(&options, &ctl).heavy_items.is_empty());
    }

    #[test]
    fn buscar_sin_analisis_conserva_el_anterior() {
        let results = |games: &[&str], heavy: &[&str], at: Option<u64>| ScanResults {
            version: SCAN_RESULTS_VERSION,
            games: games.iter().map(|p| game("juego", p, Platform::Steam)).collect(),
            heavy_items: heavy.iter().map(|p| game("carpeta", p, Platform::Other)).collect(),
            heavy_scanned_at: at,
            disks: vec![],
            scanned_at: 9,
            duration_ms: 1,
            errors: vec![],
        };
        let kept = |r: &ScanResults| r.heavy_items.iter().map(|i| i.path.clone()).collect::<Vec<_>>();
        let last = || results(&[], &[r"D:\Videos", r"D:\Nuevo\datos", r"D:\Taller\10"], Some(5));

        // Lo que ahora pertenece a un juego, tambien por su Workshop, sale de la lista.
        let mut normal = results(&[r"D:\Nuevo"], &[], None);
        normal.games[0].workshop = Some(Workshop { path: r"D:\Taller\10".into(), size_bytes: 1 });
        keep_heavy(&mut normal, last());
        assert_eq!((kept(&normal), normal.heavy_scanned_at), (vec![r"D:\Videos".to_string()], Some(5)));

        // Un analisis nuevo manda, aunque no encuentre nada.
        let mut full = results(&[], &[], Some(9));
        keep_heavy(&mut full, last());
        assert_eq!((kept(&full).len(), full.heavy_scanned_at), (0, Some(9)));
    }
}
