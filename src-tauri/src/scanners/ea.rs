use std::path::Path;

use winreg::RegKey;

use super::Ctx;
use crate::types::{DetectedGame, Platform};
use crate::{paths, registry};

/// Aqui registran su carpeta los juegos de EA App y los heredados de Origin.
const GAME_KEYS: &[&str] = &[
    r"SOFTWARE\WOW6432Node\EA Games",
    r"SOFTWARE\EA Games",
    r"SOFTWARE\WOW6432Node\Origin Games",
    r"SOFTWARE\WOW6432Node\Electronic Arts",
    r"SOFTWARE\Electronic Arts",
];

/// Componentes de la propia EA App que comparten esas claves.
const CLIENT: &[&str] = &["ea core", "ea desktop", "eadm", "ea app", "origin"];

pub fn is_publisher(publisher: &str) -> bool {
    publisher.to_lowercase().starts_with("electronic arts")
}

pub fn scan(ctx: &Ctx) -> Result<Vec<DetectedGame>, String> {
    Ok(read(ctx, &registry::local_machine()))
}

fn read(ctx: &Ctx, machine: &RegKey) -> Vec<DetectedGame> {
    // Primero los programas instalados, que traen el nombre tal como lo ve el usuario.
    let installed = ctx
        .installed()
        .iter()
        .filter(|i| is_publisher(&i.publisher) && !i.key.starts_with("Steam App"))
        .map(|i| (i.name.clone(), i.location.clone()));

    let keyed = GAME_KEYS.iter().flat_map(|k| registry::children(machine.open_subkey(k).ok())).filter_map(|(id, key)| {
        let path = ["Install Dir", "InstallDir", "InstallLocation"].iter().find_map(|v| registry::text(&key, v))?;
        let path = paths::clean(&path);
        let name = registry::text(&key, "DisplayName")
            .or_else(|| path.rsplit('\\').next().map(str::to_string))
            .unwrap_or_else(|| id.clone());
        (!CLIENT.contains(&id.to_lowercase().as_str())).then_some((name, path))
    });

    let mut games: Vec<DetectedGame> = Vec::new();
    for (name, path) in installed.chain(keyed) {
        let is_client = CLIENT.contains(&name.to_lowercase().as_str())
            || Path::new(&path).join("EADesktop.exe").exists();
        let repeated = games.iter().any(|g| paths::key(&g.path) == paths::key(&path));
        if is_client || repeated || !ctx.ctl.proceed() || !paths::is_dir(&path) {
            continue;
        }
        games.push(DetectedGame::new(name, &path, ctx.size(&path), Platform::Ea));
    }
    games
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::ScanControl;
    use crate::registry::{fake, Installed};

    fn installed(key: &str, name: &str, location: &str) -> Installed {
        Installed {
            key: key.into(),
            name: name.into(),
            publisher: "Electronic Arts, Inc.".into(),
            location: paths::clean(location),
            ..Default::default()
        }
    }

    #[test]
    fn junta_las_dos_listas_sin_repetir_ni_incluir_el_cliente() {
        let tmp = tempfile::tempdir().unwrap();
        let jedi = fake::game_dir(tmp.path(), "Jedi Survivor", 900);
        let sims = fake::game_dir(tmp.path(), "The Sims 4", 400);
        let client = fake::game_dir(tmp.path(), "EA Desktop", 10);
        let steam = fake::game_dir(tmp.path(), "FC 26", 20);
        let machine = fake::hive(
            tmp.path(),
            &[
                (r"SOFTWARE\WOW6432Node\EA Games\Jedi", "Install Dir", &format!(r"{jedi}\")),
                (r"SOFTWARE\EA Games\The Sims 4", "Install Dir", &sims),
                (r"SOFTWARE\Electronic Arts\EA Desktop", "InstallLocation", &client),
            ],
        );
        let ctl = ScanControl::default();
        let ctx = Ctx::with_installed(
            &ctl,
            vec![
                installed("{A}", "STAR WARS Jedi: Survivor™", &jedi),
                installed("{B}", "EA app", &client),
                installed("Steam App 3405690", "EA SPORTS FC™ 26", &steam),
            ],
        );
        let games = read(&ctx, &machine);
        let found: Vec<_> = games.iter().map(|g| (g.name.as_str(), g.size_bytes)).collect();
        assert_eq!(found, [("STAR WARS Jedi: Survivor™", 900), ("The Sims 4", 400)]);
    }
}
