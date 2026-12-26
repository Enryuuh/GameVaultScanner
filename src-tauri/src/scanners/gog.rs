use winreg::RegKey;

use super::Ctx;
use crate::types::{DetectedGame, Platform};
use crate::{paths, registry};

pub fn scan(ctx: &Ctx) -> Result<Vec<DetectedGame>, String> {
    Ok(read(ctx, &registry::local_machine()))
}

fn read(ctx: &Ctx, machine: &RegKey) -> Vec<DetectedGame> {
    let keys = [r"SOFTWARE\WOW6432Node\GOG.com\Games", r"SOFTWARE\GOG.com\Games"];
    keys.into_iter()
        .flat_map(|k| registry::children(machine.open_subkey(k).ok()))
        .filter_map(|(id, key)| {
            let name = registry::text(&key, "gameName")?;
            let path = registry::text(&key, "path").map(|p| paths::clean(&p))?;
            // Los DLC tienen clave propia y apuntan a la carpeta del juego.
            let is_dlc = registry::text(&key, "dependsOn").is_some();
            if is_dlc || !ctx.ctl.proceed() || !paths::is_dir(&path) {
                return None;
            }
            let mut game = DetectedGame::new(name, &path, ctx.size(&path), Platform::Gog);
            game.app_id = Some(id);
            Some(game)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::ScanControl;
    use crate::registry::fake::{game_dir, hive};

    #[test]
    fn juego_sin_repetir_sus_dlc() {
        let tmp = tempfile::tempdir().unwrap();
        let path = game_dir(tmp.path(), "The Witcher 3", 700);
        let (game, dlc, gone) = (
            r"SOFTWARE\WOW6432Node\GOG.com\Games\1207664643",
            r"SOFTWARE\WOW6432Node\GOG.com\Games\1430742190",
            r"SOFTWARE\GOG.com\Games\1",
        );
        let machine = hive(
            tmp.path(),
            &[
                (game, "gameName", "The Witcher 3"),
                (game, "path", &path),
                (game, "dependsOn", ""),
                (dlc, "gameName", "Blood and Wine"),
                (dlc, "path", &path),
                (dlc, "dependsOn", "1207664643"),
                (gone, "gameName", "Borrado"),
                (gone, "path", r"C:\no-existe-gamevault"),
            ],
        );
        let ctl = ScanControl::default();
        let games = read(&Ctx::new(&ctl, &[]), &machine);
        assert_eq!(games.len(), 1);
        assert_eq!((games[0].name.as_str(), games[0].size_bytes), ("The Witcher 3", 700));
        assert_eq!(games[0].app_id.as_deref(), Some("1207664643"));
        assert_eq!(games[0].platform, Platform::Gog);
    }
}
