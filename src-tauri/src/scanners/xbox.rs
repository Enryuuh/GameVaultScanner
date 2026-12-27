use std::path::Path;
use std::sync::OnceLock;

use rayon::prelude::*;
use regex::Regex;
use windows::core::HSTRING;
use windows::Management::Deployment::PackageManager;

use super::Ctx;
use crate::paths;
use crate::types::{DetectedGame, Platform};

struct Package {
    id_name: String,
    full_name: String,
    display_name: String,
    /// Vacia si Windows no sabe decirla: le pasa a instalaciones rotas.
    path: String,
}

/// Lo que Windows tiene instalado de la Store, sea o no un juego.
pub struct Known {
    folders: Vec<String>,
    ids: Vec<String>,
    /// Nombres de los paquetes sin ruta: solo se les reconoce por ahi.
    lost: Vec<String>,
}

pub fn known() -> Option<Known> {
    Some(Known::new(&packages().ok()?))
}

impl Known {
    fn new(packages: &[Package]) -> Self {
        let (placed, lost): (Vec<_>, Vec<_>) = packages.iter().partition(|p| !p.path.is_empty());
        Self {
            folders: placed.iter().map(|p| paths::key(&paths::real(Path::new(&p.path)))).collect(),
            ids: packages.iter().map(|p| p.id_name.to_lowercase()).collect(),
            lost: lost.iter().map(|p| p.display_name.to_lowercase()).collect(),
        }
    }

    pub fn folders(&self) -> &[String] {
        &self.folders
    }

    /// `dir` es una carpeta de `XboxGames`. Ante la duda es de alguien.
    pub fn owns(&self, dir: &Path) -> bool {
        static IDENTITY: OnceLock<Regex> = OnceLock::new();
        let name = dir.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let config = std::fs::read(dir.join(r"Content\MicrosoftGame.config")).unwrap_or_default();
        let config = String::from_utf8_lossy(&config);
        let identity = IDENTITY.get_or_init(|| Regex::new(r#"<Identity\s[^>]*?Name\s*=\s*"([^"]+)""#).unwrap());
        self.lost.iter().any(|lost| lost.is_empty() || *lost == name)
            || identity.captures(&config).is_some_and(|c| self.ids.contains(&c[1].to_lowercase()))
    }
}

pub fn scan(ctx: &Ctx) -> Result<Vec<DetectedGame>, String> {
    let candidates: Vec<(Package, GameConfig)> = packages()
        .map_err(|e| format!("Windows no devolvió los paquetes instalados: {}", e.message()))?
        .into_iter()
        .filter(|p| !p.path.is_empty())
        .filter_map(|p| GameConfig::read(Path::new(&p.path)).map(|c| (p, c)))
        .filter(|(p, _)| !p.display_name.ends_with("Launcher"))
        .collect();

    let mut found: Vec<(String, Option<String>, DetectedGame)> = candidates
        .into_par_iter()
        .filter(|_| ctx.ctl.proceed())
        .map(|(package, config)| {
            // Figuran en C:\Program Files\WindowsApps aunque esten en otro disco.
            let path = paths::real(Path::new(&package.path));
            let name = [&package.display_name, &config.name]
                .into_iter()
                .find(|n| !n.is_empty() && !n.starts_with("ms-resource:"))
                .unwrap_or(&package.id_name)
                .clone();
            let mut game = DetectedGame::new(name, &path, ctx.size(&path), Platform::Xbox);
            game.cover = config.logos.iter().filter_map(|logo| asset(Path::new(&path), logo)).find(|logo| !is_placeholder(logo));
            game.app_id = Some(package.full_name);
            (package.id_name, config.dlc_of, game)
        })
        .collect();

    // El tamano de cada DLC se suma a su juego; suelto no se puede desinstalar por separado.
    let dlcs: Vec<_> = found.extract_if(.., |(_, dlc_of, _)| dlc_of.is_some()).collect();
    for (_, parent, dlc) in dlcs {
        if let Some((_, _, game)) = found.iter_mut().find(|(id, _, _)| Some(id) == parent.as_ref()) {
            game.size_bytes += dlc.size_bytes;
        }
    }
    Ok(found.into_iter().map(|(_, _, game)| game).collect())
}

fn packages() -> windows::core::Result<Vec<Package>> {
    // SID vacio = usuario actual, que no requiere administrador.
    let list = PackageManager::new()?.FindPackagesByUserSecurityId(&HSTRING::new())?;
    Ok(list
        .into_iter()
        .filter_map(|p| {
            if p.IsFramework().unwrap_or(false) {
                return None;
            }
            let id = p.Id().ok()?;
            Some(Package {
                id_name: id.Name().ok()?.to_string_lossy(),
                full_name: id.FullName().ok()?.to_string_lossy(),
                display_name: p.DisplayName().map(|s| s.to_string_lossy()).unwrap_or_default(),
                path: p.InstalledPath().map(|s| s.to_string_lossy()).unwrap_or_default(),
            })
        })
        .collect())
}

/// Logo de 480 px que Unreal trae de relleno. Hay juegos publicados que olvidaron cambiarlo.
const UNREAL_PLACEHOLDER_BYTES: u64 = 10116;

fn is_placeholder(logo: &str) -> bool {
    std::fs::metadata(logo).is_ok_and(|m| m.len() == UNREAL_PLACEHOLDER_BYTES)
}

/// Imagen de un paquete. A menudo el nombre declarado no existe tal cual: Windows elige entre
/// variantes como `Logo.scale-200.png`. Se queda la que mas pesa, que es la mas nitida.
fn asset(dir: &Path, declared: &str) -> Option<String> {
    let file = paths::clean(&dir.join(declared).to_string_lossy());
    let path = Path::new(&file);
    if path.is_file() {
        return Some(file);
    }
    let prefix = format!("{}.", path.file_stem()?.to_string_lossy().to_lowercase());
    super::files_with_ext(path.parent()?, &path.extension()?.to_string_lossy())?
        .into_iter()
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            // Las de alto contraste son siluetas en blanco y negro.
            name.starts_with(&prefix) && !name.contains("contrast-")
        })
        .max_by_key(|p| p.metadata().map_or(0, |m| m.len()))
        .map(|p| p.to_string_lossy().into_owned())
}

