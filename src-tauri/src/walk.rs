//! Recorrido de carpetas en paralelo.
//!
//! En Windows `read_dir` ya trae tamano y atributos de cada entrada, asi que basta una
//! llamada por carpeta: no hace falta abrir ni consultar los archivos uno a uno.

use std::collections::HashSet;
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

use rayon::prelude::*;

use crate::control::ScanControl;
use crate::paths;
use crate::types::{DetectedGame, ItemKind, Platform};

/// OneDrive y similares: el archivo figura con su tamano pero solo esta en la nube.
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

/// Hasta que profundidad se listan carpetas. Mas abajo se suman pero no se listan.
const MAX_FOLDER_DEPTH: usize = 6;

/// Tope de filas devueltas.
const MAX_ITEMS: usize = 300;

/// Una carpeta se omite si algo que contiene ya explica esta parte de su tamano.
const DOMINATED: f64 = 0.9;

/// Hilos por disco fisico.
const THREADS_PER_DISK: usize = 8;

/// Carpetas y archivos de sistema en la raiz: el usuario no puede borrarlos.
const SKIPPED_AT_ROOT: &[&str] = &[
    "$recycle.bin",
    "system volume information",
    "$winreagent",
    "$windows.~bt",
    "$windows.~ws",
    "recovery",
    "config.msi",
    "windows",
    "perflogs",
    "pagefile.sys",
    "swapfile.sys",
    "hiberfil.sys",
];

pub struct Listing {
    pub dirs: Vec<(String, PathBuf)>,
    /// Archivos con su tamano en disco local.
    pub files: Vec<(String, u64)>,
}

pub fn list(path: &Path) -> Listing {
    let mut out = Listing { dirs: Vec::new(), files: Vec::new() };
    let Ok(entries) = fs::read_dir(path) else { return out };

    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        // Junctions y enlaces no se siguen: evitan ciclos y contar dos veces lo mismo.
        // `is_symlink` no incluye las carpetas de OneDrive, que si hay que recorrer.
        if kind.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_dir() {
            out.dirs.push((name, entry.path()));
        } else if let Ok(meta) = entry.metadata() {
            let cloud_only = meta.file_attributes() & FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS != 0;
            out.files.push((name, if cloud_only { 0 } else { meta.len() }));
        }
    }
    out
}

/// Tamano total de una carpeta. Si la ruta es un junction, mide su destino.
pub fn folder_size(path: &Path, ctl: &ScanControl) -> u64 {
    if !ctl.proceed() {
        return 0;
    }
    let listing = list(path);
    let own: u64 = listing.files.iter().map(|(_, size)| size).sum();
    own + listing.dirs.par_iter().map(|(_, dir)| folder_size(dir, ctl)).sum::<u64>()
}

/// Como [`folder_size`], sin las carpetas de `skipped`, que son claves de [`paths::key`].
pub fn folder_size_except(path: &Path, skipped: &HashSet<String>, ctl: &ScanControl) -> u64 {
    let key = paths::key(&path.to_string_lossy());
    if skipped.contains(&key) || !ctl.proceed() {
        return 0;
    }
    // Comparar rutas cuesta mas que medir: solo se hace donde hay algo que omitir.
    if !skipped.iter().any(|s| paths::is_inside(s, &key)) {
        return folder_size(path, ctl);
    }
    let listing = list(path);
    let own: u64 = listing.files.iter().map(|(_, size)| size).sum();
    own + listing.dirs.par_iter().map(|(_, dir)| folder_size_except(dir, skipped, ctl)).sum::<u64>()
}

pub struct HeavyRoot {
    pub path: String,
    pub physical_disk: Option<u32>,
}

/// Contadores que lee quien muestra el progreso.
#[derive(Default)]
pub struct HeavyProgress {
    pub bytes: AtomicU64,
    pub files: AtomicU64,
    pub current: Mutex<String>,
}

struct Walk<'a> {
    ctl: &'a ScanControl,
    min_bytes: u64,
    games: &'a HashSet<String>,
    progress: &'a HeavyProgress,
    found: Mutex<Vec<DetectedGame>>,
}

