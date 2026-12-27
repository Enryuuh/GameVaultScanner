//! Desinstalacion. La app nunca borra carpetas: siempre delega en el desinstalador oficial,
//! y si no lo encuentra abre la carpeta para que decida el usuario.

use std::path::Path;

use windows::core::{HSTRING, PCWSTR};
use windows::Management::Deployment::PackageManager;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::registry::{self, Installed};
use crate::scanners::minecraft;
use crate::types::{DetectedGame, Platform, UninstallResult};
use crate::paths;

#[derive(Debug, PartialEq)]
enum Action {
    /// Abre el cliente de la tienda, que pide confirmacion.
    Client { url: String, message: &'static str },
    Package(String),
    Program { exe: String, args: String },
    OpenFolder,
}

pub fn uninstall(game: &DetectedGame) -> UninstallResult {
    let outcome = match plan(game, &registry::installed()) {
        Action::Client { url, message } => shell_open(&url, "").map(|_| message.to_string()),
        Action::Package(name) => remove_package(&name).map(|_| "Juego desinstalado.".to_string()),
        Action::Program { exe, args } => {
            shell_open(&exe, &args).map(|_| "Se abrió el desinstalador del juego.".to_string())
        }
        Action::OpenFolder => {
            let opened = open_path(&game.path);
            Err(match opened {
                Ok(()) => "No hay un desinstalador registrado. Se abrió la carpeta del juego.".into(),
                Err(e) => format!("No hay un desinstalador registrado y no se pudo abrir la carpeta: {e}"),
            })
        }
    };
    match outcome {
        Ok(message) => UninstallResult { ok: true, message },
        Err(message) => UninstallResult { ok: false, message },
    }
}

fn plan(game: &DetectedGame, installed: &[Installed]) -> Action {
    let id = game.app_id.as_deref().unwrap_or_default();
    match game.platform {
        Platform::Other if id == minecraft::DATA_ID => Action::OpenFolder,
        Platform::Steam if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => Action::Client {
            url: format!("steam://uninstall/{id}"),
            message: "Se abrió Steam. Confirma allí la desinstalación.",
        },
        Platform::Xbox if !id.is_empty() => Action::Package(id.to_string()),
        Platform::Epic => Action::Client {
            url: "com.epicgames.launcher://apps".into(),
            message: "Se abrió Epic Games Launcher. Desinstala el juego desde su biblioteca.",
        },
        Platform::Battlenet => Action::Client {
            url: "battlenet://".into(),
            message: "Se abrió Battle.net. Desinstala el juego desde ahí.",
        },
        Platform::Ea | Platform::Ubisoft | Platform::Gog | Platform::Other => {
            find_uninstaller(&game.path, installed).map_or(Action::OpenFolder, |(exe, args)| Action::Program { exe, args })
        }
        _ => Action::OpenFolder,
    }
}

/// La entrada debe apuntar a la carpeta del juego o a una subcarpeta suya. Nunca a una
/// carpeta superior: ejecutaria el desinstalador de otro programa que la comparte. En una
/// subcarpeta solo vale si la dijo el instalador: deducida puede ser de una herramienta.
fn find_uninstaller(path: &str, installed: &[Installed]) -> Option<(String, String)> {
    let target = paths::key(path);
    let usable = || installed.iter().filter(|i| !i.uninstall.is_empty());
    usable()
        .find(|i| paths::key(&i.location) == target)
        .or_else(|| usable().find(|i| i.declared && paths::is_inside(&paths::key(&i.location), &target)))
        .and_then(|i| split_command(&i.uninstall))
}

/// Separa programa y argumentos. Muchos instaladores escriben la ruta con espacios y sin
/// comillas, asi que entonces se corta tras el primer `.exe`.
fn split_command(command: &str) -> Option<(String, String)> {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        let (exe, args) = rest.split_once('"')?;
        return (!exe.is_empty()).then(|| (exe.to_string(), args.trim().to_string()));
    }
    let lower = command.to_ascii_lowercase();
    let end = lower
        .match_indices(".exe")
        .map(|(i, m)| i + m.len())
        .find(|end| command[*end..].is_empty() || command[*end..].starts_with(' '))?;
    Some((command[..end].to_string(), command[end..].trim().to_string()))
}

fn remove_package(full_name: &str) -> Result<(), String> {
    let run = || -> windows::core::Result<_> {
        PackageManager::new()?.RemovePackageAsync(&HSTRING::from(full_name))?.join()
    };
    let result = run().map_err(|e| format!("No se pudo desinstalar: {}", e.message()))?;
    match result.ErrorText() {
        Ok(text) if !text.is_empty() => Err(format!("No se pudo desinstalar: {}", text.to_string_lossy())),
        _ => Ok(()),
    }
}

