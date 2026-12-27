use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Downloads};

use super::{env_dir, home, known_folder, subdirs, Ctx};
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

/// RetroArch abre juegos de casi cualquier consola.
const ANY_ROM: &[&str] = &[
    "zip", "7z", "iso", "bin", "img", "chd", "cso", "pbp", "gdi", "cdi", "rvz", "nes", "fds", "sfc", "smc", "n64",
    "z64", "v64", "gb", "gbc", "gba", "nds", "3ds", "md", "smd", "gen", "sms", "gg", "32x", "pce", "ngp", "ngc",
    "ws", "wsc", "a26", "a78", "lnx", "vb",
];

const EMULATORS: &[Emulator] = &[
    Emulator { name: "RetroArch", exe: "retroarch", prefix: false, roms: ANY_ROM },
    Emulator { name: "Dolphin (GameCube/Wii)", exe: "dolphin", prefix: false, roms: &["iso", "gcm", "wbfs", "ciso", "gcz", "rvz"] },
    Emulator { name: "DuckStation (PS1)", exe: "duckstation", prefix: true, roms: &["bin", "img", "iso", "chd", "pbp", "ecm"] },
    Emulator { name: "PCSX2 (PS2)", exe: "pcsx2", prefix: true, roms: &["iso", "bin", "chd", "cso"] },
    Emulator { name: "RPCS3 (PS3)", exe: "rpcs3", prefix: false, roms: &["iso"] },
    Emulator { name: "shadPS4 (PS4)", exe: "shadps4", prefix: true, roms: &["pkg"] },
    Emulator { name: "PPSSPP (PSP)", exe: "ppssppwindows", prefix: true, roms: &["iso", "cso", "pbp", "chd"] },
    Emulator { name: "Vita3K (PS Vita)", exe: "vita3k", prefix: false, roms: &["vpk"] },
    Emulator { name: "Cemu (Wii U)", exe: "cemu", prefix: false, roms: &["wud", "wux", "rpx", "wua"] },
    Emulator { name: "Ryujinx (Switch)", exe: "ryujinx", prefix: false, roms: &["nsp", "xci", "nca"] },
    Emulator { name: "Eden (Switch)", exe: "eden", prefix: false, roms: &["nsp", "xci", "nca"] },
    Emulator { name: "Citron (Switch)", exe: "citron", prefix: false, roms: &["nsp", "xci", "nca"] },
    Emulator { name: "yuzu (Switch)", exe: "yuzu", prefix: false, roms: &["nsp", "xci", "nca"] },
    Emulator { name: "Suyu (Switch)", exe: "suyu", prefix: false, roms: &["nsp", "xci", "nca"] },
    Emulator { name: "Sudachi (Switch)", exe: "sudachi", prefix: false, roms: &["nsp", "xci", "nca"] },
    Emulator { name: "melonDS (NDS)", exe: "melonds", prefix: false, roms: &["nds", "srl"] },
    Emulator { name: "DeSmuME (NDS)", exe: "desmume", prefix: true, roms: &["nds", "srl"] },
    Emulator { name: "mGBA (GBA)", exe: "mgba", prefix: true, roms: &["gba", "gbc", "gb"] },
    Emulator { name: "Azahar (3DS)", exe: "azahar", prefix: true, roms: &["3ds", "cci", "cxi", "cia"] },
    Emulator { name: "Lime3DS (3DS)", exe: "lime3ds", prefix: true, roms: &["3ds", "cci", "cxi", "cia"] },
    Emulator { name: "Citra (3DS)", exe: "citra", prefix: true, roms: &["3ds", "cci", "cxi", "cia"] },
    Emulator { name: "xemu (Xbox)", exe: "xemu", prefix: false, roms: &["iso", "xiso"] },
    Emulator { name: "Xenia (Xbox 360)", exe: "xenia", prefix: true, roms: &["iso", "xex", "zar"] },
    Emulator { name: "Flycast (Dreamcast)", exe: "flycast", prefix: false, roms: &["gdi", "cdi", "chd"] },
    Emulator { name: "Project64 (N64)", exe: "project64", prefix: false, roms: &["n64", "z64", "v64"] },
    Emulator { name: "Snes9x (SNES)", exe: "snes9x", prefix: true, roms: &["sfc", "smc"] },
    Emulator { name: "MAME (recreativas)", exe: "mame", prefix: false, roms: &["zip", "7z", "chd"] },
    Emulator { name: "ScummVM (aventuras)", exe: "scummvm", prefix: false, roms: &[] },
];

