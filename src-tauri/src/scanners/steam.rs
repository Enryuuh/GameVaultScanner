use std::path::{Path, PathBuf};

use rayon::prelude::*;

use super::{files_with_ext, Ctx};
use crate::types::{DetectedGame, Platform};
use crate::{paths, registry, vdf};

const KNOWN_PATHS: &[&str] = &[r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam", r"D:\Steam", r"E:\Steam"];

pub fn scan(ctx: &Ctx) -> Result<Vec<DetectedGame>, String> {
    let Some(steam) = steam_dir() else { return Ok(Vec::new()) };
    let covers = Path::new(&steam).join(r"appcache\librarycache");

    let manifests: Vec<(String, PathBuf)> = libraries(ctx, &steam)
        .into_iter()
        .flat_map(|lib| {
            let files = files_with_ext(&Path::new(&lib).join("steamapps"), "acf").unwrap_or_default();
            files.into_iter().map(move |f| (lib.clone(), f))
        })
        .collect();

    Ok(manifests
        .par_iter()
        .filter_map(|(lib, file)| {
            if !ctx.ctl.proceed() {
                return None;
            }
            let content = match std::fs::read(file) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(e) => {
                    ctx.warn(format!("No se pudo leer {}: {e}", file.display()));
                    return None;
                }
            };
            let mut game = parse_manifest(&content, lib)?;
            // El manifiesto sobrevive a veces a la carpeta: eso ya no esta instalado.
            if !paths::is_dir(&game.path) {
                return None;
            }
            if game.size_bytes == 0 {
                game.size_bytes = ctx.size(&game.path);
            }
            game.cover = game.app_id.as_deref().and_then(|id| find_cover(&covers, id));
            Some(game)
        })
        .collect())
}

fn steam_dir() -> Option<String> {
    let from_registry = [
        registry::machine(r"SOFTWARE\WOW6432Node\Valve\Steam").and_then(|k| registry::text(&k, "InstallPath")),
        registry::user(r"Software\Valve\Steam").and_then(|k| registry::text(&k, "SteamPath")),
    ];
    from_registry
        .into_iter()
        .flatten()
        .chain(KNOWN_PATHS.iter().map(|s| s.to_string()))
        .map(|p| paths::clean(&p))
        .find(|p| paths::is_dir(p))
}

fn libraries(ctx: &Ctx, steam: &str) -> Vec<String> {
    let file = Path::new(steam).join(r"steamapps\libraryfolders.vdf");
    let listed = match std::fs::read_to_string(&file) {
        Ok(content) => parse_libraries(&content),
        Err(e) => {
            ctx.warn(format!("No se pudo leer la lista de bibliotecas de Steam: {e}"));
            Vec::new()
        }
    };

    let mut out = vec![steam.to_string()];
    for lib in listed {
        if !out.iter().any(|l| paths::key(l) == paths::key(&lib)) {
            out.push(lib);
        }
    }
    out
}

fn parse_libraries(content: &str) -> Vec<String> {
    let root = vdf::parse(content);
    let Some(list) = root.get("libraryfolders") else { return Vec::new() };
    list.entries()
        .iter()
        .filter_map(|(key, value)| match value {
            vdf::Value::Object(_) => value.text("path"),
            // Formato antiguo: "1" "D:\\SteamLibrary"
            vdf::Value::Text(path) if key.parse::<u32>().is_ok() => Some(path.as_str()),
            vdf::Value::Text(_) => None,
        })
        .map(paths::clean)
        .collect()
}

fn parse_manifest(content: &str, library: &str) -> Option<DetectedGame> {
    let root = vdf::parse(content);
    let app = root.get("AppState")?;
    let name = app.text("name").filter(|s| !s.is_empty())?;
    let dir = app.text("installdir").filter(|s| !s.is_empty())?;
    if is_tool(name) {
        return None;
    }

    let number = |key: &str| app.text(key).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let path = format!(r"{library}\steamapps\common\{dir}");
    let mut game = DetectedGame::new(name, &path, number("SizeOnDisk"), Platform::Steam);
    game.app_id = app.text("appid").map(str::to_string);
    game.last_played = Some(number("LastPlayed")).filter(|t| *t > 0).map(|t| t * 1000);
    Some(game)
}

/// Componentes que Steam instala como si fueran juegos.
fn is_tool(name: &str) -> bool {
    let n = name.to_lowercase();
    let proton = n.strip_prefix("proton ").is_some_and(|rest| {
        rest.starts_with(|c: char| c.is_ascii_digit())
            || ["experimental", "hotfix", "next", "easyanticheat", "battleye"].iter().any(|s| rest.starts_with(s))
    });
    proton
        || ["redistributable", "steamworks", "steam linux runtime", "vcredist"].iter().any(|s| n.contains(s))
}

/// Steam guarda la caratula en `<appid>\` o, desde 2024, en `<appid>\<hash>\`.
fn find_cover(cache: &Path, app_id: &str) -> Option<String> {
    const NAMES: [&str; 3] = ["library_600x900.jpg", "library_capsule.jpg", "header.jpg"];
    let dir = cache.join(app_id);
    let subdirs: Vec<PathBuf> =
        std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();

    NAMES
        .iter()
        .flat_map(|name| std::iter::once(&dir).chain(&subdirs).map(move |d| d.join(name)))
        .find(|p| p.is_file())
        .map(|p| paths::clean(&p.to_string_lossy()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifiesto() {
        let g = parse_manifest(
            r#""AppState" { "appid" "2379780" "name" "Balatro" "installdir" "Balatro" "SizeOnDisk" "92000000" "LastPlayed" "1700000000" }"#,
            r"D:\SteamLibrary",
        )
        .unwrap();
        assert_eq!(g.path, r"D:\SteamLibrary\steamapps\common\Balatro");
        assert_eq!((g.size_bytes, g.drive.as_str()), (92_000_000, "D:"));
        assert_eq!(g.last_played, Some(1_700_000_000_000));
        assert_eq!(g.app_id.as_deref(), Some("2379780"));
    }

    #[test]
    fn nunca_jugado_no_es_1970() {
        let g = parse_manifest(r#""AppState" { "name" "X" "installdir" "X" "LastPlayed" "0" }"#, "D:").unwrap();
        assert_eq!(g.last_played, None);
    }

    #[test]
    fn descarta_herramientas_pero_no_juegos_parecidos() {
        assert!(is_tool("Steamworks Common Redistributables"));
        assert!(is_tool("Proton 9.0"));
        assert!(is_tool("Proton Experimental"));
        assert!(!is_tool("Proton Bus Simulator"));
        assert!(!is_tool("Protonwar"));
    }

    #[test]
    fn bibliotecas_en_formato_nuevo_y_antiguo() {
        let new = r#""libraryfolders" { "contentstatsid" "-55" "0" { "path" "C:\\Program Files (x86)\\Steam" } "1" { "path" "D:\\SteamLibrary" "apps" { "10" "5" } } }"#;
        assert_eq!(parse_libraries(new), [r"C:\Program Files (x86)\Steam", r"D:\SteamLibrary"]);
        let old = r#""LibraryFolders" { "TimeNextStatsReport" "123" "1" "E:\\Steam" }"#;
        assert_eq!(parse_libraries(old), [r"E:\Steam"]);
    }
}
