//! Que hay en «Otros archivos» de un disco: lo que ocupa y no es un juego. Recorre el disco
//! entero, asi que solo se mide cuando alguien lo pide.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use crate::control::ScanControl;
use crate::scanners::home;
use crate::types::{DetectedGame, OtherItem};
use crate::uninstall::RECYCLE_BIN;
use crate::{disks, paths, scan, walk};

const THREADS: usize = 8;

/// Se detalla todo lo que pase de esto, y las primeras filas aunque no lleguen. El resto se
/// suma en una.
const BIG: u64 = 1 << 30;
const MIN_ROWS: usize = 10;

/// Un programa menor va con los demas.
const BIG_PROGRAM: u64 = 3 << 30;

/// Por debajo de esto no merece fila propia.
const MIN_BYTES: u64 = 100 << 20;

/// Lo que en el disco del sistema es Windows, repartido en varias carpetas.
const WINDOWS: &[&str] =
    &["windows", "$winreagent", "$windows.~bt", "$windows.~ws", "$sysreset", "recovery", "perflogs", "config.msi"];

const PROGRAMS: &[&str] = &["program files", "program files (x86)", "programdata"];

const SMALL_PROGRAMS: &str = "Otros programas";
const SMALL_PROGRAMS_NOTE: &str = "Los instalados que ocupan menos de 3 GB cada uno.";

pub fn breakdown(drive: &str, games: &[DetectedGame]) -> Result<Vec<OtherItem>, String> {
    let disk = disks::list().into_iter().find(|d| d.drive == drive).ok_or(format!("El disco {drive} no está disponible"))?;
    let user = home();
    // Estas carpetas mezclan de todo: se detalla lo que tienen dentro.
    let opened: HashSet<String> = [r"..", "", "AppData", r"AppData\Local", r"AppData\Roaming"]
        .iter()
        .map(|rel| if *rel == ".." { user.parent().unwrap_or(&user).to_path_buf() } else { user.join(rel) })
        .map(|p| paths::key(&p.to_string_lossy()))
        .collect();
    let is_system = paths::key(&user.to_string_lossy()).starts_with(&paths::key(drive));

    let pool = rayon::ThreadPoolBuilder::new().num_threads(THREADS).build().map_err(|e| e.to_string())?;
    let root = PathBuf::from(format!("{drive}\\"));
    let found = pool.install(|| measure(&root, &opened, &scan::folders(games), is_system));

    let in_games: u64 = games.iter().filter(|g| g.drive == drive).map(|g| g.size_bytes).sum();
    Ok(summarize(found, disk.used_bytes.saturating_sub(in_games)))
}

/// Cada carpeta con lo que ocupa, sin los juegos que tenga dentro.
fn measure(root: &Path, opened: &HashSet<String>, games: &HashSet<String>, is_system: bool) -> Vec<OtherItem> {
    let ctl = ScanControl::default();
    let mut items = Vec::new();
    let mut folders = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    let mut loose_programs = 0;
    while let Some(dir) = pending.pop() {
        let listing = walk::list(&dir);
        let at_root = dir == root;
        let mut loose = 0;
        for (name, size) in listing.files {
            match name.to_lowercase().as_str() {
                "hiberfil.sys" if at_root => items.push(item("Hibernación", "", size, "Windows guarda aquí la sesión para arrancar más rápido.")),
                "pagefile.sys" | "swapfile.sys" if at_root => items.push(item("Memoria virtual", "", size, "Windows la usa cuando falta memoria RAM.")),
                _ => loose += size,
            }
        }
        items.push(item("Archivos sueltos", &paths::clean(&dir.to_string_lossy()), loose, ""));
        for (name, sub) in listing.dirs {
            if at_root && is_system && PROGRAMS.contains(&name.to_lowercase().as_str()) {
                let programs = walk::list(&sub);
                loose_programs += programs.files.iter().map(|(_, size)| size).sum::<u64>();
                folders.extend(programs.dirs.into_iter().map(|(_, dir)| (dir, true)));
            } else if opened.contains(&paths::key(&sub.to_string_lossy())) {
                pending.push(sub);
            } else {
                folders.push((sub, false));
            }
        }
    }

    items.push(item(SMALL_PROGRAMS, "", loose_programs, SMALL_PROGRAMS_NOTE));

    items.par_extend(folders.into_par_iter().map(|(dir, is_program)| {
        let size = walk::folder_size_except(&dir, games, &ctl);
        let name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let at_root = dir.parent() == Some(root);
        match name.to_lowercase().as_str() {
            "$recycle.bin" if at_root => item("Papelera de reciclaje", RECYCLE_BIN, size, ""),
            "windows.old" if at_root => item("Versión anterior de Windows", "", size, "Puedes quitarla en Configuración, Sistema, Almacenamiento."),
            n if at_root && is_system && WINDOWS.contains(&n) => item("Windows", "", size, "Algo menos en realidad: comparte archivos consigo mismo."),
            _ if is_program && size < BIG_PROGRAM => item(SMALL_PROGRAMS, "", size, SMALL_PROGRAMS_NOTE),
            _ => item(&name, &paths::clean(&dir.to_string_lossy()), size, ""),
        }
    }));
    items
}

fn item(name: &str, path: &str, size_bytes: u64, note: &'static str) -> OtherItem {
    OtherItem { name: name.into(), path: path.into(), size_bytes, note }
}

