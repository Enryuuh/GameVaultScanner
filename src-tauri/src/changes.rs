//! Que ha crecido o menguado entre dos busquedas.

use std::collections::HashMap;
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::paths;
use crate::types::{Change, ChangeKind, Changes, DetectedGame, DriveType, ScanResults};

/// Variaciones menores son partidas, registros y sombreadores.
const MIN_GAME: u64 = 100 << 20;
/// El resto del disco se mueve solo: Windows escribe todo el tiempo.
const MIN_OTHER: u64 = 1 << 30;

/// Cuando se creo una carpeta, en milisegundos. `None` si ya no existe.
pub fn created(path: &str) -> Option<u64> {
    let meta = std::fs::metadata(Path::new(path)).ok()?;
    let time = meta.created().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    Some(time.map_or(0, |d| d.as_millis() as u64))
}

pub fn compare(before: &ScanResults, now: &ScanResults, created: &dyn Fn(&str) -> Option<u64>) -> Changes {
    let old: HashMap<String, &DetectedGame> = before.games.iter().map(|g| (paths::key(&g.path), g)).collect();
    let current: HashMap<String, &DetectedGame> = now.games.iter().map(|g| (paths::key(&g.path), g)).collect();
    let mut all = Vec::new();

    for (key, game) in &current {
        let bytes = game.size_bytes as i64;
        match old.get(key) {
            Some(was) => {
                let delta = bytes - was.size_bytes as i64;
                all.push(change(if delta < 0 { ChangeKind::Shrunk } else { ChangeKind::Grown }, game, delta));
            }
            // Que no saliera antes no basta: pudo estar su tienda apagada.
            None if created(&game.path).is_some_and(|t| t >= before.scanned_at) => {
                all.push(change(ChangeKind::New, game, bytes));
            }
            None => {}
        }
    }
    for (key, game) in &old {
        if !current.contains_key(key) && created(&game.path).is_none() {
            all.push(change(ChangeKind::Removed, game, -(game.size_bytes as i64)));
        }
    }

    let others: Vec<Change> = now
        .disks
        .iter()
        .filter(|d| d.drive_type == DriveType::Fixed)
        .filter_map(|disk| {
            let was = before.disks.iter().find(|d| d.drive == disk.drive)?;
            let in_games: i64 = all.iter().filter(|c| c.drive == disk.drive).map(|c| c.bytes).sum();
            Some(Change {
                kind: ChangeKind::Other,
                name: String::new(),
                path: String::new(),
                drive: disk.drive.clone(),
                platform: None,
                bytes: disk.used_bytes as i64 - was.used_bytes as i64 - in_games,
            })
        })
        .filter(|c| c.bytes.unsigned_abs() >= MIN_OTHER)
        .collect();

    all.retain(|c| c.bytes.unsigned_abs() >= MIN_GAME);
    all.extend(others);
    all.sort_by(|a, b| b.bytes.abs().cmp(&a.bytes.abs()).then_with(|| (&a.name, &a.drive).cmp(&(&b.name, &b.drive))));
    Changes { since: before.scanned_at, until: now.scanned_at, items: all }
}

fn change(kind: ChangeKind, game: &DetectedGame, bytes: i64) -> Change {
    Change {
        kind,
        name: game.name.clone(),
        path: game.path.clone(),
        drive: game.drive.clone(),
        platform: Some(game.platform),
        bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{DiskInfo, Platform, SCAN_RESULTS_VERSION};

    const GB: u64 = 1 << 30;

    fn results(at: u64, games: &[(&str, u64)], used: u64) -> ScanResults {
        let disk = |drive: &str, drive_type| DiskInfo {
            drive: drive.into(),
            label: String::new(),
            total_bytes: 1000 * GB,
            used_bytes: used,
            free_bytes: 0,
            drive_type,
            media: None,
            physical_disk: None,
        };
        ScanResults {
            version: SCAN_RESULTS_VERSION,
            games: games.iter().map(|(n, s)| DetectedGame::new(*n, &format!(r"C:\Juegos\{n}"), *s, Platform::Steam)).collect(),
            heavy_items: Vec::new(),
            heavy_scanned_at: None,
            disks: vec![disk("C:", DriveType::Fixed), disk("G:", DriveType::Virtual)],
            scanned_at: at,
            duration_ms: 0,
            errors: Vec::new(),
        }
    }

    #[test]
    fn distingue_lo_nuevo_de_lo_que_ya_estaba() {
        let before = results(1000, &[("Crece", 10 * GB), ("Mengua", 9 * GB), ("Igual", 5 * GB), ("Quitado", 20 * GB), ("Apagado", GB)], 100 * GB);
        let now = results(9000, &[("Crece", 14 * GB), ("Mengua", 6 * GB), ("Igual", 5 * GB + 5), ("Nuevo", 30 * GB), ("Encendido", 2 * GB)], 125 * GB);
        let created = |path: &str| match path.rsplit('\\').next().unwrap() {
            "Quitado" => None,
            "Nuevo" => Some(5000),
            _ => Some(10),
        };
        let found = compare(&before, &now, &created);
        assert_eq!((found.since, found.until), (1000, 9000));
        let rows: Vec<_> = found.items.iter().map(|c| (c.kind, c.name.as_str(), c.bytes / GB as i64)).collect();
        assert_eq!(rows, [
            (ChangeKind::New, "Nuevo", 30),
            (ChangeKind::Removed, "Quitado", -20),
            // 25 GB mas en el disco, de los que 11 son de juegos.
            (ChangeKind::Other, "", 13),
            (ChangeKind::Grown, "Crece", 4),
            (ChangeKind::Shrunk, "Mengua", -3),
        ]);
    }

    #[test]
    fn sin_cambios_no_hay_nada_que_contar() {
        let same = results(1, &[("Uno", GB)], 50 * GB);
        assert!(compare(&same, &same, &|_| Some(0)).items.is_empty());
    }
}
