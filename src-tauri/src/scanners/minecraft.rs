//! Minecraft Java. La tienda solo instala un lanzador de unos megas: las versiones, los
//! mundos y los mods viven en otra carpeta, y cada gestor de modpacks tiene la suya.

use std::path::PathBuf;

use rayon::prelude::*;

use super::{home, known_folder, subdirs, Ctx};
use crate::registry;
use crate::types::{DetectedGame, Platform};
use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, FOLDERID_RoamingAppData};

/// Marca estas carpetas. TLauncher registra `.minecraft` como suya: su desinstalador se
/// llevaria los mundos, asi que [`crate::uninstall`] nunca lo busca.
pub const DATA_ID: &str = "minecraft";

struct Place {
    dir: PathBuf,
    name: &'static str,
    /// Subcarpeta que demuestra que se usa.
    proof: &'static str,
}

pub fn scan(ctx: &Ctx) -> Result<Vec<DetectedGame>, String> {
    let roaming = known_folder(&FOLDERID_RoamingAppData).unwrap_or_default();
    let local = known_folder(&FOLDERID_LocalAppData).unwrap_or_default();
    let curseforge = registry::user(r"SOFTWARE\Overwolf\CurseForge")
        .and_then(|k| registry::text(&k, "minecraft_root"))
        .map_or_else(|| home().join(r"curseforge\minecraft"), PathBuf::from);
    let place = |dir: PathBuf, name, proof| Place { dir, name, proof };
    Ok(find(
        ctx,
        &[
            place(roaming.join(".minecraft"), "Minecraft: tus mundos", "versions"),
            place(curseforge, "Minecraft de CurseForge", "Instances"),
            place(roaming.join("ModrinthApp"), "Minecraft de Modrinth", "profiles"),
            place(roaming.join("PrismLauncher"), "Minecraft de Prism", "instances"),
            place(roaming.join("ATLauncher"), "Minecraft de ATLauncher", "instances"),
            place(roaming.join("gdlauncher_next"), "Minecraft de GDLauncher", "instances"),
            place(roaming.join(".technic"), "Minecraft de Technic", "modpacks"),
            place(local.join(".ftba"), "Minecraft de FTB App", "instances"),
        ],
    ))
}

fn find(ctx: &Ctx, places: &[Place]) -> Vec<DetectedGame> {
    places
        .par_iter()
        .filter(|p| p.dir.is_absolute() && ctx.ctl.proceed() && !subdirs(&p.dir.join(p.proof)).is_empty())
        .map(|p| {
            let path = p.dir.to_string_lossy();
            let mut game = DetectedGame::new(p.name, &path, ctx.size(&path), Platform::Other);
            game.app_id = Some(DATA_ID.into());
            game
        })
        .collect()
}

/// Son datos sin icono propio, o con el de su lanzador: mejor el del Minecraft de la tienda.
pub fn share_cover(games: &mut [DetectedGame]) {
    let is_store = |g: &&DetectedGame| g.platform == Platform::Xbox && g.name.starts_with("Minecraft");
    let cover = games
        .iter()
        .filter(is_store)
        .max_by_key(|g| g.name.contains("Java"))
        .and_then(|g| g.cover.clone());
    if cover.is_some() {
        for game in games.iter_mut().filter(|g| g.app_id.as_deref() == Some(DATA_ID)) {
            game.cover = cover.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::ScanControl;

    #[test]
    fn solo_cuenta_lo_que_se_usa() {
        let dir = tempfile::tempdir().unwrap();
        let file = |rel: &str| {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, [0; 10]).unwrap();
        };
        file(r".minecraft\versions\1.21\1.21.jar");
        file(r".minecraft\saves\Mundo\level.dat");
        file(r"curse\Instances\Uno\a.jar");
        file(r"curse\Instances\Dos\a.jar");
        // Instalado y sin estrenar.
        std::fs::create_dir_all(dir.path().join(r"prism\instances")).unwrap();

        let place = |rel, name, proof| Place { dir: dir.path().join(rel), name, proof };
        let ctl = ScanControl::default();
        let mut got: Vec<_> = find(
            &Ctx::new(&ctl, &[]),
            &[
                place(".minecraft", "Java", "versions"),
                place("curse", "CurseForge", "Instances"),
                place("prism", "Prism", "instances"),
                place("nada", "Nada", "instances"),
            ],
        )
        .into_iter()
        .map(|g| (g.name, g.size_bytes))
        .collect();
        got.sort();
        assert_eq!(got, [("CurseForge".to_string(), 20), ("Java".to_string(), 20)]);
    }

    #[test]
    fn toma_la_imagen_de_la_tienda() {
        let game = |name: &str, platform, id: Option<&str>, cover: Option<&str>| {
            let mut g = DetectedGame::new(name, r"C:\x", 1, platform);
            (g.app_id, g.cover) = (id.map(Into::into), cover.map(Into::into));
            g
        };
        let mut games = [
            game("Minecraft: tus mundos", Platform::Other, Some(DATA_ID), None),
            game("Minecraft: Java Edition", Platform::Xbox, None, Some("java.png")),
            game("Minecraft for Windows", Platform::Xbox, None, Some("bedrock.png")),
        ];
        share_cover(&mut games);
        assert_eq!(games[0].cover.as_deref(), Some("java.png"));

        // Sin el de la tienda se queda el que tuviera.
        games[0].cover = Some("lanzador.ico".into());
        share_cover(&mut games[..1]);
        assert_eq!(games[0].cover.as_deref(), Some("lanzador.ico"));
    }
}
