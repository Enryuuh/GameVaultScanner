//! Tipos que cruzan al frontend. Su espejo en TypeScript es `src/lib/types.ts`.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Steam,
    Epic,
    Gog,
    Xbox,
    Battlenet,
    Ubisoft,
    Ea,
    Emulator,
    Other,
}

/// Que representa una fila: un juego, o una carpeta/archivo pesado del disco.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Game,
    Folder,
    File,
}

/// Contenido de Steam Workshop: Steam lo guarda fuera de la carpeta del juego.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workshop {
    pub path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedGame {
    pub name: String,
    pub path: String,
    /// Todo lo que ocupa, con el Workshop incluido.
    pub size_bytes: u64,
    pub platform: Platform,
    pub drive: String,
    pub kind: ItemKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
    /// Milisegundos desde epoch. Solo lo informan Steam y el Epic nuevo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_played: Option<u64>,
    /// Imagen local del juego (cache de Steam o logo del paquete de Xbox).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// Panoramica y sin titulo. Solo Steam.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workshop: Option<Workshop>,
}

impl DetectedGame {
    pub fn new(name: impl Into<String>, path: &str, size_bytes: u64, platform: Platform) -> Self {
        let path = crate::paths::clean(path);
        Self {
            name: name.into().trim().to_string(),
            drive: crate::paths::drive_of(&path),
            path,
            size_bytes,
            platform,
            kind: ItemKind::Game,
            app_id: None,
            last_played: None,
            cover: None,
            hero: None,
            workshop: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DriveType {
    Fixed,
    Removable,
    Network,
    /// Windows la presenta como disco fijo pero no hay disco detras (Google Drive y similares).
    Virtual,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Media {
    Ssd,
    Hdd,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskInfo {
    pub drive: String,
    pub label: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub drive_type: DriveType,
    /// `None` si no se puede saber, o en un resultado guardado por una version anterior.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<Media>,
    /// Disco fisico al que pertenece: dos letras del mismo disco no se recorren a la vez.
    #[serde(skip)]
    pub physical_disk: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Error,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub phase: String,
    /// Avance real entre 0 y 1.
    pub fraction: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub level: Level,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanError {
    pub source: String,
    pub message: String,
}

/// Lo que manda el frontend al iniciar un escaneo.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScanOptions {
    pub platform_toggles: HashMap<Platform, bool>,
    pub scan_paths: Vec<String>,
    pub include_heavy_folders: bool,
    pub heavy_min_bytes: u64,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            platform_toggles: HashMap::new(),
            scan_paths: Vec::new(),
            include_heavy_folders: false,
            heavy_min_bytes: 1 << 30,
        }
    }
}

impl ScanOptions {
    /// Una plataforma sin entrada cuenta como activada.
    pub fn enabled(&self, platform: Platform) -> bool {
        self.platform_toggles.get(&platform).copied().unwrap_or(true)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CleanupKind {
    /// Carpeta de un juego que su tienda ya no da por instalado.
    Leftover,
    /// Su programa la vuelve a crear.
    Cache,
    /// La papelera de reciclaje, sumada en todos los discos.
    Trash,
}

/// Una parte de lo que ocupa un disco sin ser un juego.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtherItem {
    pub name: String,
    /// Vacia si no hay una sola carpeta que abrir.
    pub path: String,
    pub size_bytes: u64,
    pub note: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    New,
    Removed,
    Grown,
    Shrunk,
    /// Lo que no son juegos, por disco.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    pub kind: ChangeKind,
    pub name: String,
    pub path: String,
    pub drive: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<Platform>,
    /// Negativo si ahora ocupa menos.
    pub bytes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Changes {
    /// Fecha de la busqueda con la que se compara.
    pub since: u64,
    pub until: u64,
    pub items: Vec<Change>,
}

/// Si un juego necesita SSD, segun sus requisitos publicados.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Need {
    Ssd,
    Recommended,
    /// Los requisitos hablan del disco y no piden SSD.
    Any,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Move {
    pub path: String,
    /// `None` si estaria mejor en un SSD pero no cabe en ninguno.
    pub to: Option<String>,
    pub need: Need,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct MoveReport {
    pub moves: Vec<Move>,
    /// Juegos de los que no se sabe si necesitan SSD.
    pub unknown: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Algo que ocupa espacio y quiza sobre. Lo decide el usuario: la app solo abre la carpeta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupItem {
    pub kind: CleanupKind,
    pub name: String,
    pub path: String,
    pub drive: String,
    pub size_bytes: u64,
    /// Que es y que pasa si se borra. Vacio en los restos.
    pub note: &'static str,
    /// La tienda que lo dejo. Solo en los restos.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<Platform>,
}

/// De donde salieron los ajustes cuando el archivo estaba danado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Recovered {
    Backup,
    Defaults,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct LoadedSettings {
    pub settings: AppSettings,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovered: Option<Recovered>,
}

/// Como separa Windows las columnas y los decimales: es lo que espera Excel al abrir un CSV.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CsvFormat {
    pub separator: String,
    pub decimal: String,
}

/// Subirlo descarta los `cache.json` de versiones anteriores en vez de leerlos a medias.
pub const SCAN_RESULTS_VERSION: u32 = 4;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResults {
    pub version: u32,
    pub games: Vec<DetectedGame>,
    /// Del ultimo analisis completo, que puede ser anterior a esta busqueda.
    pub heavy_items: Vec<DetectedGame>,
    /// Cuando se hizo ese analisis. `None` si nunca.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heavy_scanned_at: Option<u64>,
    pub disks: Vec<DiskInfo>,
    pub scanned_at: u64,
    pub duration_ms: u64,
    pub errors: Vec<ScanError>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UninstallResult {
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub scan_paths: Vec<String>,
    pub platform_toggles: HashMap<Platform, bool>,
    pub include_heavy_folders: bool,
    pub heavy_min_bytes: u64,
    pub theme: Theme,
    /// Permiso para consultar en la tienda de Steam que juegos piden SSD. Es lo unico que la
    /// app pide por Internet.
    pub check_requirements: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            scan_paths: Vec::new(),
            platform_toggles: HashMap::new(),
            include_heavy_folders: false,
            heavy_min_bytes: 1 << 30,
            theme: Theme::System,
            check_requirements: false,
        }
    }
}
