//! Juegos que no estan en ninguna tienda ni en la lista de programas. Windows apunta cada
//! juego que se abre, para su barra de juegos: de ahi sale el ejecutable y de el, su carpeta.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rayon::prelude::*;
use regex::Regex;

use super::{containers, emulators, Ctx};
use crate::paths;
use crate::types::{DetectedGame, Platform};

/// Lo que Windows toma por juego y no lo es, o abre muchos distintos.
const NOT_GAMES: &str = r"(?i)(^(javaw?|pythonw?|electron|nw|dosbox.*|chrome|msedge|firefox|brave|opera|explorer|vlc|obs64|blender|unity|code)$|launcher|studio|editor|crash|unins|setup|install)";

/// Subcarpetas donde los motores dejan el ejecutable: el juego esta mas arriba.
const INNER: &[&str] = &[
    "binaries", "win64", "win32", "x64", "x86", "bin", "bin64", "bin32", "client", "game", "app", "latest",
    "current", "package", "release", "install", "live", "content", "retail", "system", "windows", "build",
];

/// Carpetas donde se guardan varios juegos.
const SHELVES: &[&str] = &[
    "games", "juegos", "mis juegos", "my games", "epic games", "gog games", "ea games", "xboxgames",
    "steamlibrary", "common", "program files", "program files (x86)", "programas", "emulators", "emuladores",
];

const MAX_CLIMB: usize = 10;

/// `found` es lo ya detectado. `hidden` son los juegos de las tiendas apagadas en Ajustes:
/// tampoco deben entrar por aqui, y solo se buscan si queda algun candidato.
pub fn scan(ctx: &Ctx, found: &[DetectedGame], hidden: &dyn Fn() -> Vec<DetectedGame>) -> Vec<DetectedGame> {
    let mut candidates = without(candidates(ctx.played(), &containers()), found);
    if !candidates.is_empty() {
        candidates = without(candidates, &hidden());
    }
    candidates
        .into_par_iter()
        .filter(|_| ctx.ctl.proceed())
        .map(|(root, exe)| {
            let name = root.file_name().unwrap_or_default().to_string_lossy();
            let path = root.to_string_lossy();
            let mut game = DetectedGame::new(name, &path, ctx.size(&path), Platform::Other);
            game.cover = ctx.icon(&exe);
            game
        })
        .collect()
}

/// Carpeta de cada juego con su ejecutable. Dos ejecutables del mismo juego cuentan una vez.
fn candidates(played: &[String], containers: &[String]) -> Vec<(PathBuf, String)> {
    let mut by_root: HashMap<String, (PathBuf, String)> = HashMap::new();
    for exe in played.iter().filter(|exe| is_candidate(exe)) {
        if let Some(root) = root_of(Path::new(exe), containers) {
            by_root.entry(paths::key(&root.to_string_lossy())).or_insert_with(|| (root, exe.clone()));
        }
    }
    let mut all: Vec<_> = by_root.into_values().collect();
    all.sort();
    all
}

