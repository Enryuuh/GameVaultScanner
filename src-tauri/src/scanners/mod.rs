//! Un modulo por fuente. Cada uno localiza los datos en el sistema y delega la
//! interpretacion en funciones puras, que son las que llevan pruebas.

pub mod battlenet;
pub mod custom;
pub mod ea;
pub mod emulators;
pub mod epic;
pub mod gog;
pub mod known;
pub mod minecraft;
pub mod other;
pub mod steam;
pub mod ubisoft;
pub mod xbox;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use windows::core::GUID;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    SHGetKnownFolderPath, FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_LocalAppData,
    FOLDERID_LocalAppDataLow, FOLDERID_ProgramData, FOLDERID_RoamingAppData, KF_FLAG_DEFAULT,
};

use crate::control::ScanControl;
use crate::paths;
use crate::registry::{self, Installed};
use crate::types::{DetectedGame, DiskInfo, Platform};

pub struct Ctx<'a> {
    pub ctl: &'a ScanControl,
    pub disks: &'a [DiskInfo],
    installed: OnceLock<Vec<Installed>>,
    played: OnceLock<Vec<String>>,
    /// Donde se guardan los iconos sacados de los `.exe`. Sin carpeta no se sacan.
    icons: Option<&'a Path>,
    /// Apagado cuando solo interesa donde estan los juegos.
    measure: bool,
    warnings: Mutex<Vec<String>>,
}

impl<'a> Ctx<'a> {
    pub fn new(ctl: &'a ScanControl, disks: &'a [DiskInfo]) -> Self {
        Self {
            ctl,
            disks,
            installed: OnceLock::new(),
            played: OnceLock::new(),
            icons: None,
            measure: true,
            warnings: Mutex::new(Vec::new()),
        }
    }

    pub fn with_icons(self, dir: &'a Path) -> Self {
        Self { icons: Some(dir), ..self }
    }

    pub fn without_sizes(self) -> Self {
        Self { measure: false, ..self }
    }

    #[cfg(test)]
    pub fn with_installed(ctl: &'a ScanControl, installed: Vec<Installed>) -> Self {
        let ctx = Self::new(ctl, &[]);
        let _ = ctx.installed.set(installed);
        ctx
    }

    pub fn size(&self, path: &str) -> u64 {
        if self.measure { crate::walk::folder_size(Path::new(path), self.ctl) } else { 0 }
    }

    pub fn icon(&self, source: &str) -> Option<String> {
        crate::icons::extract(source, self.icons?)
    }

    /// Ejecutables de los juegos que Windows ha visto abrirse y siguen en el disco.
    pub fn played(&self) -> &[String] {
        self.played.get_or_init(registry::played)
    }

    /// Programas instalados: lo consultan varias fuentes y se lee una sola vez.
    pub fn installed(&self) -> &[Installed] {
        self.installed.get_or_init(registry::installed)
    }

    /// Algo no se pudo leer, pero el resto de la fuente sigue siendo valido.
    pub fn warn(&self, message: impl Into<String>) {
        self.warnings.lock().unwrap().push(message.into());
    }

    pub fn into_warnings(self) -> Vec<String> {
        self.warnings.into_inner().unwrap()
    }
}

pub type ScanFn = fn(&Ctx) -> Result<Vec<DetectedGame>, String>;

pub struct Source {
    pub platform: Platform,
    pub name: &'static str,
    pub scan: ScanFn,
}

pub const SOURCES: &[Source] = &[
    Source { platform: Platform::Steam, name: "Steam", scan: steam::scan },
    Source { platform: Platform::Epic, name: "Epic Games", scan: epic::scan },
    Source { platform: Platform::Battlenet, name: "Battle.net", scan: battlenet::scan },
    Source { platform: Platform::Gog, name: "GOG", scan: gog::scan },
    Source { platform: Platform::Xbox, name: "Xbox", scan: xbox::scan },
    Source { platform: Platform::Ubisoft, name: "Ubisoft Connect", scan: ubisoft::scan },
    Source { platform: Platform::Ea, name: "EA App", scan: ea::scan },
    Source { platform: Platform::Emulator, name: "Emuladores", scan: emulators::scan },
    Source { platform: Platform::Other, name: "Otros programas", scan: other::scan },
    Source { platform: Platform::Other, name: "Minecraft", scan: minecraft::scan },
];

pub(crate) fn env_dir(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(fallback))
}

pub(crate) fn home() -> PathBuf {
    env_dir("USERPROFILE", "")
}

/// Donde esta de verdad una carpeta del usuario: OneDrive se lleva el Escritorio y Documentos.
pub(crate) fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let raw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = raw.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(raw.0 as _));
        path
    }
}

/// Carpetas comunes a muchos programas, como claves de [`paths::key`]: ninguna es un juego.
pub(crate) fn containers() -> Vec<String> {
    let mut all: Vec<PathBuf> = [
        FOLDERID_Desktop,
        FOLDERID_Documents,
        FOLDERID_Downloads,
        FOLDERID_LocalAppData,
        FOLDERID_LocalAppDataLow,
        FOLDERID_RoamingAppData,
        FOLDERID_ProgramData,
    ]
    .iter()
    .filter_map(known_folder)
    .collect();
    let programs = known_folder(&FOLDERID_LocalAppData).map(|p| p.join("Programs"));
    all.extend(programs);
    all.push(home());
    all.iter().filter(|p| p.is_absolute()).map(|p| paths::key(&p.to_string_lossy())).collect()
}

pub(crate) fn program_data() -> PathBuf {
    env_dir("PROGRAMDATA", r"C:\ProgramData")
}

/// Subcarpetas inmediatas. `file_type` de un junction no es `is_dir`: los enlaces quedan fuera.
pub(crate) fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
}

/// Archivos de una carpeta con cierta extension. `None` si la carpeta no existe.
pub(crate) fn files_with_ext(dir: &Path, ext: &str) -> Option<Vec<PathBuf>> {
    let entries = std::fs::read_dir(dir).ok()?;
    Some(
        entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)))
            .collect(),
    )
}
