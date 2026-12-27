//! Icono de un juego sin portada: el que lleva dentro su `.exe`. Se guarda como `.ico` de una
//! sola imagen, que el navegador ya sabe mostrar.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashSet;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use windows::core::{BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    EnumResourceNamesW, FindResourceW, LoadLibraryExW, LoadResource, LockResource, SizeofResource,
    LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE,
};
use windows::Win32::UI::WindowsAndMessaging::{RT_GROUP_ICON, RT_ICON};

use crate::paths;
use crate::registry::Installed;
use crate::types::{DetectedGame, Platform};

/// Mas pequeno se ve borroso en la lista.
const MIN_SIDE: u32 = 32;

/// Programas que acompanan al juego y no llevan su icono.
const NOT_THE_GAME: &[&str] = &["crash", "unins", "setup", "install", "redist", "helper", "report", "easyanticheat", "service"];

/// Imagen de un `.exe` o `.ico`. Acepta el formato del registro: `"C:\juego.exe",0`.
pub fn extract(source: &str, dir: &Path) -> Option<String> {
    let source = source.trim().trim_start_matches('"');
    let end = [".exe", ".ico", ".dll"].iter().filter_map(|x| source.to_ascii_lowercase().rfind(x)).max()? + 4;
    let file = PathBuf::from(paths::clean(&source[..end]));
    if !file.is_file() {
        return None;
    }
    if file.extension()?.eq_ignore_ascii_case("ico") {
        return Some(file.to_string_lossy().into_owned());
    }

    let mut hasher = DefaultHasher::new();
    paths::key(&file.to_string_lossy()).hash(&mut hasher);
    let out = dir.join(format!("{:016x}.ico", hasher.finish()));
    let modified = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    if modified(&out).is_none_or(|saved| modified(&file).is_some_and(|exe| exe > saved)) {
        let icon = largest(&file)?;
        fs::create_dir_all(dir).ok()?;
        fs::write(&out, icon).ok()?;
    }
    Some(out.to_string_lossy().into_owned())
}

/// Pone icono a los juegos sin imagen: el que declara su instalador o el de su ejecutable.
pub fn fill(games: &mut [DetectedGame], installed: &[Installed], dir: &Path) {
    for game in games.iter_mut().filter(|g| g.cover.is_none() && g.platform != Platform::Steam) {
        let key = paths::key(&game.path);
        game.cover = installed
            .iter()
            .filter(|i| !i.icon.is_empty() && paths::key(&i.location) == key)
            .find_map(|i| extract(&i.icon, dir))
            .or_else(|| executables(Path::new(&game.path)).iter().find_map(|exe| extract(&exe.to_string_lossy(), dir)));
    }
}

