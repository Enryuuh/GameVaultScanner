use serde::Deserialize;

use super::{files_with_ext, program_data, Ctx};
use crate::paths;
use crate::types::{DetectedGame, Platform};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Manifest {
    display_name: String,
    install_location: String,
    install_size: u64,
    app_name: String,
    main_game_app_name: String,
    launch_executable: String,
    catalog_item_id: String,
    app_categories: Vec<String>,
}

impl Manifest {
    fn is_main(&self) -> bool {
        self.main_game_app_name.is_empty() || self.main_game_app_name == self.app_name
    }

    /// Unreal Engine y otras herramientas comparten formato con los juegos.
    fn is_game(&self) -> bool {
        self.app_categories.is_empty() || self.app_categories.iter().any(|c| c == "games")
    }
}

pub fn scan(ctx: &Ctx) -> Result<Vec<DetectedGame>, String> {
    let dir = program_data().join(r"Epic\EpicGamesLauncher\Data\Manifests");
    let Some(files) = files_with_ext(&dir, "item") else { return Ok(Vec::new()) };

    let mut manifests = Vec::new();
    for file in files {
        let parsed = std::fs::read(&file).map_err(|e| e.to_string()).and_then(|bytes| {
            serde_json::from_slice::<Manifest>(&bytes).map_err(|e| e.to_string())
        });
        match parsed {
            Ok(m) => manifests.push(m),
            Err(e) => ctx.warn(format!("Manifiesto de Epic ilegible ({}): {e}", file.display())),
        }
    }

    Ok(group(manifests, |exe| ctx.icon(exe))
        .into_iter()
        .filter(|g| ctx.ctl.proceed() && paths::is_dir(&g.path))
        .map(|mut g| {
            let measured = ctx.size(&g.path);
            if measured > 0 {
                g.size_bytes = measured;
            }
            g
        })
        .collect())
}

/// Los complementos tienen su propio manifiesto en la misma carpeta que el juego: Fortnite
/// trae tres. Se agrupan bajo el juego principal y se suman los tamanos declarados.
fn group(manifests: Vec<Manifest>, icon: impl Fn(&str) -> Option<String>) -> Vec<DetectedGame> {
    let mut groups: Vec<(String, Vec<Manifest>)> = Vec::new();
    for m in manifests {
        if m.display_name.is_empty() || m.install_location.is_empty() {
            continue;
        }
        let key = paths::key(&m.install_location);
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, g)) => g.push(m),
            None => groups.push((key, vec![m])),
        }
    }

    groups
        .into_iter()
        .filter_map(|(_, group)| {
            let main = group.iter().find(|m| m.is_main()).unwrap_or(&group[0]);
            if main.is_main() && !main.is_game() {
                return None;
            }
            let size = group.iter().map(|m| m.install_size).sum();
            let mut game =
                DetectedGame::new(main.display_name.as_str(), &main.install_location, size, Platform::Epic);
            let id = if main.catalog_item_id.is_empty() { &main.app_name } else { &main.catalog_item_id };
            game.app_id = Some(id.clone()).filter(|s| !s.is_empty());
            // La carpeta de Fortnite no tiene ningun `.exe` a la vista: el manifiesto dice cual es.
            game.cover = Some(&main.launch_executable)
                .filter(|exe| !exe.is_empty())
                .and_then(|exe| icon(&format!(r"{}\{exe}", main.install_location)));
            Some(game)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(json: &str) -> Manifest {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn los_complementos_se_suman_al_juego() {
        let games = group(vec![
            m(r#"{"DisplayName":"Contenido de LEGO® Fortnite","AppName":"94bc","MainGameAppName":"Fortnite","AppCategories":["hidden"],"InstallLocation":"C:\\Epic\\Fortnite","InstallSize":10}"#),
            m(r#"{"DisplayName":"Fortnite","AppName":"Fortnite","MainGameAppName":"","AppCategories":["games","applications"],"InstallLocation":"C:/Epic/Fortnite/","InstallSize":42,"LaunchExecutable":"Win64/Fortnite.exe"}"#),
        ], |exe| Some(paths::clean(exe)));
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].cover.as_deref(), Some(r"C:\Epic\Fortnite\Win64\Fortnite.exe"));
        assert_eq!((games[0].name.as_str(), games[0].size_bytes), ("Fortnite", 52));
    }

    #[test]
    fn unreal_engine_no_es_un_juego() {
        let ue = m(r#"{"DisplayName":"Unreal Engine","AppName":"UE_5.4","AppCategories":["public","engines"],"InstallLocation":"D:\\UE_5.4","InstallSize":9}"#);
        assert!(group(vec![ue], |_| None).is_empty());
    }

    #[test]
    fn manifiesto_sin_campos_se_ignora() {
        assert!(group(vec![m("{}")], |_| None).is_empty());
    }
}
