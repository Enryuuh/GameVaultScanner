use std::fs;
use std::io::ErrorKind;

use super::Ctx;
use crate::types::{DetectedGame, Platform};

/// Carpetas anadidas en Ajustes: cada subcarpeta inmediata cuenta como un juego.
pub fn scan(ctx: &Ctx, roots: &[String]) -> Vec<DetectedGame> {
    let mut games = Vec::new();
    for root in roots {
        let entries = match fs::read_dir(root) {
            Ok(entries) => entries,
            Err(e) => {
                ctx.warn(match e.kind() {
                    ErrorKind::NotFound => format!("No existe la carpeta {root}. Puedes quitarla en Ajustes."),
                    ErrorKind::PermissionDenied => format!("Windows no deja leer {root}."),
                    _ => format!("No se pudo leer {root}: {e}"),
                });
                continue;
            }
        };
        for entry in entries.flatten() {
            if !ctx.ctl.proceed() {
                return games;
            }
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let path = entry.path().to_string_lossy().into_owned();
            let size = ctx.size(&path);
            if size > 0 {
                games.push(DetectedGame::new(entry.file_name().to_string_lossy(), &path, size, Platform::Other));
            }
        }
    }
    games
}
