use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use super::{env_dir, files_with_ext, program_data, Ctx};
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
    #[serde(skip)]
    last_played: Option<u64>,
}

/// Una instalacion segun Epic Games Launcher 2.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Installation {
    dir: String,
    item_id: String,
    artifact_id: String,
    installation_id: String,
    parent_installation_id: Option<String>,
    launch_executable: Option<String>,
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

/// Manifiestos del lanzador antiguo. El nuevo los vacia al estrenarse.
fn old_manifests() -> PathBuf {
    program_data().join(r"Epic\EpicGamesLauncher\Data\Manifests")
}

/// Datos de Epic Games Launcher 2, de finales de 2026.
fn new_data() -> PathBuf {
    env_dir("LOCALAPPDATA", "").join("com.epicgames.eglv2")
}

pub fn scan(ctx: &Ctx) -> Result<Vec<DetectedGame>, String> {
    let mut manifests = read_new(&new_data());
    for file in files_with_ext(&old_manifests(), "item").unwrap_or_default() {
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

/// Todas las carpetas que Epic conoce, tambien las de herramientas y descargas a medias.
/// `None` si algo no se pudo leer: sin saberlas todas no se puede decir que una sobre.
pub fn known_folders() -> Option<Vec<String>> {
    known_in(&new_data(), &old_manifests(), &program_data().join(r"Epic\UnrealEngineLauncher\LauncherInstalled.dat"))
}

fn known_in(new: &Path, old: &Path, common: &Path) -> Option<Vec<String>> {
    let installs = new.join("installations.jsonl");
    // Sin ningun lanzador no hay lista con la que comparar.
    if !installs.is_file() && !old.is_dir() {
        return None;
    }
    let mut found = Vec::new();
    if installs.is_file() {
        for line in std::fs::read_to_string(installs).ok()?.lines().filter(|l| !l.trim().is_empty()) {
            found.push(serde_json::from_str::<Installation>(line).ok()?.dir);
        }
    }
    for dir in [old.to_path_buf(), old.join("Pending")] {
        for file in files_with_ext(&dir, "item").unwrap_or_default() {
            found.push(serde_json::from_slice::<Manifest>(&std::fs::read(file).ok()?).ok()?.install_location);
        }
    }
    // Lista comun a los dos lanzadores.
    if common.is_file() {
        let list: Value = serde_json::from_slice(&std::fs::read(common).ok()?).ok()?;
        let folders = list["InstallationList"].as_array().into_iter().flatten();
        found.extend(folders.filter_map(|i| i["InstallLocation"].as_str().map(str::to_string)));
    }
    found.retain(|path| !path.is_empty());
    Some(found)
}

fn read_new(dir: &Path) -> Vec<Manifest> {
    let Ok(installs) = std::fs::read(dir.join("installations.jsonl")) else { return Vec::new() };
    // El nombre y la ultima partida son un extra: sin ellos vale el de la carpeta.
    let json = |rel: &str| -> Value {
        std::fs::read(dir.join(rel)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    };
    from_new(&String::from_utf8_lossy(&installs), &json(r"cache\prod\catalog-cache.json"), &json("last-played.json"))
}

/// Una instalacion por linea. La primera es una cabecera, y la ultima puede estar a medio escribir.
fn from_new(installs: &str, catalog: &Value, played: &Value) -> Vec<Manifest> {
    installs
        .lines()
        .filter_map(|line| serde_json::from_str::<Installation>(line).ok())
        .filter(|i| !i.dir.is_empty())
        .map(|i| {
            let item = &catalog["items"][&i.item_id]["item"];
            let folder = || paths::clean(&i.dir).rsplit('\\').next().unwrap_or_default().to_string();
            let mut categories: Vec<String> = item["categories"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c["path"].as_str().map(str::to_string))
                .collect();
            if i.artifact_id.starts_with("UE_") {
                categories = vec!["engines".into()];
            }
            Manifest {
                display_name: item["title"].as_str().map_or_else(folder, str::to_string),
                last_played: last_played(played, &i.item_id),
                install_location: i.dir,
                app_name: i.installation_id,
                main_game_app_name: i.parent_installation_id.unwrap_or_default(),
                launch_executable: i.launch_executable.unwrap_or_default().replace('/', "\\"),
                catalog_item_id: i.item_id,
                app_categories: categories,
                install_size: 0,
            }
        })
        .collect()
}

/// `{cuenta: {"espacio:articulo:version": fecha}}`. Vale la mas reciente de todas las cuentas.
fn last_played(played: &Value, item: &str) -> Option<u64> {
    let accounts = played.as_object()?.values().filter_map(Value::as_object);
    accounts
        .flatten()
        .filter(|(key, _)| !item.is_empty() && key.split(':').any(|part| part == item))
        .filter_map(|(_, date)| epoch_ms(date.as_str()?))
        .max()
}

/// Milisegundos desde epoch de una fecha como `2026-09-02T20:38:13.287+00:00`, siempre en UTC.
fn epoch_ms(date: &str) -> Option<u64> {
    let part = |from: usize, to: usize| date.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    let seconds = part(11, 13)? * 3600 + part(14, 16)? * 60 + part(17, 19)?;
    // Dias desde 1970 contando los anos desde marzo, para que el bisiesto quede al final.
    let (y, m) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + day - 1 - 719_468;
    u64::try_from((days * 86_400 + seconds) * 1000).ok()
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
            game.last_played = group.iter().filter_map(|m| m.last_played).max();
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
    fn lanzador_nuevo() {
        let installs = concat!(
            r#"{"version":1,"writtenAt":"2026-12-27T02:42:43Z","entries":4}"#, "\n",
            r#"{"installationId":"B","complete":true,"dir":"C:\\Epic\\Fortnite","itemId":"extra","artifactId":"94bc","parentInstallationId":"C","launchExecutable":""}"#, "\n",
            r#"{"installationId":"C","complete":false,"dir":"C:\\Epic\\Fortnite","itemId":"4fe7","artifactId":"Fortnite","launchExecutable":"Win64/Fortnite.exe"}"#, "\n",
            r#"{"installationId":"U","dir":"D:\\UE_5.6","itemId":"ue","artifactId":"UE_5.6"}"#, "\n",
            r#"{"installationId":"S","dir":"D:/Epic/Sin catalogo/","itemId":"nada","artifactId":"x","parentInstallationId":null}"#, "\n",
            r#"{"installationId":"Z","dir":"D:\\A med"#,
        );
        let catalog = serde_json::json!({"items": {
            "4fe7": {"item": {"title": "Fortnite", "categories": [{"path": "games"}, {"path": "applications"}]}},
            "extra": {"item": {"title": "Contenido extra", "categories": [{"path": "addons"}]}},
        }});
        let played = serde_json::json!({
            "cuenta": {"fn:4fe7:Fortnite": "2026-09-02T20:38:13.287+00:00"},
            "otra": {"fn:4fe7:Fortnite": "2025-01-01T00:00:00Z", "fn:extra:x": "ayer"},
        });
        let found = from_new(installs, &catalog, &played);
        assert_eq!(found.len(), 4);
        let games = group(found, |exe| Some(exe.to_string()));
        let rows: Vec<_> = games.iter().map(|g| (g.name.as_str(), g.path.as_str(), g.last_played, g.cover.as_deref())).collect();
        assert_eq!(
            rows,
            [
                ("Fortnite", r"C:\Epic\Fortnite", Some(1_788_381_493_000), Some(r"C:\Epic\Fortnite\Win64\Fortnite.exe")),
                ("Sin catalogo", r"D:\Epic\Sin catalogo", None, None),
            ]
        );
        // Sin catalogo ni fechas tambien salen.
        assert_eq!(from_new(installs, &Value::Null, &Value::Null)[1].display_name, "Fortnite");
    }

    #[test]
    fn sin_la_lista_entera_no_dice_que_conoce() {
        let tmp = tempfile::tempdir().unwrap();
        let (new, old, common) = (tmp.path().join("nuevo"), tmp.path().join("viejo"), tmp.path().join("lista.dat"));
        let known = || known_in(&new, &old, &common);
        assert_eq!(known(), None);

        std::fs::create_dir_all(old.join("Pending")).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(old.join(r"Pending\a.item"), r#"{"InstallLocation":"D:\\Bajando"}"#).unwrap();
        std::fs::write(new.join("installations.jsonl"), "{\"version\":1}\n{\"dir\":\"D:\\\\Uno\"}\n").unwrap();
        std::fs::write(&common, r#"{"InstallationList":[{"InstallLocation":"D:\\Dos"}]}"#).unwrap();
        assert_eq!(known().unwrap(), [r"D:\Uno", r"D:\Bajando", r"D:\Dos"]);

        // Una linea a medio escribir puede ser justo el juego que falta.
        std::fs::write(new.join("installations.jsonl"), "{\"dir\":\"D:\\\\Uno\"}\n{\"dir\":\"D:").unwrap();
        assert_eq!(known(), None);
    }

    #[test]
    fn fechas_de_epic() {
        assert_eq!(epoch_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(epoch_ms("2024-02-29T12:00:00.000+00:00"), Some(1_709_208_000_000));
        assert_eq!(epoch_ms("2026-09"), None);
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
