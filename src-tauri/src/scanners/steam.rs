use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use super::{files_with_ext, subdirs, Ctx};
use crate::types::{DetectedGame, Platform, Workshop};
use crate::{paths, registry, vdf};

/// Carpetas de `common` que crea el propio Steam, sin manifiesto.
const STEAM_FOLDERS: &[&str] = &["steamworks shared", "steam controller configs"];

const KNOWN_PATHS: &[&str] = &[r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam", r"D:\Steam", r"E:\Steam"];

pub fn scan(ctx: &Ctx) -> Result<Vec<DetectedGame>, String> {
    let Some(steam) = steam_dir() else { return Ok(Vec::new()) };
    let images = Path::new(&steam).join(r"appcache\librarycache");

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
            // Lo anotado por Steam no cuenta lo que el juego descarga o crea por su cuenta.
            match ctx.size(&game.path) {
                0 => {}
                measured => game.size_bytes = measured,
            }
            if let Some(id) = game.app_id.clone() {
                find_images(&images, &id, &mut game);
                game.workshop = find_workshop(lib, &id);
            }
            game.size_bytes += game.workshop.as_ref().map_or(0, |w| w.size_bytes);
            Some(game)
        })
        .collect())
}

/// Nombre y ruta de lo que queda de juegos que Steam ya no da por instalados.
pub fn leftovers(ctx: &Ctx) -> Vec<(String, String)> {
    let Some(steam) = steam_dir() else { return Vec::new() };
    libraries(ctx, &steam).iter().flat_map(|lib| orphans(lib)).collect()
}

pub fn shader_caches(ctx: &Ctx) -> Vec<String> {
    let Some(steam) = steam_dir() else { return Vec::new() };
    libraries(ctx, &steam).iter().map(|lib| format!(r"{lib}\steamapps\shadercache")).collect()
}

fn orphans(library: &str) -> Vec<(String, String)> {
    let steamapps = Path::new(library).join("steamapps");
    let Some(manifests) = files_with_ext(&steamapps, "acf") else { return Vec::new() };
    let mut dirs: HashSet<String> = STEAM_FOLDERS.iter().map(|s| s.to_string()).collect();
    let mut ids = HashSet::new();
    for file in manifests {
        // Uno ilegible podria ser justo el de una de estas carpetas: ante la duda, ninguna.
        let owner = std::fs::read(file).ok().and_then(|bytes| owner(&String::from_utf8_lossy(&bytes)));
        let Some((id, dir)) = owner else { return Vec::new() };
        ids.insert(id);
        dirs.insert(dir);
    }

    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let clean = |p: &Path| paths::clean(&p.to_string_lossy());
    let games = subdirs(&steamapps.join("common"))
        .into_iter()
        .filter(|p| !dirs.contains(&name(p).to_lowercase()))
        .map(|p| (name(&p), clean(&p)));
    let workshop = subdirs(&steamapps.join(r"workshop\content"))
        .into_iter()
        .filter(|p| !ids.contains(&name(p)))
        .map(|p| (format!("Workshop del juego {}", name(&p)), clean(&p)));
    games.chain(workshop).collect()
}

