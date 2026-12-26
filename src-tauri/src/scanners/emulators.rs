use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use super::{env_dir, Ctx};
use crate::paths;
use crate::types::{DetectedGame, DriveType, Platform};

struct Emulator {
    name: &'static str,
    /// Inicio del nombre del ejecutable, en minusculas.
    exe: &'static str,
    /// El nombre puede continuar (`pcsx2-qt.exe`, `PPSSPPWindows64.exe`).
    prefix: bool,
    roms: &'static [&'static str],
}

const EMULATORS: &[Emulator] = &[
    Emulator { name: "RetroArch", exe: "retroarch", prefix: false, roms: &[] },
    Emulator { name: "Dolphin (GameCube/Wii)", exe: "dolphin", prefix: false, roms: &["iso", "gcm", "wbfs", "ciso", "gcz", "rvz"] },
    Emulator { name: "PCSX2 (PS2)", exe: "pcsx2", prefix: true, roms: &["iso", "bin", "chd"] },
    Emulator { name: "RPCS3 (PS3)", exe: "rpcs3", prefix: false, roms: &["iso"] },
    Emulator { name: "PPSSPP (PSP)", exe: "ppssppwindows", prefix: true, roms: &["iso", "cso", "pbp"] },
    Emulator { name: "Cemu (Wii U)", exe: "cemu", prefix: false, roms: &["wud", "wux", "rpx", "wua"] },
    Emulator { name: "Ryujinx (Switch)", exe: "ryujinx", prefix: false, roms: &["nsp", "xci", "nca"] },
    Emulator { name: "DeSmuME (NDS)", exe: "desmume", prefix: true, roms: &["nds", "srl"] },
    Emulator { name: "mGBA (GBA)", exe: "mgba", prefix: true, roms: &["gba", "gbc", "gb"] },
    Emulator { name: "Citra (3DS)", exe: "citra", prefix: true, roms: &["3ds", "cci", "cxi"] },
    Emulator { name: "Xenia (Xbox 360)", exe: "xenia", prefix: true, roms: &["iso", "xex"] },
];

const ROM_DIRS: &[&str] = &["roms", "games", "isos"];

impl Emulator {
    fn matches(&self, file: &str) -> bool {
        let file = file.to_lowercase();
        file.strip_suffix(".exe").is_some_and(|stem| {
            if self.prefix { stem.starts_with(self.exe) } else { stem == self.exe }
        })
    }
}

pub fn scan(ctx: &Ctx) -> Result<Vec<DetectedGame>, String> {
    // Carpetas donde se mira un nivel hacia dentro. La raiz de cada disco cubre los casos
    // tipicos de emulador portable: C:\RetroArch-Win64, D:\PCSX2...
    let local = env_dir("LOCALAPPDATA", "");
    let home = env_dir("USERPROFILE", "");
    let mut bases = vec![
        local.join("Programs"),
        local,
        env_dir("APPDATA", ""),
        env_dir("ProgramFiles", r"C:\Program Files"),
        env_dir("ProgramFiles(x86)", r"C:\Program Files (x86)"),
        home.join("Downloads"),
        home.join("Desktop"),
    ];
    for disk in ctx.disks.iter().filter(|d| matches!(d.drive_type, DriveType::Fixed | DriveType::Removable)) {
        let root = PathBuf::from(format!("{}\\", disk.drive));
        bases.extend([root.join("Emulators"), root.join("Emuladores"), root.join(r"Games\Emulators"), root]);
    }
    Ok(find(ctx, &bases))
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    // `file_type` de un junction no es `is_dir`, asi que los enlaces quedan fuera.
    entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
}

