//! Lo que ocupa espacio sin ser un juego instalado: restos en las bibliotecas de Steam y
//! caches que se rehacen solas. Aqui solo se informa: la app nunca borra carpetas.

use std::collections::HashSet;
use std::path::PathBuf;

use rayon::prelude::*;

use crate::control::ScanControl;
use crate::paths;
use crate::scanners::{env_dir, steam, Ctx};
use crate::types::{CleanupItem, CleanupKind, DetectedGame};

/// Por debajo no compensa el rato de mirarlo.
const MIN_BYTES: u64 = 200 << 20;

/// Pocos hilos: se mide mientras la app se usa, y no corre prisa.
const THREADS: usize = 4;

const SHADERS: &str = "Se rehace sola. Los juegos pueden tardar más en cargar la primera vez.";

struct Candidate {
    kind: CleanupKind,
    name: String,
    path: String,
    note: &'static str,
}

/// `games` es lo que la biblioteca ya muestra.
pub fn find(with_steam: bool, games: &[DetectedGame]) -> Result<Vec<CleanupItem>, String> {
    let ctl = ScanControl::default();
    let ctx = Ctx::new(&ctl, &[]);
    let mut candidates = caches();
    if with_steam {
        candidates.extend(steam::leftovers(&ctx).into_iter().map(|(name, path)| Candidate {
            kind: CleanupKind::Leftover,
            name,
            path,
            note: "",
        }));
        candidates.extend(steam::shader_caches(&ctx).into_iter().map(|path| Candidate {
            kind: CleanupKind::Cache,
            name: format!("Sombreadores de Steam en {}", paths::drive_of(&path)),
            path,
            note: "Steam los vuelve a descargar cuando hacen falta.",
        }));
    }
    let candidates = without_games(candidates, games);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(THREADS).build().map_err(|e| e.to_string())?;
    Ok(pool.install(|| measure(&ctx, candidates, MIN_BYTES)))
}

fn measure(ctx: &Ctx, candidates: Vec<Candidate>, min_bytes: u64) -> Vec<CleanupItem> {
    let mut items: Vec<CleanupItem> = candidates
        .into_par_iter()
        .filter(|c| ctx.ctl.proceed() && paths::is_dir(&c.path))
        .map(|c| CleanupItem {
            kind: c.kind,
            size_bytes: ctx.size(&c.path),
            drive: paths::drive_of(&c.path),
            name: c.name,
            path: c.path,
            note: c.note,
        })
        .filter(|item| item.size_bytes >= min_bytes)
        .collect();
    items.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then_with(|| a.path.cmp(&b.path)));
    items
}

/// Un resto no puede ser algo que la biblioteca muestra como juego: quien lo tenga en
/// "Carpetas propias" lo esta usando.
fn without_games(items: Vec<Candidate>, games: &[DetectedGame]) -> Vec<Candidate> {
    let games: HashSet<String> = games.iter().map(|g| paths::key(&g.path)).collect();
    items
        .into_iter()
        .filter(|item| {
            let key = paths::key(&item.path);
            item.kind != CleanupKind::Leftover
                || !games.iter().any(|g| *g == key || paths::is_inside(g, &key) || paths::is_inside(&key, g))
        })
        .collect()
}

