//! Carpetas de juegos que su tienda ya no da por instalados. Las de Steam estan en
//! `scanners/steam.rs`: tiene manifiestos y no hace falta reconocer cada carpeta.
//!
//! Regla comun: si no se puede leer entera la lista de una tienda, no se senala nada suyo.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::control::ScanControl;
use crate::paths;
use crate::scanners::{battlenet, ea, env_dir, epic, files_with_ext, gog, subdirs, ubisoft, xbox, Ctx, ScanFn};
use crate::types::{DiskInfo, DriveType, Platform};

/// Una descarga a medias quiza aun no conste como instalada. Si cambio hace poco, se respeta.
const RECENT: Duration = Duration::from_secs(2 * 24 * 60 * 60);

/// Ahi estan las partidas de todos los juegos de Xbox.
const XBOX_SAVES: &str = "gamesave";

struct Shelf {
    platform: Platform,
    /// Lo que la tienda tiene instalado.
    known: Vec<String>,
    /// Donde suele instalar.
    folders: Vec<PathBuf>,
    /// Si una carpeta la puso esta tienda.
    is_game: Box<dyn Fn(&Path) -> bool>,
}

/// Tienda, nombre y ruta de cada resto.
pub fn find(disks: &[DiskInfo], enabled: &dyn Fn(Platform) -> bool) -> Vec<(Platform, String, String)> {
    let roots: Vec<PathBuf> = disks
        .iter()
        .filter(|d| d.drive_type == DriveType::Fixed)
        .map(|d| PathBuf::from(format!("{}\\", d.drive)))
        .collect();
    let shelves = shelves(&roots);
    // Lo que una tienda conoce no es un resto de otra, aunque este apagada en Ajustes.
    let known: Vec<String> = shelves.iter().flat_map(|s| &s.known).map(|k| paths::key(k)).collect();
    shelves
        .iter()
        .filter(|s| enabled(s.platform))
        .flat_map(|s| orphans(s, &known).into_iter().map(|(name, path)| (s.platform, name, path)))
        .collect()
}