/// Identificador y carpeta, en minusculas, de un manifiesto. Vale para juegos y herramientas.
fn owner(content: &str) -> Option<(String, String)> {
    let root = vdf::parse(content);
    let app = root.get("AppState")?;
    let dir = app.text("installdir")?.to_lowercase().replace('/', "\\");
    let first = dir.split('\\').find(|s| !s.is_empty())?;
    Some((app.text("appid")?.to_string(), first.to_string()))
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

/// Steam anota lo que ocupa el Workshop de cada juego: no hace falta medirlo.
fn find_workshop(library: &str, app_id: &str) -> Option<Workshop> {
    let path = format!(r"{library}\steamapps\workshop\content\{app_id}");
    if !paths::is_dir(&path) {
        return None;
    }
    let bytes = std::fs::read(format!(r"{library}\steamapps\workshop\appworkshop_{app_id}.acf")).ok()?;
    let root = vdf::parse(&String::from_utf8_lossy(&bytes));
    let size_bytes = root.get("AppWorkshop")?.text("SizeOnDisk")?.parse().ok().filter(|size| *size > 0)?;
    Some(Workshop { path, size_bytes })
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

/// Steam guarda las imagenes en `<appid>\` o, desde 2024, en `<appid>\<hash>\`.
fn find_images(cache: &Path, app_id: &str, game: &mut DetectedGame) {
    let dir = cache.join(app_id);
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.insert(0, dir);

    let first = |names: &[&str]| {
        names
            .iter()
            .flat_map(|name| dirs.iter().map(move |d| d.join(name)))
            .find(|p| p.is_file())
            .map(|p| paths::clean(&p.to_string_lossy()))
    };
    game.cover = first(&["library_600x900.jpg", "library_capsule.jpg", "library_header.jpg", "header.jpg"]);
    game.hero = first(&["library_hero.jpg"]);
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
    fn imagenes_en_las_dos_estructuras() {
        let dir = tempfile::tempdir().unwrap();
        let file = |rel: &str| {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        };
        let found = |id: &str| {
            let mut game = DetectedGame::new("X", r"D:\X", 1, Platform::Steam);
            find_images(dir.path(), id, &mut game);
            [game.cover, game.hero].map(|p| p.map(|p| p.rsplit_once('\\').unwrap().1.to_string()))
        };
        let some = |name: &str| Some(name.to_string());
        file("10/library_600x900.jpg");
        file("10/header.jpg");
        file("20/a1/library_capsule.jpg");
        file("20/b2/library_hero.jpg");
        file("30/c3/library_header.jpg");
        assert_eq!(found("10"), [some("library_600x900.jpg"), None]);
        assert_eq!(found("20"), [some("library_capsule.jpg"), some("library_hero.jpg")]);
        // Sin caratula vertical sirve la apaisada.
        assert_eq!(found("30"), [some("library_header.jpg"), None]);
        assert_eq!(found("40"), [None, None]);
    }

    #[test]
    fn restos_son_las_carpetas_sin_manifiesto() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().to_string_lossy().into_owned();
        let apps = dir.path().join("steamapps");
        for folder in ["Doom", "Pack", "Viejo", "Proton 9.0", "Steamworks Shared"] {
            std::fs::create_dir_all(apps.join("common").join(folder)).unwrap();
        }
        for id in ["10", "99"] {
            std::fs::create_dir_all(apps.join(r"workshop\content").join(id)).unwrap();
        }
        let manifest = |id: &str, folder: &str| {
            let text = format!(r#""AppState" {{ "appid" "{id}" "name" "x" "installdir" "{folder}" }}"#);
            std::fs::write(apps.join(format!("appmanifest_{id}.acf")), text).unwrap();
        };
        // Windows no distingue mayusculas, y `installdir` puede apuntar mas adentro.
        manifest("10", "DOOM");
        manifest("20", "Pack/bin");
        manifest("30", "Proton 9.0");

        let mut names: Vec<_> = orphans(&library).into_iter().map(|(name, _)| name).collect();
        names.sort();
        assert_eq!(names, ["Viejo", "Workshop del juego 99"]);

        // Con un manifiesto roto no se sabe de quien es cada carpeta.
        std::fs::write(apps.join("appmanifest_40.acf"), "").unwrap();
        assert!(orphans(&library).is_empty());
        assert!(orphans(r"Z:\no\existe").is_empty());
    }

    #[test]
    fn workshop_solo_si_sigue_en_disco() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().to_string_lossy().into_owned();
        let workshop = dir.path().join(r"steamapps\workshop");
        for id in ["10", "20"] {
            std::fs::create_dir_all(workshop.join("content").join(id)).unwrap();
        }
        let write = |id: &str, size: &str| {
            let text = format!(r#""AppWorkshop" {{ "appid" "{id}" "SizeOnDisk" "{size}" "WorkshopItemsInstalled" {{ "1" {{ "size" "5" }} }} }}"#);
            std::fs::write(workshop.join(format!("appworkshop_{id}.acf")), text).unwrap();
        };
        write("10", "167317121253");
        write("20", "0");
        write("30", "999");

        let found = find_workshop(&library, "10").unwrap();
        assert_eq!(found.size_bytes, 167_317_121_253);
        assert!(found.path.ends_with(r"\steamapps\workshop\content\10"));
        assert_eq!(find_workshop(&library, "20"), None, "sin contenido");
        assert_eq!(find_workshop(&library, "30"), None, "la carpeta ya no existe");
        assert_eq!(find_workshop(&library, "40"), None);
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
