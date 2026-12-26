//! Normalizacion de rutas. Cada launcher las escribe a su manera: con `/`, con barra final,
//! entre comillas o con el prefijo `\\?\`.

use std::path::Path;

/// Ruta lista para mostrar y abrir: separadores `\`, sin comillas ni barra final.
pub fn clean(raw: &str) -> String {
    let s = raw.trim().trim_matches('"').trim().replace('/', "\\");
    let s = match s.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => s.strip_prefix(r"\\?\").unwrap_or(&s).to_string(),
    };

    let mut out = String::with_capacity(s.len());
    for (i, c) in s.chars().enumerate() {
        // Colapsa `\\` salvo al principio, donde marca una ruta de red.
        if c == '\\' && out.ends_with('\\') && i != 1 {
            continue;
        }
        out.push(c);
    }

    let trimmed = out.trim_end_matches('\\');
    if trimmed.len() == 2 && trimmed.ends_with(':') {
        format!("{trimmed}\\")
    } else {
        trimmed.to_string()
    }
}

/// Clave para comparar rutas: Windows no distingue mayusculas.
pub fn key(path: &str) -> String {
    clean(path).trim_end_matches('\\').to_lowercase()
}

/// `child` esta dentro de `parent`. Ambos deben venir de [`key`].
pub fn is_inside(child: &str, parent: &str) -> bool {
    child.len() > parent.len()
        && child.starts_with(parent)
        && child.as_bytes()[parent.len()] == b'\\'
}

pub fn drive_of(path: &str) -> String {
    let b = path.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        path[..2].to_uppercase()
    } else {
        String::new()
    }
}

/// Sigue junctions hasta la carpeta real. Los juegos de Xbox figuran en `C:\Program Files\
/// WindowsApps` aunque esten instalados en otro disco.
pub fn real(path: &Path) -> String {
    match std::fs::canonicalize(path) {
        Ok(p) => clean(&p.to_string_lossy()),
        Err(_) => clean(&path.to_string_lossy()),
    }
}

pub fn is_dir(path: &str) -> bool {
    Path::new(path).is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limpia_los_formatos_de_cada_launcher() {
        assert_eq!(clean("C:/Riot Games/League of Legends"), r"C:\Riot Games\League of Legends");
        assert_eq!(clean("\"F:\\OpenCode\""), r"F:\OpenCode");
        assert_eq!(clean(r"F:\\SteamLibrary\\steamapps\"), r"F:\SteamLibrary\steamapps");
        assert_eq!(clean(r"\\?\D:\XboxGames\Blue Prince\Content"), r"D:\XboxGames\Blue Prince\Content");
        assert_eq!(clean(r"\\nas\juegos\"), r"\\nas\juegos");
        assert_eq!(clean(r"\\?\UNC\nas\juegos"), r"\\nas\juegos");
        assert_eq!(clean("D:\\"), "D:\\");
    }

    #[test]
    fn dentro_exige_separador() {
        assert!(is_inside(&key(r"D:\Games\Doom"), &key(r"d:\games\")));
        assert!(!is_inside(&key(r"D:\Games2"), &key(r"D:\Games")));
        assert!(!is_inside(&key(r"D:\Games"), &key(r"D:\Games")));
        assert!(is_inside(&key(r"D:\Games"), &key(r"D:\")));
    }

    #[test]
    fn letra_de_unidad() {
        assert_eq!(drive_of(r"d:\x"), "D:");
        assert_eq!(drive_of(r"\\nas\x"), "");
        assert_eq!(drive_of("ñandu"), "");
    }
}
