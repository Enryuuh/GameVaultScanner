use winreg::RegKey;

use super::Ctx;
use crate::types::{DetectedGame, Platform};
use crate::{paths, registry};

pub fn scan(ctx: &Ctx) -> Result<Vec<DetectedGame>, String> {
    Ok(read(ctx, &registry::local_machine()))
}

fn read(ctx: &Ctx, machine: &RegKey) -> Vec<DetectedGame> {
    let installs = machine.open_subkey(r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs").ok();
    registry::children(installs)
        .into_iter()
        .filter_map(|(id, key)| {
            let path = registry::text(&key, "InstallDir").map(|p| paths::clean(&p))?;
            if !ctx.ctl.proceed() || !paths::is_dir(&path) {
                return None;
            }
            // La clave no trae el nombre; la entrada de desinstalacion si.
            let uninstall_key = format!("Uplay Install {id}");
            let name = ctx
                .installed()
                .iter()
                .find(|i| i.key.eq_ignore_ascii_case(&uninstall_key))
                .map(|i| i.name.clone())
                .or_else(|| path.rsplit('\\').next().map(str::to_string))?;
            let mut game = DetectedGame::new(name, &path, ctx.size(&path), Platform::Ubisoft);
            game.app_id = Some(id);
            Some(game)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::ScanControl;
    use crate::registry::{fake, Installed};

    #[test]
    fn nombre_de_la_entrada_de_desinstalacion_o_de_la_carpeta() {
        let tmp = tempfile::tempdir().unwrap();
        // Ubisoft guarda la ruta con barras normales y una al final.
        let slashes = |p: String| p.replace('\\', "/") + "/";
        let mirage = slashes(fake::game_dir(tmp.path(), "ACMirage", 300));
        let anno = slashes(fake::game_dir(tmp.path(), "Anno 1800", 50));
        let machine = fake::hive(
            tmp.path(),
            &[
                (r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\6100", "InstallDir", &mirage),
                (r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\4553", "InstallDir", &anno),
                (r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\1", "InstallDir", "C:/no-existe-gamevault/"),
            ],
        );
        let ctl = ScanControl::default();
        let entry = Installed {
            key: "Uplay Install 6100".into(),
            name: "Assassin's Creed Mirage".into(),
            ..Default::default()
        };
        let mut games = read(&Ctx::with_installed(&ctl, vec![entry]), &machine);
        games.sort_by_key(|g| g.size_bytes);
        let found: Vec<_> = games.iter().map(|g| (g.name.as_str(), g.size_bytes)).collect();
        assert_eq!(found, [("Anno 1800", 50), ("Assassin's Creed Mirage", 300)]);
    }
}
