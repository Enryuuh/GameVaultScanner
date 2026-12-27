//! Ajustes y ultimo escaneo, en `%APPDATA%\gamevault-scanner` (la misma carpeta que la v1).

use std::io;
use std::path::{Path, PathBuf};
use std::{env, fs};

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::types::{AppSettings, ScanResults, SCAN_RESULTS_VERSION};

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new() -> Self {
        Self::at(PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join("gamevault-scanner"))
    }

    pub fn at(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn settings(&self) -> AppSettings {
        read(&self.dir.join("settings.json")).unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &AppSettings) -> io::Result<()> {
        write(&self.dir.join("settings.json"), settings)
    }

    /// Ultimo escaneo, sin lo que se haya desinstalado o borrado desde entonces.
    pub fn results(&self) -> Option<ScanResults> {
        let mut r: ScanResults = read(&self.dir.join("cache.json"))?;
        if r.version != SCAN_RESULTS_VERSION {
            return None;
        }
        r.games.retain(|g| Path::new(&g.path).exists());
        r.heavy_items.retain(|g| Path::new(&g.path).exists());
        Some(r)
    }

    pub fn save_results(&self, results: &ScanResults) -> io::Result<()> {
        write(&self.dir.join("cache.json"), results)
    }

    pub fn clear_results(&self) -> io::Result<()> {
        match fs::remove_file(self.dir.join("cache.json")) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Escribe aparte y renombra: un corte a mitad no deja el archivo roto.
fn write<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{DetectedGame, Platform, Theme};

    #[test]
    fn lee_los_ajustes_de_la_version_electron() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("settings.json"),
            r#"{"scanPaths":["D:\\Juegos"],"platformToggles":{"steam":true,"ea":false},"includeHeavyFolders":true,"heavyMinBytes":5368709120}"#,
        )
        .unwrap();
        let store = Store::at(dir.path().into());
        let mut s = store.settings();
        assert_eq!(s.scan_paths, [r"D:\Juegos"]);
        assert_eq!(s.platform_toggles[&Platform::Ea], false);
        assert_eq!((s.include_heavy_folders, s.heavy_min_bytes, s.theme), (true, 5 << 30, Theme::System));

        s.theme = Theme::Dark;
        store.save_settings(&s).unwrap();
        assert_eq!(store.settings().theme, Theme::Dark);
    }

    #[test]
    fn lo_desinstalado_desaparece_al_volver_a_cargar() {
        let dir = tempfile::tempdir().unwrap();
        let juego = dir.path().join("Juego");
        fs::create_dir(&juego).unwrap();
        let store = Store::at(dir.path().join("datos"));
        let found = |p: &Path| DetectedGame::new("X", &p.to_string_lossy(), 1, Platform::Other);
        store
            .save_results(&ScanResults {
                version: SCAN_RESULTS_VERSION,
                games: vec![found(&juego), found(&dir.path().join("Quitado"))],
                heavy_items: vec![],
                heavy_scanned_at: None,
                disks: vec![],
                scanned_at: 1,
                duration_ms: 1,
                errors: vec![],
            })
            .unwrap();
        assert_eq!(store.results().unwrap().games.len(), 1);
        store.clear_results().unwrap();
        assert!(store.results().is_none());
    }

    #[test]
    fn cache_antigua_o_rota_se_descarta() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().into());
        assert!(store.results().is_none());
        store.clear_results().unwrap();
        fs::write(dir.path().join("cache.json"), r#"{"version":3,"games":[]}"#).unwrap();
        assert!(store.results().is_none());
        fs::write(dir.path().join("cache.json"), "{").unwrap();
        assert!(store.results().is_none());
    }
}
