//! Lectura del registro de Windows, incluida la lista de "Aplicaciones instaladas".

use std::collections::HashMap;

use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

use crate::paths;
use crate::types::CsvFormat;

const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL_32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

#[derive(Debug, Clone, Default)]
pub struct Installed {
    pub key: String,
    pub name: String,
    pub publisher: String,
    /// Ya normalizada con [`paths::clean`].
    pub location: String,
    pub uninstall: String,
    /// `.exe` o `.ico`, tal como lo escribe el instalador.
    pub icon: String,
    /// La carpeta la dice el instalador. Si no, se ha deducido de su icono o su desinstalador.
    pub declared: bool,
}

/// Algunos instaladores, como el de Roblox, guardan un nulo de mas: el texto acaba ahi.
pub fn text(key: &RegKey, name: &str) -> Option<String> {
    let value: String = key.get_value(name).ok()?;
    let clean = value.split('\0').next()?.trim();
    (!clean.is_empty()).then(|| clean.to_string())
}

/// La raiz de lo instalado para todo el equipo.
pub fn local_machine() -> RegKey {
    RegKey::predef(HKEY_LOCAL_MACHINE)
}

pub fn machine(path: &str) -> Option<RegKey> {
    local_machine().open_subkey(path).ok()
}

pub fn user(path: &str) -> Option<RegKey> {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(path).ok()
}

/// Subclaves con su nombre. Una clave que no existe es una lista vacia.
pub fn children(parent: Option<RegKey>) -> Vec<(String, RegKey)> {
    let Some(parent) = parent else { return Vec::new() };
    parent
        .enum_keys()
        .flatten()
        .filter_map(|name| parent.open_subkey(&name).ok().map(|key| (name, key)))
        .collect()
}

/// Programas instalados cuya carpeta se conoce o se puede deducir.
pub fn installed() -> Vec<Installed> {
    let entries = [machine(UNINSTALL), machine(UNINSTALL_32), user(UNINSTALL)].into_iter().flat_map(children);
    with_location(entries.filter_map(|(key, k)| {
        let read = |name| text(&k, name).unwrap_or_default();
        Some(Installed {
            key,
            name: text(&k, "DisplayName")?,
            publisher: read("Publisher"),
            location: paths::clean(&read("InstallLocation")),
            uninstall: read("UninstallString"),
            icon: read("DisplayIcon"),
            declared: false,
        })
    }))
}

/// Muchos instaladores no escriben la carpeta. Se deduce, salvo que otro programa la comparta:
/// entonces no se sabe de cual es, y desinstalar uno se llevaria el otro.
fn with_location(entries: impl Iterator<Item = Installed>) -> Vec<Installed> {
    let mut all: Vec<Installed> = entries
        .map(|mut i| {
            i.declared = !i.location.is_empty();
            if !i.declared {
                i.location = folder_of(&i.icon).or_else(|| folder_of(&i.uninstall)).unwrap_or_default();
            }
            i
        })
        .filter(|i| !i.location.is_empty())
        .collect();
    let mut uses: HashMap<String, usize> = HashMap::new();
    for i in &all {
        *uses.entry(paths::key(&i.location)).or_default() += 1;
    }
    all.retain(|i| i.declared || uses[&paths::key(&i.location)] == 1);
    all
}

