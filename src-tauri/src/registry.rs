//! Lectura del registro de Windows, incluida la lista de "Aplicaciones instaladas".

use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL_32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

#[derive(Debug, Clone, Default)]
pub struct Installed {
    pub key: String,
    pub name: String,
    pub publisher: String,
    /// Ya normalizada con [`crate::paths::clean`].
    pub location: String,
    pub uninstall: String,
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

/// Programas con carpeta de instalacion declarada.
pub fn installed() -> Vec<Installed> {
    [machine(UNINSTALL), machine(UNINSTALL_32), user(UNINSTALL)]
        .into_iter()
        .flat_map(children)
        .filter_map(|(key, k)| {
            Some(Installed {
                key,
                name: text(&k, "DisplayName")?,
                publisher: text(&k, "Publisher").unwrap_or_default(),
                location: text(&k, "InstallLocation").map(|l| crate::paths::clean(&l))?,
                uninstall: text(&k, "UninstallString").unwrap_or_default(),
            })
        })
        .filter(|i| !i.location.is_empty())
        .collect()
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
}
