//! Ajustes y ultimo escaneo, en `%APPDATA%\gamevault-scanner` (la misma carpeta que la v1).

use std::io;
use std::path::{Path, PathBuf};
use std::{env, fs};

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::types::{AppSettings, LoadedSettings, Recovered, ScanResults, SCAN_RESULTS_VERSION};

const BACKUP: &str = "settings.copia.json";
const DAMAGED: &str = "settings.dañado.json";

const CURRENT: &str = "cache.json";
/// Busqueda anterior, para contar que ha cambiado.
const BASELINE: &str = "anterior.json";
const BASELINE_AGE: u64 = 12 * 60 * 60 * 1000;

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

    /// Iconos sacados de los ejecutables.
    pub fn icons(&self) -> PathBuf {
        self.dir.join("iconos")
    }

    /// Lo ya consultado sobre que juegos piden SSD.
    pub fn requirements(&self) -> PathBuf {
        self.dir.join("requisitos.json")
    }

    pub fn settings(&self) -> AppSettings {
        read(&self.dir.join("settings.json")).unwrap_or_default()
    }

    /// Para el arranque: si el archivo esta danado lo repara con la copia.
    pub fn load_settings(&self) -> LoadedSettings {
        let file = self.dir.join("settings.json");
        if let Some(settings) = read(&file) {
            // Los ajustes de una version anterior aun no tienen copia.
            if !self.dir.join(BACKUP).exists() {
                let _ = write(&self.dir.join(BACKUP), &settings);
            }
            return LoadedSettings { settings, recovered: None };
        }
        // Que no exista es lo normal la primera vez. Ilegible, se aparta sin borrarlo: puede
        // tener carpetas que el usuario quiera copiar a mano.
        if !file.exists() {
            return LoadedSettings::default();
        }
        let copy: Option<AppSettings> = read(&self.dir.join(BACKUP));
        let recovered = Some(if copy.is_some() { Recovered::Backup } else { Recovered::Defaults });
        let settings = copy.unwrap_or_default();
        if fs::rename(&file, self.dir.join(DAMAGED)).is_ok() {
            let _ = write(&file, &settings);
        }
        LoadedSettings { settings, recovered }
    }

    /// Dos escrituras seguidas y no a la vez: un corte solo puede estropear una.
    pub fn save_settings(&self, settings: &AppSettings) -> io::Result<()> {
        write(&self.dir.join("settings.json"), settings)?;
        write(&self.dir.join(BACKUP), settings)
    }

    /// Ultimo escaneo, sin lo que se haya desinstalado o borrado desde entonces.
    pub fn results(&self) -> Option<ScanResults> {
        let mut r = self.raw(CURRENT)?;
        r.games.retain(|g| Path::new(&g.path).exists());
        r.heavy_items.retain(|g| Path::new(&g.path).exists());
        Some(r)
    }

    /// El resultado anterior se conserva para comparar, salvo que sea de hace un rato: buscar
    /// dos veces seguidas no debe borrar lo que ha cambiado desde ayer.
    pub fn save_results(&self, results: &ScanResults) -> io::Result<()> {
        if let Some(mut last) = self.raw(CURRENT) {
            let is_old = results.scanned_at.saturating_sub(last.scanned_at) >= BASELINE_AGE;
            if is_old || self.raw(BASELINE).is_none() {
                last.heavy_items.clear();
                write(&self.dir.join(BASELINE), &last)?;
            }
        }
        write(&self.dir.join(CURRENT), results)
    }

    /// La busqueda con la que comparar y la ultima, tal como se guardaron.
    pub fn last_two(&self) -> Option<(ScanResults, ScanResults)> {
        Some((self.raw(BASELINE)?, self.raw(CURRENT)?))
    }

    fn raw(&self, name: &str) -> Option<ScanResults> {
        read(&self.dir.join(name)).filter(|r: &ScanResults| r.version == SCAN_RESULTS_VERSION)
    }

    pub fn clear_results(&self) -> io::Result<()> {
        for name in [CURRENT, BASELINE] {
            match fs::remove_file(self.dir.join(name)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }
}

pub fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Escribe aparte y renombra: un corte a mitad no deja el archivo roto.
pub fn write<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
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
    fn unos_ajustes_danados_se_recuperan_de_la_copia() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| dir.path().join(name);
        let store = Store::at(dir.path().into());
        // La primera vez no hay archivo, y eso no es un fallo.
        assert_eq!(store.load_settings().recovered, None);

        // Los de una version anterior no traen copia: se hace al cargarlos.
        fs::write(file("settings.json"), r#"{"theme":"dark"}"#).unwrap();
        store.load_settings();
        fs::write(file("settings.json"), r#"{"theme":"da"#).unwrap();
        let loaded = store.load_settings();
        assert_eq!((loaded.settings.theme, loaded.recovered), (Theme::Dark, Some(Recovered::Backup)));
        assert_eq!(fs::read_to_string(file(DAMAGED)).unwrap(), r#"{"theme":"da"#);
        // Ya esta arreglado: no vuelve a avisar.
        assert_eq!(store.load_settings().recovered, None);

        fs::write(file("settings.json"), "").unwrap();
        fs::write(file(BACKUP), "tampoco").unwrap();
        let loaded = store.load_settings();
        assert_eq!((loaded.settings.theme, loaded.recovered), (Theme::System, Some(Recovered::Defaults)));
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
    fn conserva_la_busqueda_anterior_para_comparar() {
        const HOUR: u64 = 60 * 60 * 1000;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().into());
        let save = |hours: u64| {
            store
                .save_results(&ScanResults {
                    version: SCAN_RESULTS_VERSION,
                    games: vec![],
                    heavy_items: vec![DetectedGame::new("X", r"C:\X", 1, Platform::Other)],
                    heavy_scanned_at: None,
                    disks: vec![],
                    scanned_at: hours * HOUR,
                    duration_ms: 1,
                    errors: vec![],
                })
                .unwrap();
            store.last_two().map(|(a, b)| (a.scanned_at / HOUR, b.scanned_at / HOUR, a.heavy_items.len()))
        };
        assert_eq!(save(100), None);
        assert_eq!(save(101), Some((100, 101, 0)));
        // Repetir la busqueda no pierde con que comparar.
        assert_eq!(save(102), Some((100, 102, 0)));
        assert_eq!(save(120), Some((102, 120, 0)));
        assert_eq!(save(121), Some((102, 121, 0)));
        store.clear_results().unwrap();
        assert!(store.last_two().is_none() && !dir.path().join(BASELINE).exists());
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
