pub mod control;
mod disks;
mod paths;
mod registry;
pub mod scan;
mod scanners;
mod storage;
pub mod types;
mod uninstall;
mod vdf;
mod walk;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::async_runtime::spawn_blocking;
use tauri::ipc::Channel;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

use control::ScanControl;
use storage::Store;
use types::*;

#[derive(Default)]
struct Scan {
    ctl: Arc<ScanControl>,
    running: Arc<AtomicBool>,
}

/// Libera el turno aunque el escaneo termine mal.
struct Turn(Arc<AtomicBool>);

impl Drop for Turn {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Las portadas viven fuera de la app: se autoriza cada archivo concreto, nada mas.
fn allow_covers(app: &AppHandle, results: &ScanResults) {
    let scope = app.asset_protocol_scope();
    for cover in results.games.iter().filter_map(|g| g.cover.as_deref()) {
        let _ = scope.allow_file(Path::new(cover));
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    spawn_blocking(f).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn start_scan(
    app: AppHandle,
    scan: State<'_, Scan>,
    options: ScanOptions,
    on_progress: Channel<ScanProgress>,
) -> Result<ScanResults, String> {
    if scan.running.swap(true, Ordering::SeqCst) {
        return Err("Ya hay un escaneo en marcha".into());
    }
    let turn = Turn(scan.running.clone());
    let ctl = scan.ctl.clone();
    ctl.begin();

    let results = blocking(move || {
        let _turn = turn;
        let mut results = scan::run(&options, &ctl, &|p| {
            let _ = on_progress.send(p);
        });
        // Un escaneo cancelado esta a medias: no sustituye al ultimo bueno.
        if !results.cancelled {
            if let Err(e) = Store::new().save_results(&results) {
                let message = format!("No se pudo guardar el resultado: {e}");
                results.errors.push(ScanError { source: "Guardado".into(), message });
            }
        }
        results
    })
    .await?;
    allow_covers(&app, &results);
    Ok(results)
}

#[tauri::command]
fn cancel_scan(scan: State<Scan>) {
    scan.ctl.cancel();
}

#[tauri::command]
fn pause_scan(scan: State<Scan>) {
    scan.ctl.pause();
}

#[tauri::command]
fn resume_scan(scan: State<Scan>) {
    scan.ctl.resume();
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

#[tauri::command]
async fn clear_results() -> Result<(), String> {
    blocking(|| Store::new().clear_results()).await?.map_err(|e| e.to_string())
}

#[tauri::command]
async fn load_settings() -> Result<AppSettings, String> {
    blocking(|| Store::new().settings()).await
}

#[tauri::command]
async fn save_settings(settings: AppSettings) -> Result<(), String> {
    blocking(move || Store::new().save_settings(&settings)).await?.map_err(|e| e.to_string())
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
            if payload.event() == PageLoadEvent::Finished {
                let _ = webview.window().show();
            }
        })
        .invoke_handler(tauri::generate_handler![
            start_scan,
            cancel_scan,
            pause_scan,
            resume_scan,
            get_disks,
            load_results,
            clear_results,
            load_settings,
            save_settings,
            open_path,
            uninstall_game,
            select_folder,
            export_file
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar GameVault Scanner");
}
