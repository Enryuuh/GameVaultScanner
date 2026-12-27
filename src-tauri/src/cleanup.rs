//! Lo que ocupa espacio sin ser un juego instalado: restos de juegos
//! desinstalados, caches que se rehacen solas y la papelera. Aqui solo se informa: la app nunca borra nada.

use std::collections::HashSet;
use std::path::PathBuf;

use rayon::prelude::*;
use windows::core::HSTRING;
use windows::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};

use crate::control::ScanControl;
use crate::{disks, leftovers, paths};
use crate::scanners::{env_dir, steam, Ctx};
use crate::types::{CleanupItem, CleanupKind, DetectedGame, DriveType, Platform};
use crate::uninstall::RECYCLE_BIN;

/// Por debajo no compensa el rato de mirarlo.
const MIN_BYTES: u64 = 200 << 20;

/// Pocos hilos: se mide mientras la app se usa, y no corre prisa.
const THREADS: usize = 4;

const PACKAGES: &str = "Paquetes ya descargados. Lo instalado no cambia, y se vuelven a bajar si hacen falta.";
const SHADERS: &str = "Se rehace sola. Los juegos pueden tardar más en cargar la primera vez.";

struct Candidate {
    kind: CleanupKind,
    name: String,
    path: String,
    note: &'static str,
    platform: Option<Platform>,
}

/// `games` es lo que la biblioteca ya muestra, y `enabled`, las tiendas encendidas en Ajustes.
pub fn find(enabled: &dyn Fn(Platform) -> bool, games: &[DetectedGame]) -> Result<Vec<CleanupItem>, String> {
    let ctl = ScanControl::default();
    let ctx = Ctx::new(&ctl, &[]);
    let mut candidates = caches();
    let mut leftovers = leftovers::find(&disks::list(), enabled);
    if enabled(Platform::Steam) {
        leftovers.extend(steam::leftovers(&ctx).into_iter().map(|(name, path)| (Platform::Steam, name, path)));
        candidates.extend(steam::shader_caches(&ctx).into_iter().map(|path| Candidate {
            kind: CleanupKind::Cache,
            name: format!("Sombreadores de Steam en {}", paths::drive_of(&path)),
            path,
            note: "Steam los vuelve a descargar cuando hacen falta.",
            platform: None,
        }));
    }
    candidates.extend(leftovers.into_iter().map(|(platform, name, path)| Candidate {
        kind: CleanupKind::Leftover,
        name,
        path,
        note: "",
        platform: Some(platform),
    }));
    let candidates = without_games(candidates, games);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(THREADS).build().map_err(|e| e.to_string())?;
    let mut items = pool.install(|| measure(&ctx, candidates, MIN_BYTES));
    if let Some(bin) = recycle_bin(MIN_BYTES) {
        let at = items.partition_point(|i| i.size_bytes >= bin.size_bytes);
        items.insert(at, bin);
    }
    Ok(items)
}

/// Se le pregunta a Windows: `$Recycle.Bin` guarda tambien la de los demas usuarios.
fn recycle_bin(min_bytes: u64) -> Option<CleanupItem> {
    // Solo discos de verdad: una unidad de red o en la nube puede tardar mucho en responder.
    let fixed = disks::list().into_iter().filter(|d| d.drive_type == DriveType::Fixed);
    let size_bytes: u64 = fixed.map(|d| recycled_bytes(&d.drive)).sum();
    (size_bytes >= min_bytes).then(|| CleanupItem {
        kind: CleanupKind::Trash,
        name: "Papelera de reciclaje".into(),
        path: RECYCLE_BIN.into(),
        drive: String::new(),
        size_bytes,
        note: "Lo que has borrado. Mírala antes: al vaciarla ya no se puede recuperar.",
        platform: None,
    })
}

/// Un disco sin papelera cuenta como vacia.
fn recycled_bytes(drive: &str) -> u64 {
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    match unsafe { SHQueryRecycleBinW(&HSTRING::from(format!("{drive}\\")), &mut info) } {
        Ok(()) => info.i64Size.max(0) as u64,
        Err(_) => 0,
    }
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
            platform: c.platform,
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
    let nvidia = env_dir("ProgramData", r"C:\ProgramData").join("NVIDIA Corporation");
    let known: [(PathBuf, &str, &'static str); 20] = [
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
        (local.join("npm-cache"), "Caché de npm", PACKAGES),
        // Donde la dejaba npm hasta la version 6. Las posteriores ni la usan ni la quitan.
        (roaming.join("npm-cache"), "Caché antigua de npm", PACKAGES),
        (local.join(r"pip\cache"), "Caché de pip (Python)", PACKAGES),
        (
            nvidia.join(r"NVIDIA App\UpdateFramework\ota-artifacts"),
            "Descargas de NVIDIA App",
            "Instaladores de controladores, también de los que ya tienes puestos. Se vuelven a bajar si hacen falta.",
        ),
        (
            nvidia.join("Downloader"),
            "Descargas de GeForce Experience",
            "Instaladores de controladores, también de los que ya tienes puestos. Se vuelven a bajar si hacen falta.",
        ),
        (
            env_dir("SystemDrive", "C:").join(r"\NVIDIA\DisplayDriver"),
            "Instaladores de NVIDIA descomprimidos",
            "Los deja el instalador del controlador. Una vez instalado no hacen falta.",
        ),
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
            platform: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(kind: CleanupKind, path: &str) -> Candidate {
        Candidate { kind, name: path.rsplit('\\').next().unwrap().into(), path: path.into(), note: "", platform: None }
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
        assert!(all.iter().all(|c| !c.note.is_empty() && !c.path.contains(r"\\")), "{keys:?}");
        // Nunca una carpeta general, ni una que la contenga: dentro hay datos del usuario.
        let profile = env_dir("USERPROFILE", "");
        let nvidia = env_dir("ProgramData", "").join("NVIDIA Corporation");
        for general in [profile.join(r"AppData\Local"), profile.join(r"AppData\LocalLow"), profile.join(r"AppData\Roaming"), nvidia] {
            let general = paths::key(&general.to_string_lossy());
            assert!(!keys.iter().any(|k| *k == general || paths::is_inside(&general, k)), "{general}");
        }
        for path in [r"\npm-cache", r"\pip\cache", r"\nvidia app\updateframework\ota-artifacts", r":\nvidia\displaydriver"] {
            assert!(keys.iter().any(|k| k.ends_with(path)), "{path}");
        }
    }

    #[test]
    fn la_papelera_sale_solo_si_ocupa() {
        let bin = recycle_bin(0).unwrap();
        assert_eq!((bin.kind, bin.path.as_str()), (CleanupKind::Trash, RECYCLE_BIN));
        assert_eq!(recycle_bin(u64::MAX), None);
        assert_eq!(recycled_bytes("no es un disco"), 0);
    }
}