/// La papelera no es una carpeta: es una vista que junta la de cada disco.
pub const RECYCLE_BIN: &str = "shell:RecycleBinFolder";

/// Abre una carpeta, o la que contiene el archivo dejandolo seleccionado.
pub fn open_path(path: &str) -> Result<(), String> {
    if path == RECYCLE_BIN {
        return shell_open(path, "");
    }
    let p = Path::new(path);
    if p.is_dir() {
        shell_open(path, "")
    } else if p.exists() {
        // Nunca se "abre" un archivo: eso lo ejecutaria.
        shell_open("explorer.exe", &format!("/select,\"{path}\""))
    } else {
        Err(format!("Ya no existe {path}"))
    }
}

/// `ShellExecute` y no un proceso directo: resuelve protocolos y pide permisos de
/// administrador cuando el desinstalador los necesita.
fn shell_open(target: &str, args: &str) -> Result<(), String> {
    let (target_w, args_w) = (HSTRING::from(target), HSTRING::from(args));
    let code = unsafe {
        ShellExecuteW(None, PCWSTR::null(), &target_w, &args_w, PCWSTR::null(), SW_SHOWNORMAL)
    };
    // Por contrato, un valor de 32 o menos es un error.
    if code.0 as usize > 32 {
        Ok(())
    } else {
        Err(format!("Windows no pudo abrir {target} (código {})", code.0 as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(location: &str, uninstall: &str) -> Installed {
        Installed { location: paths::clean(location), uninstall: uninstall.into(), declared: true, ..Default::default() }
    }

    fn game(path: &str, platform: Platform, id: Option<&str>) -> DetectedGame {
        let mut g = DetectedGame::new("X", path, 1, platform);
        g.app_id = id.map(str::to_string);
        g
    }

    #[test]
    fn separa_programa_y_argumentos() {
        let s = |c| split_command(c).unwrap();
        assert_eq!(
            s(r#""C:\Riot Games\Riot Client\RiotClientServices.exe" --uninstall-product=lol"#),
            (r"C:\Riot Games\Riot Client\RiotClientServices.exe".into(), "--uninstall-product=lol".into())
        );
        assert_eq!(s(r"C:\Mis Juegos\unins000.exe /S"), (r"C:\Mis Juegos\unins000.exe".into(), "/S".into()));
        assert_eq!(s("MsiExec.exe /X{ABC}"), ("MsiExec.exe".into(), "/X{ABC}".into()));
        assert_eq!(s(r"C:\a.exeb\un.EXE"), (r"C:\a.exeb\un.EXE".into(), "".into()));
        assert_eq!(split_command(""), None);
        assert_eq!(split_command("algo raro"), None);
    }

    #[test]
    fn no_usa_el_desinstalador_de_una_carpeta_superior() {
        let installed = [entry(r"F:\Epic Games\", "\"F:\\launcher\\un.exe\"")];
        let g = game(r"F:\Epic Games\MiJuego", Platform::Other, None);
        assert_eq!(plan(&g, &installed), Action::OpenFolder);
    }

    #[test]
    fn los_mundos_de_minecraft_no_tienen_desinstalador() {
        let installed = [entry(r"C:\u\.minecraft", "\"C:\\u\\.minecraft\\Uninstall.exe\"")];
        let g = game(r"C:\u\.minecraft", Platform::Other, Some(minecraft::DATA_ID));
        assert_eq!(plan(&g, &installed), Action::OpenFolder);
    }

    #[test]
    fn una_carpeta_deducida_no_vale_para_un_programa_interior() {
        let mut inner = entry(r"D:\Juego\herramienta", "\"D:\\otro.exe\"");
        inner.declared = false;
        assert_eq!(plan(&game(r"D:\Juego", Platform::Other, None), &[inner]), Action::OpenFolder);
    }

    #[test]
    fn prefiere_la_ruta_exacta() {
        let installed = [
            entry(r"D:\Juego\bin", "\"D:\\otro.exe\""),
            entry("D:/Juego/", "\"D:\\bueno.exe\" /x"),
        ];
        let g = game(r"D:\Juego", Platform::Gog, None);
        assert_eq!(plan(&g, &installed), Action::Program { exe: r"D:\bueno.exe".into(), args: "/x".into() });
    }

    #[test]
    fn steam_solo_acepta_identificadores_numericos() {
        let ok = plan(&game(r"D:\x", Platform::Steam, Some("105600")), &[]);
        assert!(matches!(ok, Action::Client { url, .. } if url == "steam://uninstall/105600"));
        assert_eq!(plan(&game(r"D:\x", Platform::Steam, Some("1/../run/5")), &[]), Action::OpenFolder);
        assert_eq!(plan(&game(r"D:\x", Platform::Steam, None), &[]), Action::OpenFolder);
    }
}
