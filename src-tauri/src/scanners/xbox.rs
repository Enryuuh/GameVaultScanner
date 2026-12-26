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
    path: String,
}

pub fn scan(ctx: &Ctx) -> Result<Vec<DetectedGame>, String> {
    let candidates: Vec<(Package, GameConfig)> = packages()
        .map_err(|e| format!("Windows no devolvió los paquetes instalados: {}", e.message()))?
        .into_iter()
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
            game.cover = config
                .logo
                .map(|logo| paths::clean(&format!(r"{path}\{logo}")))
                .filter(|logo| Path::new(logo).is_file());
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
                path: p.InstalledPath().ok()?.to_string_lossy(),
            })
        })
        .collect())
}

/// Lo que distingue un juego de cualquier otra app de la Store.
#[derive(Debug, Default, PartialEq)]
struct GameConfig {
    name: String,
    logo: Option<String>,
    /// Nombre del paquete del juego base, si esto es un DLC.
    dlc_of: Option<String>,
}

impl GameConfig {
    fn read(dir: &Path) -> Option<Self> {
        if let Ok(bytes) = std::fs::read(dir.join("MicrosoftGame.config")) {
            return Some(Self::parse(&String::from_utf8_lossy(&bytes)));
        }
        // Juegos UWP anteriores a MicrosoftGame.config: se reconocen por usar Xbox Live.
        let legacy = dir.join("xboxservices.config").is_file()
            || std::fs::read(dir.join("AppxManifest.xml"))
                .is_ok_and(|m| String::from_utf8_lossy(&m).contains("\"ms-xbl-"));
        legacy.then(Self::default)
    }

    fn parse(xml: &str) -> Self {
        static NAME: OnceLock<Regex> = OnceLock::new();
        static LOGO: OnceLock<Regex> = OnceLock::new();
        static PARENT: OnceLock<Regex> = OnceLock::new();
        let find = |cell: &OnceLock<Regex>, pattern: &str| {
            cell.get_or_init(|| Regex::new(pattern).unwrap()).captures(xml).map(|c| unescape(&c[1]))
        };

        let is_dlc = xml.contains("<TargetDeviceFamilyForDLC") || xml.contains("<AllowedProducts");
        Self {
            name: find(&NAME, r#"DefaultDisplayName\s*=\s*"([^"]*)""#).unwrap_or_default(),
            logo: find(&LOGO, r#"Square150x150Logo\s*=\s*"([^"]+)""#),
            dlc_of: find(&PARENT, r#"<MainPackageDependency\s+Name\s*=\s*"([^"]+)""#).filter(|_| is_dlc),
        }
    }
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn juego_con_atributos_en_varias_lineas() {
        let c = GameConfig::parse(
            "<Game configVersion=\"1\"><Identity Name=\"x\" />\n<ShellVisuals\n  DefaultDisplayName=\"Tom &amp; Jerry\"\n  Square150x150Logo=\"Logo_150.png\" /></Game>",
        );
        assert_eq!(c, GameConfig { name: "Tom & Jerry".into(), logo: Some("Logo_150.png".into()), dlc_of: None });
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
        std::fs::write(dir.path().join("AppxManifest.xml"), r#"<uap:Protocol Name="ms-xbl-1234abcd"/>"#).unwrap();
        assert_eq!(GameConfig::read(dir.path()), Some(GameConfig::default()));
    }
}
