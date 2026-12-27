//! Juegos instalados fuera de las tiendas conocidas (Riot, Rockstar, Roblox, instaladores
//! sueltos...), a partir de la lista de programas de Windows.

use std::path::Path;
use std::sync::OnceLock;

use rayon::prelude::*;
use regex::Regex;

use super::{ea, files_with_ext, Ctx};
use crate::paths;
use crate::registry::Installed;
use crate::types::{DetectedGame, Platform};

/// Editoras de juegos. Se comparan palabras completas: "THQ" no debe casar dentro de otra.
const PUBLISHERS: &str = r"(?i)\b(valve|blizzard|activision|bethesda|cd projekt|rockstar|square enix|bandai namco|capcom|sega|konami|warner bros|wb games|2k|take-two|thq|paradox|devolver|team17|focus entertainment|deep silver|techland|fromsoftware|riot games|mihoyo|hoyoverse|cognosphere|roblox|mojang|wargaming|gaijin|nexon|ncsoft|krafton|kuro games|grinding gear|jagex|bungie|playstation|xbox game studios)\b";

/// Lanzadores, anticheat y herramientas que publican esas mismas editoras.
const NOT_GAMES: &str = r"(?i)\b(launcher|redlauncher|vanguard|riot client|battle\.net|social club|roblox studio|anti-?cheat|redistributable|runtime|driver|sdk|editor|dedicated server|mod tools)\b";

/// Tiendas con fuente propia: si el usuario la apaga, sus juegos no deben colarse por aqui.
const HANDLED_ELSEWHERE: &str = r"(?i)\b(ubisoft|gog\.com|epic games)\b";

pub fn scan(ctx: &Ctx) -> Result<Vec<DetectedGame>, String> {
    Ok(ctx
        .installed()
        .par_iter()
        .filter(|i| ctx.ctl.proceed() && is_candidate(i) && paths::is_dir(&i.location))
        .filter(|i| has_game_publisher(i) || has_game_engine(Path::new(&i.location)))
        .map(|i| DetectedGame::new(display_name(&i.name), &i.location, ctx.size(&i.location), Platform::Other))
        .collect())
}

/// Roblox se instala por usuario y mete su nombre en el titulo: "Roblox Player for ana".
fn display_name(name: &str) -> &str {
    if name.starts_with("Roblox Player") { "Roblox" } else { name }
}

fn regex(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

fn is_candidate(i: &Installed) -> bool {
    static NOT: OnceLock<Regex> = OnceLock::new();
    static ELSEWHERE: OnceLock<Regex> = OnceLock::new();
    !i.key.starts_with("Steam App ")
        && !i.key.starts_with("Uplay Install ")
        && !ea::is_publisher(&i.publisher)
        && !regex(&ELSEWHERE, HANDLED_ELSEWHERE).is_match(&i.publisher)
        // Por el desinstalador y no por la editora: los Blizzard antiguos no usan Battle.net.
        && !i.uninstall.to_lowercase().contains(r"\battle.net\")
        && !regex(&NOT, NOT_GAMES).is_match(&i.name)
}

fn has_game_publisher(i: &Installed) -> bool {
    static PUBLISHER: OnceLock<Regex> = OnceLock::new();
    regex(&PUBLISHER, PUBLISHERS).is_match(&i.publisher)
}

/// Para editoras desconocidas: la carpeta contiene un motor de juego.
fn has_game_engine(dir: &Path) -> bool {
    const FILES: &[&str] = &[
        "UnityPlayer.dll",
        "GameAssembly.dll",
        "steam_api64.dll",
        "steam_api.dll",
        r"Engine\Binaries\Win64",
        r"Engine\Binaries\ThirdParty",
        "data.win",
        "renpy",
        // RPG Maker, de XP a MZ.
        "Game.rgssad",
        "Game.rgss2a",
        "Game.rgss3a",
        r"www\js\rpg_core.js",
        r"js\rmmz_core.js",
    ];
    FILES.iter().any(|f| dir.join(f).exists())
        // Godot: los datos del juego, junto al ejecutable.
        || files_with_ext(dir, "pck").is_some_and(|found| !found.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, publisher: &str) -> Installed {
        Installed { name: name.into(), publisher: publisher.into(), ..Default::default() }
    }

    fn accepted(name: &str, publisher: &str) -> bool {
        let i = app(name, publisher);
        is_candidate(&i) && has_game_publisher(&i)
    }

    #[test]
    fn juegos_de_editoras_conocidas() {
        assert!(accepted("League of Legends", "Riot Games, Inc"));
        assert!(accepted("Grand Theft Auto V", "Rockstar Games"));
        assert!(accepted("Roblox Player for usuario", "Roblox Corporation"));
    }

    #[test]
    fn lanzadores_y_programas_fuera() {
        for (name, publisher) in [
            ("Riot Client", "Riot Games, Inc"),
            ("Riot Vanguard", "Riot Games, Inc."),
            ("Rockstar Games Launcher", "Rockstar Games"),
            ("REDlauncher", "CD Projekt RED"),
            ("Battle.net", "Blizzard Entertainment"),
            ("Roblox Studio for usuario", "Roblox Corporation"),
            ("Ollama version 0.32.9", "Ollama"),
            ("Blender", "Blender Foundation"),
            ("Brave", "Brave Software Inc"),
        ] {
            assert!(!accepted(name, publisher), "{name} no deberia aparecer");
        }
    }

    #[test]
    fn lo_de_otras_tiendas_no_se_cuela() {
        let mut steam = app("Half-Life", "Valve");
        steam.key = "Steam App 70".into();
        assert!(!is_candidate(&steam));
        assert!(!is_candidate(&app("Assassin's Creed Mirage", "Ubisoft")));
        assert!(!is_candidate(&app("Battlefield 6", "Electronic Arts, Inc.")));

        let mut wow = app("World of Warcraft", "Blizzard Entertainment");
        wow.uninstall = r#""C:\ProgramData\Battle.net\Agent\Blizzard Uninstaller.exe" --uid=wow"#.into();
        assert!(!is_candidate(&wow));
        // Uno clasico, con instalador propio, solo se ve por aqui.
        assert!(accepted("StarCraft", "Blizzard Entertainment"));
    }

    #[test]
    fn editora_desconocida_con_motor_de_juego() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!has_game_engine(dir.path()));
        std::fs::write(dir.path().join("UnityPlayer.dll"), "").unwrap();
        assert!(has_game_engine(dir.path()));

        let godot = tempfile::tempdir().unwrap();
        std::fs::write(godot.path().join("juego.pck"), "").unwrap();
        assert!(has_game_engine(godot.path()));
    }

    #[test]
    fn el_nombre_del_usuario_no_sale() {
        assert_eq!(display_name("Roblox Player for ana"), "Roblox");
        assert_eq!(display_name("League of Legends"), "League of Legends");
    }
}