const ROM_DIRS: &[&str] = &["roms", "rom", "games", "juegos", "isos"];

/// Si el nombre de un ejecutable es el de un emulador conocido.
pub fn is_emulator(file: &str) -> bool {
    EMULATORS.iter().any(|e| e.matches(file))
}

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
    let home = home();
    let mut bases = vec![
        local.join("Programs"),
        local,
        env_dir("APPDATA", ""),
        env_dir("ProgramFiles", r"C:\Program Files"),
        env_dir("ProgramFiles(x86)", r"C:\Program Files (x86)"),
        known_folder(&FOLDERID_Downloads).unwrap_or_else(|| home.join("Downloads")),
        known_folder(&FOLDERID_Desktop).unwrap_or_else(|| home.join("Desktop")),
    ];
    for disk in ctx.disks.iter().filter(|d| matches!(d.drive_type, DriveType::Fixed | DriveType::Removable)) {
        let root = PathBuf::from(format!("{}\\", disk.drive));
        bases.extend([root.join("Emulators"), root.join("Emuladores"), root.join(r"Games\Emulators"), root]);
    }
    let mut folders: Vec<PathBuf> = bases.iter().filter(|b| b.is_absolute()).flat_map(|b| subdirs(b)).collect();
    // Y los que se hayan abierto alguna vez, esten donde esten.
    folders.extend(ctx.played().iter().map(Path::new).filter_map(|exe| {
        is_emulator(&exe.file_name()?.to_string_lossy()).then(|| exe.parent().map(Path::to_path_buf))?
    }));
    Ok(find(ctx, folders))
}

fn find(ctx: &Ctx, mut folders: Vec<PathBuf>) -> Vec<DetectedGame> {
    let mut seen = HashSet::new();
    folders.retain(|p| seen.insert(paths::key(&p.to_string_lossy())));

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
        assert_eq!(by("duckstation-qt-x64-ReleaseLTCG.exe"), Some("duckstation"));
        assert_eq!(by("azahar.exe"), Some("azahar"));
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
        let mut found = find(&Ctx::new(&ctl, &[]), subdirs(dir.path()));
        found.sort_by_key(|g| g.size_bytes);
        let got: Vec<_> = found.iter().map(|g| (g.name.as_str(), g.size_bytes)).collect();
        assert_eq!(got, [("PCSX2 (PS2)", 105), ("Juegos de PCSX2 (PS2) (2 archivos)", 5000)]);
    }

    #[test]
    fn retroarch_cuenta_juegos_de_cualquier_consola() {
        let dir = tempfile::tempdir().unwrap();
        let emu = dir.path().join("RetroArch-Win64");
        fs::create_dir_all(emu.join("roms/snes")).unwrap();
        fs::write(emu.join("retroarch.exe"), [0; 100]).unwrap();
        fs::write(emu.join("roms/snes/a.sfc"), [0; 300]).unwrap();
        fs::write(emu.join("roms/b.zip"), [0; 200]).unwrap();
        fs::write(emu.join("roms/partida.srm"), [0; 7]).unwrap();

        let ctl = ScanControl::default();
        let found = find(&Ctx::new(&ctl, &[]), subdirs(dir.path()));
        assert!(found.iter().any(|g| g.name == "Juegos de RetroArch (2 archivos)" && g.size_bytes == 500));
    }
}