fn shelves(roots: &[PathBuf]) -> Vec<Shelf> {
    let in_programs = |rel: &str| ["ProgramFiles", "ProgramFiles(x86)"].map(|p| env_dir(p, "").join(rel)).to_vec();
    let ctl = ScanControl::default();
    let ctx = Ctx::new(&ctl, &[]).without_sizes();
    let registered = |scan: ScanFn| Some(scan(&ctx).ok()?.into_iter().map(|g| g.path).collect::<Vec<_>>());
    // A las carpetas habituales se suman aquellas donde la tienda ya tiene algun juego.
    let shelf = |platform, known: Option<Vec<String>>, mut folders: Vec<PathBuf>, is_game: Box<dyn Fn(&Path) -> bool>| {
        let known = known?;
        folders.extend(known.iter().filter_map(|k| Path::new(k).parent().map(Path::to_path_buf)));
        Some(Shelf { platform, known, folders, is_game })
    };

    let xbox = xbox::known().map(|xbox| Shelf {
        platform: Platform::Xbox,
        known: xbox.folders().to_vec(),
        folders: roots.iter().map(|r| r.join("XboxGames")).collect(),
        is_game: Box::new(move |dir| {
            let has = |sub: &str| dir.join(sub).is_dir();
            name(dir).to_lowercase() != XBOX_SAVES && (has("Content") || has("Shaders")) && !xbox.owns(dir)
        }),
    });
    [
        xbox,
        shelf(Platform::Epic, epic::known_folders(), in_programs("Epic Games"), Box::new(|dir| dir.join(".egstore").is_dir())),
        shelf(Platform::Battlenet, battlenet::known_folders(), in_programs(""), Box::new(|dir| dir.join(".build.info").is_file())),
        shelf(Platform::Ea, registered(ea::scan), in_programs("EA Games"), Box::new(|dir| {
            dir.join(r"__Installer\installerdata.xml").is_file()
        })),
        shelf(Platform::Ubisoft, registered(ubisoft::scan), in_programs(r"Ubisoft\Ubisoft Game Launcher\games"), Box::new(|dir| {
            dir.join("uplay_install.manifest").is_file() || dir.join("uplay_install.state").is_file()
        })),
        shelf(
            Platform::Gog,
            registered(gog::scan),
            roots.iter().map(|r| r.join("GOG Games")).chain(in_programs(r"GOG Galaxy\Games")).collect(),
            Box::new(|dir| files_with_ext(dir, "info").is_some_and(|files| files.iter().any(|f| name(f).starts_with("goggame-")))),
        ),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Carpetas de la tienda que ninguna conoce. `known` son claves de [`paths::key`].
fn orphans(shelf: &Shelf, known: &[String]) -> Vec<(String, String)> {
    let mut seen: Vec<String> = Vec::new();
    let mut found = Vec::new();
    for dir in shelf.folders.iter().filter(|f| f.is_absolute()).flat_map(|f| subdirs(f)) {
        let path = paths::clean(&dir.to_string_lossy());
        let key = paths::key(&path);
        let in_use = known.iter().any(|k| *k == key || paths::is_inside(k, &key) || paths::is_inside(&key, k));
        // EA y Ubisoft registran tambien los juegos comprados en Steam, que lleva su propia cuenta.
        let is_steam = key.contains(r"\steamapps\");
        if in_use || is_steam || seen.contains(&key) || !(shelf.is_game)(&dir) || changed_recently(&dir) {
            continue;
        }
        seen.push(key);
        found.push((name(&dir), path));
    }
    found
}

fn name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Mira la carpeta y lo que tiene a la vista, no hasta el fondo.
fn changed_recently(dir: &Path) -> bool {
    let limit = SystemTime::now().checked_sub(RECENT).unwrap_or(SystemTime::UNIX_EPOCH);
    let recent = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).is_ok_and(|t| t > limit);
    let inside = |p: &Path| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    recent(dir) || inside(dir).iter().any(|p| recent(p) || (p.is_dir() && inside(p).iter().any(|q| recent(q))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Carpeta con un archivo dentro, con la fecha de hace un mes salvo que sea reciente.
    fn game(root: &Path, rel: &str, file: &str, old: bool) {
        let path = root.join(rel).join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "x").unwrap();
        if old {
            let month_ago = SystemTime::now() - Duration::from_secs(30 * 24 * 60 * 60);
            for p in path.ancestors().take_while(|p| *p != root) {
                use std::os::windows::fs::OpenOptionsExt;
                // Abrir una carpeta para cambiarle la fecha exige FILE_FLAG_BACKUP_SEMANTICS.
                let f = std::fs::OpenOptions::new().write(true).custom_flags(0x0200_0000).open(p).unwrap();
                f.set_modified(month_ago).unwrap();
            }
        }
    }

    #[test]
    fn solo_lo_que_la_tienda_no_conoce_y_lleva_tiempo_quieto() {
        let tmp = tempfile::tempdir().unwrap();
        let root = PathBuf::from(paths::clean(&tmp.path().to_string_lossy()));
        game(&root, r"Epic\Instalado", r".egstore\a", true);
        game(&root, r"Epic\Quitado", r".egstore\a", true);
        game(&root, r"Epic\Descargando", r".egstore\a", false);
        game(&root, r"Epic\De otra tienda", r".egstore\a", true);
        game(&root, r"Epic\Launcher", "launcher.exe", true);
        game(&root, r"steamapps\common\De Steam", r".egstore\a", true);
        let shelf = Shelf {
            platform: Platform::Epic,
            known: Vec::new(),
            // Repetida: el mismo resto no sale dos veces.
            folders: ["Epic", "Epic", r"steamapps\common", "No existe"].map(|f| root.join(f)).to_vec(),
            is_game: Box::new(|dir| dir.join(".egstore").is_dir()),
        };
        let key = |rel: &str| paths::key(&root.join(rel).to_string_lossy());
        let names = |known: &[String]| {
            let mut names: Vec<_> = orphans(&shelf, known).into_iter().map(|(name, _)| name).collect();
            names.sort();
            names
        };
        // Tanto da que la tienda apunte a la carpeta o a una de dentro.
        assert_eq!(names(&[key(r"Epic\Instalado\bin"), key(r"Epic\De otra tienda")]), ["Quitado"]);
        assert_eq!(names(&[key("Epic")]), Vec::<String>::new());
    }
}