#[derive(Default, Clone, Copy)]
struct Totals {
    bytes: u64,
    /// Parte que ya aparece en la biblioteca.
    games: u64,
    /// Lo mas grande que se ha listado por debajo.
    largest: u64,
}

impl Totals {
    fn merge(self, other: Self) -> Self {
        Self {
            bytes: self.bytes + other.bytes,
            games: self.games + other.games,
            largest: self.largest.max(other.largest),
        }
    }
}

impl Walk<'_> {
    fn push(&self, name: &str, path: &Path, bytes: u64, kind: ItemKind) {
        let mut item = DetectedGame::new(name, &path.to_string_lossy(), bytes, Platform::Other);
        item.kind = kind;
        self.found.lock().unwrap().push(item);
    }

    fn dir(&self, path: &Path, name: &str, depth: usize, in_game: bool) -> Totals {
        if !self.ctl.proceed() {
            return Totals::default();
        }
        let is_game = in_game
            || (depth > 0
                && depth <= MAX_FOLDER_DEPTH + 2
                && self.games.contains(&paths::key(&path.to_string_lossy())));

        if depth == 1 || depth == 2 {
            *self.progress.current.lock().unwrap() = paths::clean(&path.to_string_lossy());
        }

        let mut listing = list(path);
        if depth == 0 {
            let skip = |name: &str| SKIPPED_AT_ROOT.contains(&name.to_lowercase().as_str());
            listing.dirs.retain(|(name, _)| !skip(name));
            listing.files.retain(|(name, _)| !skip(name));
        }

        let mut own = Totals::default();
        for (file, size) in &listing.files {
            own.bytes += size;
            if !is_game && *size >= self.min_bytes {
                self.push(file, &path.join(file), *size, ItemKind::File);
                own.largest = own.largest.max(*size);
            }
        }
        self.progress.bytes.fetch_add(own.bytes, Relaxed);
        self.progress.files.fetch_add(listing.files.len() as u64, Relaxed);

        let mut total = listing
            .dirs
            .par_iter()
            .map(|(name, dir)| self.dir(dir, name, depth + 1, is_game))
            .reduce(Totals::default, Totals::merge)
            .merge(own);

        if is_game {
            total.games = total.bytes;
            return total;
        }

        // Fuera los contenedores (`steamapps`, `D:\Juegos`): repiten lo que ya se lista.
        let explained = total.games.max(total.largest) as f64;
        if (1..=MAX_FOLDER_DEPTH).contains(&depth)
            && total.bytes >= self.min_bytes
            && explained < total.bytes as f64 * DOMINATED
        {
            self.push(name, path, total.bytes, ItemKind::Folder);
            total.largest = total.bytes;
        }
        total
    }
}