fn is_candidate(exe: &str) -> bool {
    static NOT: OnceLock<Regex> = OnceLock::new();
    let key = paths::key(exe);
    let stem = Path::new(&key).file_stem().unwrap_or_default().to_string_lossy().into_owned();
    // Lo de Steam y Xbox lo dan sus tiendas, con mejor nombre.
    !key.contains(r"\steamapps\")
        && !key.contains(r"\windowsapps\")
        && !key.contains(r"\xboxgames\")
        && !key.contains(r":\windows\")
        && !emulators::is_emulator(&format!("{stem}.exe"))
        && !NOT.get_or_init(|| Regex::new(NOT_GAMES).unwrap()).is_match(&stem)
}

fn without(items: Vec<(PathBuf, String)>, games: &[DetectedGame]) -> Vec<(PathBuf, String)> {
    let games: Vec<String> = games.iter().map(|g| paths::key(&g.path)).collect();
    items
        .into_iter()
        .filter(|(root, _)| {
            let root = paths::key(&root.to_string_lossy());
            !games.iter().any(|g| *g == root || paths::is_inside(g, &root) || paths::is_inside(&root, g))
        })
        .collect()
}

/// Sube desde el ejecutable solo mientras haya indicios de seguir dentro del mismo juego:
/// quedarse corto mide de menos, pero pasarse contaria carpetas ajenas.
fn root_of(exe: &Path, containers: &[String]) -> Option<PathBuf> {
    let mut current = exe.parent()?.to_path_buf();
    if is_container(&current, containers) {
        return None;
    }
    for _ in 0..MAX_CLIMB {
        let Some(parent) = current.parent().filter(|p| !is_container(p, containers)) else { break };
        if !belongs(&current, parent) {
            break;
        }
        current = parent.to_path_buf();
    }
    Some(current)
}

fn is_container(dir: &Path, containers: &[String]) -> bool {
    let Some(name) = dir.file_name() else { return true };
    SHELVES.contains(&name.to_string_lossy().to_lowercase().as_str())
        || containers.contains(&paths::key(&dir.to_string_lossy()))
}

fn belongs(child: &Path, parent: &Path) -> bool {
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let (child, up) = (name(child), name(parent));
    INNER.contains(&child.as_str())
        // Unreal deja el motor al lado de la carpeta del juego.
        || parent.join("Engine").is_dir()
        // `Juego (2025)\Juego`.
        || (child.len() >= 3 && up.starts_with(&child))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe(root: &Path, rel: &str) -> String {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "").unwrap();
        p.to_string_lossy().into_owned()
    }

    fn roots(root: &Path, played: &[String]) -> Vec<String> {
        let base = paths::clean(&root.to_string_lossy());
        candidates(played, &[paths::key(&base), paths::key(&format!(r"{base}\AppData\Roaming"))])
            .into_iter()
            .map(|(p, _)| p.to_string_lossy()[base.len() + 1..].to_string())
            .collect()
    }

    #[test]
    fn encuentra_la_carpeta_del_juego() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let unreal = exe(d, r"Aventura (2025)\Aventura\Aventura\Binaries\Win64\Aventura-Win64-Shipping.exe");
        std::fs::create_dir_all(d.join(r"Aventura (2025)\Aventura\Engine")).unwrap();
        std::fs::create_dir_all(d.join(r"Aventura (2025)\Banda sonora")).unwrap();
        let played = [
            unreal,
            exe(d, r"AppData\Roaming\Cubos\install\release\package\game\latest\Client\Cubos.exe"),
            exe(d, r"Juegos\Doom\doom.exe"),
            exe(d, r"Juegos\Doom\bin\doom64.exe"),
            // Sin indicios no se sube: `Varios` puede tener de todo.
            exe(d, r"Varios\Tetris\tetris.exe"),
            // Suelto en una carpeta comun: no hay carpeta que medir.
            exe(d, "suelto.exe"),
        ];
        assert_eq!(roots(d, &played), [r"AppData\Roaming\Cubos", "Aventura (2025)", r"Juegos\Doom", r"Varios\Tetris"]);
    }

    #[test]
    fn descarta_lo_que_no_es_un_juego_suelto() {
        for exe in [
            r"D:\SteamLibrary\steamapps\common\Doom\doom.exe",
            r"C:\XboxGames\Doom\Content\doom.exe",
            r"C:\curseforge\java\bin\javaw.exe",
            r"C:\Roblox\RobloxStudioBeta.exe",
            r"D:\Emus\pcsx2-qt.exe",
            r"D:\Juego\Uninstall.exe",
        ] {
            assert!(!is_candidate(exe), "{exe} no deberia aparecer");
        }
        assert!(is_candidate(r"D:\Skate\Skate.exe"));
    }

    #[test]
    fn no_repite_lo_que_ya_se_encontro() {
        let item = |p: &str| (PathBuf::from(p), String::new());
        let found = [
            DetectedGame::new("Skate", r"D:\Skate", 1, Platform::Ea),
            DetectedGame::new("Roblox", r"C:\Roblox\Versions\v1", 1, Platform::Other),
        ];
        let items = vec![item(r"d:\skate"), item(r"D:\Skate\mod"), item(r"C:\Roblox"), item(r"D:\Skate 2")];
        assert_eq!(without(items, &found), [item(r"D:\Skate 2")]);
    }
}