fn find(ctx: &Ctx, bases: &[PathBuf]) -> Vec<DetectedGame> {
    let mut seen = HashSet::new();
    let folders: Vec<PathBuf> = bases
        .iter()
        .filter(|b| b.is_absolute())
        .flat_map(|b| subdirs(b))
        .filter(|p| seen.insert(paths::key(&p.to_string_lossy())))
        .collect();

    folders
        .par_iter()
        .filter(|_| ctx.ctl.proceed())
        .filter_map(|dir| {
            let emulator = fs::read_dir(dir)
                .ok()?
                .flatten()
                .find_map(|e| EMULATORS.iter().find(|emu| emu.matches(&e.file_name().to_string_lossy())))?;
            Some(describe(ctx, emulator, dir))
        })
        .flatten()
        .collect()
}

fn describe(ctx: &Ctx, emulator: &Emulator, dir: &Path) -> Vec<DetectedGame> {
    let mut out = Vec::new();
    for sub in subdirs(dir) {
        let name = sub.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        if !ROM_DIRS.contains(&name.as_str()) {
            continue;
        }
        let (count, bytes) = roms(ctx, &sub, emulator.roms);
        if count > 0 {
            let plural = if count == 1 { "archivo" } else { "archivos" };
            let title = format!("Juegos de {} ({count} {plural})", emulator.name);
            out.push(DetectedGame::new(title, &sub.to_string_lossy(), bytes, Platform::Emulator));
        }
    }

    let path = dir.to_string_lossy();
    // Las ROM tienen fila propia: se descuentan para no contarlas dos veces.
    let listed: u64 = out.iter().map(|g| g.size_bytes).sum();
    let own = ctx.size(&path).saturating_sub(listed);
    out.push(DetectedGame::new(emulator.name, &path, own, Platform::Emulator));
    out
}

fn roms(ctx: &Ctx, dir: &Path, extensions: &[&str]) -> (u64, u64) {
    let Ok(entries) = fs::read_dir(dir) else { return (0, 0) };
    if !ctx.ctl.proceed() {
        return (0, 0);
    }
    let mut total = (0, 0);
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        let path = entry.path();
        let found = if kind.is_dir() {
            roms(ctx, &path, extensions)
        } else if path.extension().is_some_and(|e| extensions.iter().any(|x| e.eq_ignore_ascii_case(x))) {
            (1, entry.metadata().map(|m| m.len()).unwrap_or(0))
        } else {
            continue;
        };
        total = (total.0 + found.0, total.1 + found.1);
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::ScanControl;

    #[test]
    fn reconoce_el_ejecutable_y_no_cualquier_archivo() {
        let by = |name: &str| EMULATORS.iter().find(|e| e.matches(name)).map(|e| e.exe);
        assert_eq!(by("pcsx2-qt.exe"), Some("pcsx2"));
        assert_eq!(by("PPSSPPWindows64.exe"), Some("ppssppwindows"));
        assert_eq!(by("Dolphin.exe"), Some("dolphin"));
        assert_eq!(by("DolphinTool.exe"), None);
        assert_eq!(by("citra-notas.txt"), None);
    }

    #[test]
    fn separa_las_roms_del_emulador() {
        let dir = tempfile::tempdir().unwrap();
        let emu = dir.path().join("PCSX2");
        fs::create_dir_all(emu.join("ROMs/rpg")).unwrap();
        fs::write(emu.join("pcsx2-qt.exe"), [0; 100]).unwrap();
        fs::write(emu.join("ROMs/a.ISO"), [0; 3000]).unwrap();
        fs::write(emu.join("ROMs/rpg/b.chd"), [0; 2000]).unwrap();
        fs::write(emu.join("ROMs/leeme.txt"), [0; 5]).unwrap();

        let ctl = ScanControl::default();
        let mut found = find(&Ctx::new(&ctl, &[]), &[dir.path().to_path_buf()]);
        found.sort_by_key(|g| g.size_bytes);
        let got: Vec<_> = found.iter().map(|g| (g.name.as_str(), g.size_bytes)).collect();
        assert_eq!(got, [("PCSX2 (PS2)", 105), ("Juegos de PCSX2 (PS2) (2 archivos)", 5000)]);
    }
}