/// Caches conocidas. Cada una es una carpeta que su programa vuelve a crear.
fn caches() -> Vec<Candidate> {
    let local = env_dir("LOCALAPPDATA", "");
    let roaming = env_dir("APPDATA", "");
    let low = env_dir("USERPROFILE", "").join(r"AppData\LocalLow");
    let known: [(PathBuf, &str, &'static str); 14] = [
        (local.join(r"NVIDIA\DXCache"), "Sombreadores de NVIDIA (DirectX)", SHADERS),
        (low.join(r"NVIDIA\PerDriverVersion\DXCache"), "Sombreadores de NVIDIA (por controlador)", SHADERS),
        (local.join(r"NVIDIA\GLCache"), "Sombreadores de NVIDIA (OpenGL)", SHADERS),
        (roaming.join(r"NVIDIA\ComputeCache"), "Caché de cálculo de NVIDIA", "Se rehace sola cuando un programa la necesita."),
        (local.join(r"AMD\DxCache"), "Sombreadores de AMD (DirectX)", SHADERS),
        (local.join(r"AMD\DxcCache"), "Sombreadores de AMD (DirectX 12)", SHADERS),
        (local.join(r"AMD\VkCache"), "Sombreadores de AMD (Vulkan)", SHADERS),
        (local.join(r"AMD\GLCache"), "Sombreadores de AMD (OpenGL)", SHADERS),
        (low.join(r"Intel\ShaderCache"), "Sombreadores de Intel", SHADERS),
        (local.join("D3DSCache"), "Sombreadores de Windows", SHADERS),
        (local.join("CrashDumps"), "Informes de fallos", "Los guarda Windows cuando un programa se cierra por un error."),
        (local.join(r"EpicGamesLauncher\Saved\webcache_4430"), "Caché de Epic Games Launcher", "Se rehace sola al abrirlo."),
        (local.join(r"Battle.net\Cache"), "Caché de Battle.net", "Se rehace sola al abrirlo."),
        (
            local.join("Temp"),
            "Archivos temporales",
            "Los dejan otros programas. Cierra los que tengas abiertos antes de borrar, por si aún los usan.",
        ),
    ];
    known
        .into_iter()
        .filter(|(path, ..)| path.is_absolute())
        .map(|(path, name, note)| Candidate {
            kind: CleanupKind::Cache,
            name: name.into(),
            path: paths::clean(&path.to_string_lossy()),
            note,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Platform;

    fn candidate(kind: CleanupKind, path: &str) -> Candidate {
        Candidate { kind, name: path.rsplit('\\').next().unwrap().into(), path: path.into(), note: "" }
    }

    #[test]
    fn mide_ordena_y_omite_lo_pequeno_y_lo_que_no_existe() {
        let dir = tempfile::tempdir().unwrap();
        let folder = |name: &str, bytes: Option<usize>| {
            let path = dir.path().join(name);
            if let Some(bytes) = bytes {
                std::fs::create_dir_all(path.join("sub")).unwrap();
                std::fs::write(path.join(r"sub\datos"), vec![0; bytes]).unwrap();
            }
            candidate(CleanupKind::Cache, &path.to_string_lossy())
        };
        let ctl = ScanControl::default();
        let found = |min| {
            let all = vec![folder("mediana", Some(500)), folder("minima", Some(10)), folder("grande", Some(900)), folder("no", None)];
            let items = measure(&Ctx::new(&ctl, &[]), all, min);
            items.into_iter().map(|i| (i.name, i.size_bytes)).collect::<Vec<_>>()
        };
        assert_eq!(found(100), [("grande".to_string(), 900), ("mediana".to_string(), 500)]);
        ctl.cancel();
        assert!(found(0).is_empty());
    }

    #[test]
    fn lo_que_sale_como_juego_no_es_un_resto() {
        let games = [
            DetectedGame::new("Propio", r"D:\Steam\common\Propio", 1, Platform::Other),
            DetectedGame::new("Dentro", r"D:\Steam\common\Pack\Dentro", 1, Platform::Other),
        ];
        let left = without_games(
            vec![
                candidate(CleanupKind::Leftover, r"d:\steam\common\propio"),
                candidate(CleanupKind::Leftover, r"D:\Steam\common\Pack"),
                candidate(CleanupKind::Leftover, r"D:\Steam\common\Propio 2"),
                candidate(CleanupKind::Cache, r"D:\Steam\common\Propio\cache"),
            ],
            &games,
        );
        let paths: Vec<_> = left.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(paths, [r"D:\Steam\common\Propio 2", r"D:\Steam\common\Propio\cache"]);
    }

    #[test]
    fn las_caches_conocidas_son_rutas_completas_y_distintas() {
        let all = caches();
        let keys: HashSet<_> = all.iter().map(|c| paths::key(&c.path)).collect();
        assert_eq!(keys.len(), all.len());
        // Nunca una carpeta general, como `AppData\Local`: dentro hay datos del usuario.
        assert!(all.iter().all(|c| !c.note.is_empty() && c.path.matches('\\').count() >= 5), "{keys:?}");
    }
}