/// Junta lo que va en varias partes, detalla lo mayor y suma lo demas hasta llegar a `total`.
fn summarize(found: Vec<OtherItem>, total: u64) -> Vec<OtherItem> {
    let mut rows: Vec<OtherItem> = Vec::new();
    for new in found {
        // Sin ruta es una categoria, como Windows, repartida en varias carpetas.
        match rows.iter_mut().find(|r| new.path.is_empty() && r.path.is_empty() && r.name == new.name) {
            Some(row) => row.size_bytes += new.size_bytes,
            None => rows.push(new),
        }
    }
    let measured: u64 = rows.iter().map(|r| r.size_bytes).sum();
    rows.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then_with(|| a.path.cmp(&b.path)));
    let detailed =
        rows.iter().enumerate().take_while(|(i, r)| r.size_bytes >= if *i < MIN_ROWS { MIN_BYTES } else { BIG }).count();
    let rest: u64 = rows.split_off(detailed).iter().map(|r| r.size_bytes).sum();
    if rest >= MIN_BYTES {
        rows.push(item("Todo lo demás", "", rest, "Carpetas y archivos más pequeños."));
    }
    let hidden = total.saturating_sub(measured);
    if hidden >= MIN_BYTES.max(total / 100) {
        rows.push(item("Sin acceso", "", hidden, "Puntos de restauración y otros archivos que solo puede leer Windows."));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(root: &Path, rel: &str, size: usize) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, vec![0u8; size]).unwrap();
    }

    #[test]
    fn detalla_el_perfil_y_descuenta_los_juegos() {
        let tmp = tempfile::tempdir().unwrap();
        let root = PathBuf::from(paths::clean(&tmp.path().to_string_lossy()));
        for (rel, size) in [
            ("hiberfil.sys", 40), ("pagefile.sys", 20), ("swapfile.sys", 2), ("nota.txt", 1),
            (r"Windows\a.dll", 30), (r"Recovery\b", 5), (r"Program Files\Editor\e.exe", 7),
            (r"Program Files\Juegos\Doom\d.exe", 900), (r"$Recycle.Bin\S-1\x", 3),
            (r"Users\ana\Videos\v.mp4", 60), (r"Users\ana\ntuser.dat", 4), (r"Users\Public\p", 6),
            (r"Users\ana\hiberfil.sys", 8),
        ] {
            file(&root, rel, size);
        }
        let key = |rel: &str| paths::key(&root.join(rel).to_string_lossy());
        let opened = HashSet::from([key("Users"), key(r"Users\ana")]);
        let games = HashSet::from([key(r"Program Files\Juegos\Doom")]);
        let rows = |system| {
            let mut rows: Vec<_> = measure(&root, &opened, &games, system).into_iter().filter(|i| i.size_bytes > 0 || i.name == SMALL_PROGRAMS).map(|i| (i.name, i.size_bytes)).collect();
            rows.sort();
            rows
        };
        let expected = |rows: &[(&str, u64)]| rows.iter().map(|(n, s)| (n.to_string(), *s)).collect::<Vec<_>>();
        assert_eq!(rows(true), expected(&[
            ("Archivos sueltos", 1), ("Archivos sueltos", 12), ("Hibernación", 40), ("Memoria virtual", 2), ("Memoria virtual", 20),
            ("Otros programas", 0), ("Otros programas", 0), ("Otros programas", 7), ("Papelera de reciclaje", 3), ("Public", 6), ("Videos", 60), ("Windows", 5), ("Windows", 30),
        ]));
        // En otro disco, una carpeta llamada Windows es una carpeta mas.
        assert!(rows(false).contains(&("Program Files".to_string(), 7)) && rows(false).contains(&("Recovery".to_string(), 5)));
    }

    #[test]
    fn junta_ordena_y_cuadra_con_el_disco() {
        const GB: u64 = 1 << 30;
        let mut found = vec![
            item("Windows", "", 20 * GB, ""), item("Windows", "", 5 * GB, ""),
            item("Archivos sueltos", r"C:\", GB, ""), item("Archivos sueltos", r"C:\Users", 0, ""),
        ];
        let folders = |sizes: &[u64]| -> Vec<OtherItem> {
            sizes.iter().enumerate().map(|(n, size)| item(&format!("c{n}"), &format!(r"C:\c{n}"), *size, "")).collect()
        };
        found.extend(folders(&[[2 * GB; 12].as_slice(), &[GB / 2; 4]].concat()));
        let measured: u64 = found.iter().map(|i| i.size_bytes).sum();
        let rows = summarize(found.clone(), measured + 9 * GB);
        let names: Vec<_> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!((names[0], rows[0].size_bytes), ("Windows", 25 * GB));
        // Windows, las doce de 2 GB, la suelta de 1 GB y las dos sumas.
        assert_eq!(names[13..], ["Archivos sueltos", "Todo lo demás", "Sin acceso"]);
        assert_eq!((rows[14].size_bytes, rows[15].size_bytes), (2 * GB, 9 * GB));
        // Si lo medido ya pasa de lo ocupado, no se inventa nada.
        assert!(summarize(found, GB).iter().all(|r| r.name != "Sin acceso"));
        // En un disco con poca cosa salen tambien las pequenas.
        assert_eq!(summarize(folders(&[GB / 2, GB / 4, 5]), GB).len(), 3);
    }
}