/// Carpeta del `.exe` que abre una orden. Los instaladores guardados aparte no sirven.
fn folder_of(command: &str) -> Option<String> {
    const ELSEWHERE: &[&str] = &[r"\package cache\", r"\installshield installation information\", r":\windows\", r"\common files\"];
    let command = command.trim().trim_start_matches('"');
    let lower = command.to_ascii_lowercase();
    let exe = paths::clean(&command[..lower.find(".exe")? + 4]);
    let folder = std::path::Path::new(&exe).parent()?.to_string_lossy().into_owned();
    let key = format!("{}\\", paths::key(&folder));
    // `MsiExec.exe` a secas no tiene carpeta, y la raiz de un disco no es de nadie.
    (folder.len() > 3 && !ELSEWHERE.iter().any(|e| key.contains(e))).then_some(folder)
}

/// Ejecutables que Windows ha reconocido como juegos al abrirse, si siguen en el disco.
pub fn played() -> Vec<String> {
    let mut found: Vec<String> = children(user(r"System\GameConfigStore\Children"))
        .into_iter()
        .filter_map(|(_, k)| text(&k, "MatchedExeFullPath"))
        .map(|exe| paths::clean(&exe))
        .filter(|exe| std::path::Path::new(exe).is_file())
        .collect();
    found.sort();
    found.dedup();
    found
}

/// Los separadores de la region elegida en Windows.
pub fn csv_format() -> CsvFormat {
    let region = user(r"Control Panel\International");
    let read = |name, or: &str| region.as_ref().and_then(|k| text(k, name)).unwrap_or_else(|| or.into());
    CsvFormat { separator: read("sList", ","), decimal: read("sDecimal", ".") }
}

/// Registro de mentira en un archivo temporal, para probar tiendas que no estan instaladas.
#[cfg(test)]
pub mod fake {
    use super::*;

    /// Cada entrada es clave, valor y contenido. No toca el registro del usuario.
    pub fn hive(dir: &std::path::Path, entries: &[(&str, &str, &str)]) -> RegKey {
        let root = RegKey::load_app_key(dir.join("registro.dat"), false).unwrap();
        for (key, name, value) in entries {
            root.create_subkey(key).unwrap().0.set_value(name, value).unwrap();
        }
        root
    }

    /// Carpeta con un archivo de tantos bytes. Devuelve la ruta como la guarda el registro.
    pub fn game_dir(dir: &std::path::Path, name: &str, bytes: usize) -> String {
        let path = dir.join(name);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("datos.bin"), vec![0; bytes]).unwrap();
        path.to_string_lossy().into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_texto_acaba_en_el_primer_nulo() {
        let tmp = tempfile::tempdir().unwrap();
        let root = fake::hive(tmp.path(), &[("k", "nombre", " Roblox Player\0"), ("k", "vacio", "\0")]);
        let key = root.open_subkey("k").unwrap();
        assert_eq!(text(&key, "nombre").as_deref(), Some("Roblox Player"));
        assert_eq!(text(&key, "vacio"), None);
        assert_eq!(text(&key, "no existe"), None);
    }

    #[test]
    fn deduce_la_carpeta_que_falta() {
        let app = |name: &str, location: &str, icon: &str, uninstall: &str| Installed {
            name: name.into(),
            location: location.into(),
            icon: icon.into(),
            uninstall: uninstall.into(),
            ..Default::default()
        };
        let got: Vec<_> = with_location(
            [
                app("declarada", r"D:\A", r"C:\Otra\a.exe,0", ""),
                app("por icono", "", r#""D:\Mi juego\juego.exe",0"#, ""),
                app("por desinstalador", "", r"D:\C\icono.ico", r#""D:\C\unins000.exe" /S"#),
                app("msi", "", "", "MsiExec.exe /X{ABC}"),
                app("guardado aparte", "", r"C:\ProgramData\Package Cache\{1}\setup.exe", ""),
                app("comparte uno", "", r"D:\Suite\uno.exe", ""),
                app("comparte dos", "", r"D:\Suite\dos.exe", ""),
            ]
            .into_iter(),
        )
        .into_iter()
        .map(|i| (i.name, i.location, i.declared))
        .collect();
        let row = |name: &str, location: &str, declared| (name.to_string(), location.to_string(), declared);
        assert_eq!(
            got,
            [
                row("declarada", r"D:\A", true),
                row("por icono", r"D:\Mi juego", false),
                row("por desinstalador", r"D:\C", false),
            ]
        );
    }
}