/// Los `.exe` de la carpeta que pueden ser el juego, el mas grande primero.
fn executables(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut found: Vec<(u64, PathBuf)> = entries
        .flatten()
        .map(|e| (e.metadata().map_or(0, |m| m.len()), e.path()))
        .filter(|(_, p)| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
        .filter(|(_, p)| {
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            !NOT_THE_GAME.iter().any(|word| name.contains(word))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found.into_iter().map(|(_, p)| p).collect()
}

/// Borra los iconos que ya no usa ningun juego. Solo toca los que crea [`extract`].
pub fn keep_only(games: &[DetectedGame], dir: &Path) {
    let used: HashSet<&str> = games.iter().filter_map(|g| g.cover.as_deref()).collect();
    let Ok(entries) = fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        if path.extension().is_some_and(|e| e == "ico") && !used.contains(&*path.to_string_lossy()) {
            let _ = fs::remove_file(path);
        }
    }
}

/// Se abre como datos: nada del programa se ejecuta.
fn largest(file: &Path) -> Option<Vec<u8>> {
    unsafe extern "system" fn first(module: HMODULE, _: PCWSTR, name: PCWSTR, out: isize) -> BOOL {
        // El primer grupo es el que muestra el Explorador.
        let out = unsafe { &mut *(out as *mut Option<Vec<u8>>) };
        *out = resource(module, name, RT_GROUP_ICON)
            .and_then(|group| single_icon(&group, |id| resource(module, PCWSTR(id as usize as _), RT_ICON)));
        BOOL(0)
    }

    let mut out: Option<Vec<u8>> = None;
    unsafe {
        let flags = LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE;
        let module = LoadLibraryExW(&HSTRING::from(file), None, flags).ok()?;
        let _ = EnumResourceNamesW(Some(module), RT_GROUP_ICON, Some(first), &raw mut out as isize);
        let _ = FreeLibrary(module);
    }
    out
}

fn resource(module: HMODULE, name: PCWSTR, kind: PCWSTR) -> Option<Vec<u8>> {
    unsafe {
        let found = FindResourceW(Some(module), name, kind);
        if found.is_invalid() {
            return None;
        }
        let size = SizeofResource(Some(module), found) as usize;
        let data = LockResource(LoadResource(Some(module), found).ok()?) as *const u8;
        (!data.is_null() && size > 0).then(|| std::slice::from_raw_parts(data, size).to_vec())
    }
}

/// Un `.exe` guarda el indice de tamanos por un lado y cada imagen por otro. Escoge la mayor
/// y arma con ella un archivo `.ico`.
fn single_icon(group: &[u8], image: impl Fn(u16) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    const HEADER: usize = 6;
    const ENTRY: usize = 14;
    let count = u16::from_le_bytes(group.get(4..6)?.try_into().ok()?) as usize;
    // Un lado de 256 se escribe como 0.
    let side = |e: &[u8]| if e[0] == 0 { 256 } else { u32::from(e[0]) };
    let best = group
        .get(HEADER..)?
        .chunks_exact(ENTRY)
        .take(count)
        .filter(|e| side(e) >= MIN_SIDE)
        .max_by_key(|e| (side(e), u16::from_le_bytes([e[6], e[7]])))?;
    let data = image(u16::from_le_bytes([best[12], best[13]]))?;

    let mut ico = vec![0, 0, 1, 0, 1, 0];
    ico.extend_from_slice(&best[..8]);
    ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&data);
    Some(ico)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn se_queda_con_la_imagen_mayor() {
        // Tres tamanos: 16, 256 (escrito como 0) y 48.
        let mut group = vec![0, 0, 1, 0, 3, 0];
        for (side, id) in [(16u8, 1u8), (0, 2), (48, 3)] {
            group.extend([side, side, 0, 0, 1, 0, 32, 0, 9, 9, 9, 9, id, 0]);
        }
        let ico = single_icon(&group, |id| Some(vec![id as u8; 5])).unwrap();
        assert_eq!(&ico[..6], [0, 0, 1, 0, 1, 0]);
        assert_eq!(&ico[14..22], [5, 0, 0, 0, 22, 0, 0, 0]);
        assert_eq!(&ico[22..], [2; 5]);

        // Solo uno diminuto, o un indice cortado: sin icono.
        assert_eq!(single_icon(&group[..20], |_| Some(vec![1])), None);
        assert_eq!(single_icon(&[0, 0, 1], |_| Some(vec![1])), None);
    }

    #[test]
    fn saca_el_icono_de_un_programa_real() {
        let dir = tempfile::tempdir().unwrap();
        let explorer = r#""C:\Windows\explorer.exe",0"#;
        let icon = extract(explorer, dir.path()).unwrap();
        assert!(fs::read(&icon).unwrap().starts_with(&[0, 0, 1, 0, 1, 0]));
        // Un `.ico` ya sirve tal cual, y lo que no existe no da nada.
        assert_eq!(extract(&icon, dir.path()).as_deref(), Some(icon.as_str()));
        assert_eq!(extract(r"C:\no\existe.exe,0", dir.path()), None);
        assert_eq!(extract("", dir.path()), None);

        keep_only(&[], dir.path());
        assert!(!Path::new(&icon).exists());
    }

    #[test]
    fn el_ejecutable_del_juego_va_antes_que_sus_ayudantes() {
        let dir = tempfile::tempdir().unwrap();
        for (name, size) in [("UnityCrashHandler64.exe", 900), ("Juego.exe", 500), ("mini.exe", 5), ("datos.bin", 999)] {
            fs::write(dir.path().join(name), vec![0; size]).unwrap();
        }
        let names: Vec<_> =
            executables(dir.path()).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["Juego.exe", "mini.exe"]);
    }
}