/// Busca lo que mas ocupa, sea o no un juego. `games` son claves de [`paths::key`].
pub fn heavy_items(
    roots: &[HeavyRoot],
    min_bytes: u64,
    games: &HashSet<String>,
    ctl: &ScanControl,
    progress: &HeavyProgress,
) -> Result<Vec<DetectedGame>, String> {
    let walk = Walk { ctl, min_bytes, games, progress, found: Mutex::new(Vec::new()) };

    // Los discos fisicos van a la vez, cada uno con sus hilos, para que uno mecanico no
    // retrase a los SSD. Dos particiones del mismo disco van una detras de otra.
    let mut disks: Vec<(Option<u32>, Vec<&HeavyRoot>)> = Vec::new();
    for root in roots {
        match disks.iter_mut().find(|(id, _)| id.is_some() && *id == root.physical_disk) {
            Some((_, group)) => group.push(root),
            None => disks.push((root.physical_disk, vec![root])),
        }
    }

    let pools = disks
        .iter()
        .map(|_| rayon::ThreadPoolBuilder::new().num_threads(THREADS_PER_DISK).build())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    std::thread::scope(|scope| {
        for (pool, (_, group)) in pools.iter().zip(&disks) {
            let walk = &walk;
            scope.spawn(move || {
                for root in group {
                    pool.install(|| walk.dir(Path::new(&root.path), "", 0, false));
                }
            });
        }
    });

    if ctl.cancelled() {
        return Ok(Vec::new());
    }
    let mut found = walk.found.into_inner().unwrap();
    found.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then_with(|| a.path.cmp(&b.path)));
    found.truncate(MAX_ITEMS);
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(root: &Path, rel: &str, size: usize) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![0u8; size]).unwrap();
    }

    fn heavy(root: &Path, min: u64, games: &[&str]) -> Vec<(String, ItemKind, u64)> {
        let games = games.iter().map(|g| paths::key(&root.join(g).to_string_lossy())).collect();
        let roots = [HeavyRoot { path: root.to_string_lossy().into(), physical_disk: None }];
        let base = paths::clean(&root.to_string_lossy());
        heavy_items(&roots, min, &games, &ScanControl::default(), &HeavyProgress::default())
            .unwrap()
            .into_iter()
            .map(|i| (i.path[base.len() + 1..].to_string(), i.kind, i.size_bytes))
            .collect()
    }

    #[test]
    fn mide_una_carpeta_sin_los_juegos_que_contiene() {
        let dir = tempfile::tempdir().unwrap();
        file(dir.path(), r"Programas\Editor\a.exe", 10);
        file(dir.path(), r"Programas\Juegos\Doom\d.exe", 500);
        file(dir.path(), r"Programas\Juegos\nota.txt", 3);
        let size = |games: &[&str]| {
            let games = games.iter().map(|g| paths::key(&dir.path().join(g).to_string_lossy())).collect();
            folder_size_except(&dir.path().join("Programas"), &games, &ScanControl::default())
        };
        assert_eq!(size(&[]), 513);
        assert_eq!(size(&[r"Programas\Juegos\Doom", r"Otra\Doom"]), 13);
        assert_eq!(size(&["Programas"]), 0);
    }

    #[test]
    fn suma_todo_el_arbol_y_no_sigue_junctions() {
        let dir = tempfile::tempdir().unwrap();
        file(dir.path(), "a/1.bin", 1000);
        file(dir.path(), "a/b/c/2.bin", 500);
        file(dir.path(), "3.bin", 7);
        let ok = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(dir.path().join("bucle"))
            .arg(dir.path().join("a"))
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "no se pudo crear el junction de prueba");

        let ctl = ScanControl::default();
        assert_eq!(folder_size(dir.path(), &ctl), 1507);
        // Pero si se pide medir el junction en si, mide su destino.
        assert_eq!(folder_size(&dir.path().join("bucle"), &ctl), 1500);
        ctl.cancel();
        assert_eq!(folder_size(dir.path(), &ctl), 0);
        assert_eq!(folder_size(Path::new(r"Z:\no\existe"), &ScanControl::default()), 0);
    }

    #[test]
    fn pesados_lista_lo_concreto_y_no_los_contenedores() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // `fotos` solo contiene `viaje`: se lista la concreta.
        file(root, "fotos/viaje/1.jpg", 600);
        file(root, "fotos/viaje/2.jpg", 600);
        // Un archivo grande explica su carpeta entera.
        file(root, "videos/peli.mkv", 5000);
        // Dos hijos medianos: el padre aporta informacion propia.
        file(root, "docs/x/1", 1100);
        file(root, "docs/y/1", 1100);
        file(root, "pequeno/1", 10);
        file(root, "pagefile.sys", 9000);
        file(root, "Windows/1", 9000);

        assert_eq!(
            heavy(root, 1000, &[]),
            vec![
                (r"videos\peli.mkv".into(), ItemKind::File, 5000),
                (r"docs".into(), ItemKind::Folder, 2200),
                (r"fotos\viaje".into(), ItemKind::Folder, 1200),
                (r"docs\x\1".into(), ItemKind::File, 1100),
                (r"docs\y\1".into(), ItemKind::File, 1100),
            ]
            .into_iter()
            .collect::<Vec<(String, ItemKind, u64)>>()
        );
    }

    #[test]
    fn pesados_no_repite_los_juegos() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        file(root, "Steam/common/Doom/data.pak", 8000);
        file(root, "Steam/common/Doom/mods/extra.pak", 3000);
        file(root, "Steam/cache/1", 100);
        file(root, "copia/data.pak", 2000);
        assert_eq!(
            heavy(root, 1000, &["Steam/common/Doom"]),
            vec![(r"copia\data.pak".to_string(), ItemKind::File, 2000)]
        );
    }
}
