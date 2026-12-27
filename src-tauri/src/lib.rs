mod changes;
mod cleanup;
pub mod control;
mod disks;
mod icons;
mod job;
mod leftovers;
mod moves;
mod others;
mod paths;
mod registry;
mod requirements;
pub mod scan;
mod scanners;
mod storage;
pub mod types;
mod uninstall;
mod vdf;
mod walk;

use std::path::Path;

use tauri::async_runtime::spawn_blocking;
use tauri::ipc::Channel;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

use job::Job;
use storage::Store;
use types::*;

type Scan = Job<ScanResults>;

/// Las portadas viven fuera de la app: se autoriza cada archivo concreto, nada mas.
fn allow_covers(app: &AppHandle, results: &ScanResults) {
    let scope = app.asset_protocol_scope();
    for image in results.games.iter().flat_map(|g| [&g.cover, &g.hero]).flatten() {
        let _ = scope.allow_file(Path::new(image));
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    spawn_blocking(f).await.map_err(|e| e.to_string())
}

/// Devuelve `None` si se detuvo.
#[tauri::command]
async fn start_scan(
    app: AppHandle,
    scan: State<'_, Scan>,
    options: ScanOptions,
    on_progress: Channel<ScanProgress>,
) -> Result<Option<ScanResults>, String> {
    let results = scan
        .run(move |ctl| {
            let store = Store::new();
            let mut results = scan::run(&options, ctl, &store.icons(), &|p| {
                if !ctl.cancelled() {
                    let _ = on_progress.send(p);
                }
            });
            // Una busqueda detenida esta a medias: no sustituye a la ultima buena.
            if ctl.cancelled() {
                return results;
            }
            if let Some(last) = store.results() {
                scan::keep_heavy(&mut results, last);
            }
            if let Err(e) = store.save_results(&results) {
                let message = format!("No se pudo guardar el resultado: {e}");
                results.errors.push(ScanError { source: "Guardado".into(), message });
            }
            icons::keep_only(&results.games, &store.icons());
            results
        })
        .await?;
    if let Some(r) = &results {
        allow_covers(&app, r);
    }
    Ok(results)
}

#[tauri::command]
fn cancel_scan(scan: State<Scan>) {
    scan.cancel();
}

#[tauri::command]
fn pause_scan(scan: State<Scan>) {
    scan.pause();
}

#[tauri::command]
fn resume_scan(scan: State<Scan>) {
    scan.resume();
}

#[tauri::command]
async fn get_disks() -> Result<Vec<DiskInfo>, String> {
    blocking(disks::list).await
}

#[tauri::command]
async fn load_results(app: AppHandle) -> Result<Option<ScanResults>, String> {
    let results = blocking(|| Store::new().results()).await?;
    if let Some(r) = &results {
        allow_covers(&app, r);
    }
    Ok(results)
}

/// Va aparte de la busqueda: una carpeta temporal descuidada tarda mas en medirse que todos
/// los juegos juntos.
#[tauri::command]
async fn find_cleanup() -> Result<Vec<CleanupItem>, String> {
    blocking(|| {
        let store = Store::new();
        let toggles = store.settings().platform_toggles;
        let games = store.results().map(|r| r.games).unwrap_or_default();
        cleanup::find(&|platform| toggles.get(&platform).copied().unwrap_or(true), &games)
    })
    .await?
}

/// Recorre el disco entero: solo cuando se pide.
#[tauri::command]
async fn other_files(drive: String) -> Result<Vec<OtherItem>, String> {
    blocking(move || others::breakdown(&drive, &Store::new().results().map(|r| r.games).unwrap_or_default())).await?
}

/// `None` si aun no hay dos busquedas que comparar.
#[tauri::command]
async fn find_changes() -> Result<Option<Changes>, String> {
    blocking(|| Store::new().last_two().map(|(before, now)| changes::compare(&before, &now, &changes::created))).await
}

/// Sin permiso en Ajustes no consulta nada ni sugiere nada.
#[tauri::command]
async fn find_moves() -> Result<MoveReport, String> {
    blocking(|| {
        let store = Store::new();
        if !store.settings().check_requirements {
            return MoveReport::default();
        }
        let games = store.results().map(|r| r.games).unwrap_or_default();
        let disks = disks::list();
        let on_fixed = |g: &DetectedGame| disks.iter().any(|d| d.drive == g.drive && d.media.is_some());
        let movable: Vec<_> = games.iter().filter(|g| moves::is_movable(g) && on_fixed(g)).collect();
        let now = scan::now_ms();
        let (needs, error) = requirements::resolve(&store.requirements(), &movable, now, &requirements::fetch);
        MoveReport {
            moves: moves::suggest(&movable, &disks, &needs, now),
            unknown: movable
                .iter()
                .filter(|g| needs.get(&paths::key(&g.path)) == Some(&Need::Unknown))
                .map(|g| g.name.clone())
                .collect(),
            error,
        }
    })
    .await
}

#[tauri::command]
async fn clear_results() -> Result<(), String> {
    blocking(|| Store::new().clear_results()).await?.map_err(|e| e.to_string())
}

#[tauri::command]
async fn load_settings() -> Result<LoadedSettings, String> {
    blocking(|| Store::new().load_settings()).await
}

#[tauri::command]
async fn save_settings(settings: AppSettings) -> Result<(), String> {
    blocking(move || Store::new().save_settings(&settings)).await?.map_err(|e| e.to_string())
}

#[tauri::command]
async fn csv_format() -> Result<CsvFormat, String> {
    blocking(registry::csv_format).await
}

#[tauri::command]
async fn open_path(path: String) -> Result<(), String> {
    blocking(move || uninstall::open_path(&path)).await?
}

#[tauri::command]
async fn uninstall_game(game: DetectedGame) -> Result<UninstallResult, String> {
    blocking(move || uninstall::uninstall(&game)).await
}

#[tauri::command]
async fn select_folder(app: AppHandle) -> Result<Option<String>, String> {
    let picked = blocking(move || {
        app.dialog().file().set_title("Elige una carpeta con juegos").blocking_pick_folder()
    })
    .await?;
    Ok(picked.map(|p| paths::clean(&p.to_string())))
}

/// Pregunta donde guardar y escribe. Devuelve la ruta, o `None` si se cancela.
#[tauri::command]
async fn export_file(app: AppHandle, name: String, content: String) -> Result<Option<String>, String> {
    blocking(move || {
        let extension = name.rsplit('.').next().unwrap_or_default().to_string();
        let picked = app
            .dialog()
            .file()
            .set_file_name(&name)
            .add_filter(extension.to_uppercase(), &[extension.as_str()])
            .blocking_save_file();
        let Some(path) = picked.and_then(|p| p.into_path().ok()) else { return Ok(None) };
        std::fs::write(&path, content).map_err(|e| format!("No se pudo guardar: {e}"))?;
        Ok(Some(path.to_string_lossy().into_owned()))
    })
    .await?
}

fn focus(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| focus(app)))
        .plugin(tauri_plugin_dialog::init())
        .manage(Scan::default())
        // La ventana nace oculta para no ensenar un fogonazo en blanco.
        .on_page_load(|webview, payload| {
            match payload.event() {
                // Si la pagina se recarga, nadie podria ver ni detener la busqueda anterior.
                PageLoadEvent::Started => webview.state::<Scan>().cancel(),
                PageLoadEvent::Finished => {
                    let _ = webview.window().show();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            start_scan,
            cancel_scan,
            pause_scan,
            resume_scan,
            get_disks,
            load_results,
            find_cleanup,
            other_files,
            find_changes,
            find_moves,
            clear_results,
            load_settings,
            save_settings,
            open_path,
            uninstall_game,
            select_folder,
            export_file,
            csv_format
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar GameVault Scanner");
}