/// Lo que distingue un juego de cualquier otra app de la Store.
#[derive(Debug, Default, PartialEq)]
struct GameConfig {
    name: String,
    /// De mayor a menor.
    logos: Vec<String>,
    /// Nombre del paquete del juego base, si esto es un DLC.
    dlc_of: Option<String>,
}

impl GameConfig {
    fn read(dir: &Path) -> Option<Self> {
        if let Ok(bytes) = std::fs::read(dir.join("MicrosoftGame.config")) {
            return Some(Self::parse(&String::from_utf8_lossy(&bytes)));
        }
        // Juegos UWP anteriores a MicrosoftGame.config: se reconocen por usar Xbox Live.
        let manifest = std::fs::read(dir.join("AppxManifest.xml")).unwrap_or_default();
        let manifest = String::from_utf8_lossy(&manifest);
        let legacy = dir.join("xboxservices.config").is_file() || manifest.contains("\"ms-xbl-");
        // En estos, los grandes son azulejos casi vacios: el dibujo llena solo el icono de la
        // lista de aplicaciones, que ademas viene en 256 px.
        let mut logos = logos(&manifest);
        logos.reverse();
        legacy.then(|| Self { logos, ..Self::default() })
    }

    fn parse(xml: &str) -> Self {
        static NAME: OnceLock<Regex> = OnceLock::new();
        static PARENT: OnceLock<Regex> = OnceLock::new();
        let find = |cell: &OnceLock<Regex>, pattern: &str| {
            cell.get_or_init(|| Regex::new(pattern).unwrap()).captures(xml).map(|c| unescape(&c[1]))
        };

        let is_dlc = xml.contains("<TargetDeviceFamilyForDLC") || xml.contains("<AllowedProducts");
        Self {
            name: find(&NAME, r#"DefaultDisplayName\s*=\s*"([^"]*)""#).unwrap_or_default(),
            logos: logos(xml),
            dlc_of: find(&PARENT, r#"<MainPackageDependency\s+Name\s*=\s*"([^"]+)""#).filter(|_| is_dlc),
        }
    }
}

fn logos(xml: &str) -> Vec<String> {
    static LOGO: OnceLock<Regex> = OnceLock::new();
    let pattern = LOGO.get_or_init(|| Regex::new(r#"Square(480|310|150|44)x\d+Logo\s*=\s*"([^"]+)""#).unwrap());
    let mut found: Vec<(u32, String)> =
        pattern.captures_iter(xml).map(|c| (c[1].parse().unwrap_or(0), unescape(&c[2]))).collect();
    found.sort_by_key(|(side, _)| std::cmp::Reverse(*side));
    found.into_iter().map(|(_, logo)| logo).collect()
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconoce_lo_instalado_aunque_windows_no_diga_donde() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = |name: &str, id: &str| {
            let dir = tmp.path().join(name);
            std::fs::create_dir_all(dir.join("Content")).unwrap();
            if !id.is_empty() {
                let xml = format!("<Game configVersion=\"1\">\n  <Identity\n Publisher=\"CN=1\" Name=\"{id}\" /></Game>");
                std::fs::write(dir.join(r"Content\MicrosoftGame.config"), xml).unwrap();
            }
            dir
        };
        let package = |id: &str, name: &str, path: &str| Package {
            id_name: id.into(),
            full_name: String::new(),
            display_name: name.into(),
            path: path.into(),
        };
        let known = Known::new(&[
            package("poncle.Foscari", "Tides of the Foscari", r"C:\no-existe\Foscari"),
            package("Rockstar.GTAV", "Grand Theft Auto V", ""),
        ]);
        assert_eq!(known.folders(), [r"c:\no-existe\foscari"]);
        assert!(known.owns(&folder("Tides of the Foscari", "Poncle.foscari")));
        assert!(known.owns(&folder("Grand Theft Auto V", "")));
        assert!(!known.owns(&folder("Quitado", "")));
        assert!(!known.owns(&folder("Otro", "Estudio.Otro")));
        // Un paquete sin ruta ni nombre podria ser cualquiera.
        assert!(Known::new(&[package("x", "", "")]).owns(&folder("Quitado", "")));
    }

    #[test]
    fn juego_con_atributos_en_varias_lineas() {
        let c = GameConfig::parse(
            "<Game configVersion=\"1\"><Identity Name=\"x\" />\n<ShellVisuals\n  DefaultDisplayName=\"Tom &amp; Jerry\"\n  Square150x150Logo=\"Logo_150.png\" Square480x480Logo = \"Logo_480.png\" /></Game>",
        );
        let logos = vec!["Logo_480.png".to_string(), "Logo_150.png".to_string()];
        assert_eq!(c, GameConfig { name: "Tom & Jerry".into(), logos, dlc_of: None });
    }

    #[test]
    fn logo_con_variantes_de_escala() {
        let dir = tempfile::tempdir().unwrap();
        for (name, size) in [
            ("Logo.scale-100.png", 10),
            ("Logo.scale-200.png", 40),
            ("Logo.contrast-white_scale-200.png", 90),
            ("LogoPequeno.scale-400.png", 99),
        ] {
            std::fs::write(dir.path().join(name), vec![0; size]).unwrap();
        }
        assert!(asset(dir.path(), "Logo.png").unwrap().ends_with(r"\Logo.scale-200.png"));
        assert_eq!(asset(dir.path(), "Otro.png"), None);
        std::fs::write(dir.path().join("Otro.png"), "").unwrap();
        let other = asset(dir.path(), "Otro.png").unwrap();
        assert!(other.ends_with(r"\Otro.png") && !is_placeholder(&other));
        std::fs::write(&other, vec![0; UNREAL_PLACEHOLDER_BYTES as usize]).unwrap();
        assert!(is_placeholder(&other));
    }

    #[test]
    fn dlc_apunta_a_su_juego() {
        let c = GameConfig::parse(
            r#"<Game><TargetDeviceFamilyForDLC>PC</TargetDeviceFamilyForDLC><DesktopRegistration><MainPackageDependency Name="poncle.VampireSurvivors" /></DesktopRegistration></Game>"#,
        );
        assert_eq!(c.dlc_of.as_deref(), Some("poncle.VampireSurvivors"));
    }

    #[test]
    fn una_app_normal_no_es_un_juego() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("AppxManifest.xml"), "<Package><Application/></Package>").unwrap();
        assert_eq!(GameConfig::read(dir.path()), None);
        std::fs::write(dir.path().join("AppxManifest.xml"), r#"<uap:VisualElements Square150x150Logo="Azulejo.png" Square44x44Logo="Lista.png"/><uap:Protocol Name="ms-xbl-1234abcd"/>"#).unwrap();
        let logos = vec!["Lista.png".to_string(), "Azulejo.png".to_string()];
        assert_eq!(GameConfig::read(dir.path()), Some(GameConfig { logos, ..Default::default() }));
    }
}
