//! Que juegos estarian mejor en otro disco. Dos motivos: el juego pide SSD y esta en un disco
//! duro, o un SSD se queda sin sitio y guarda juegos que no lo necesitan.

use std::collections::HashMap;

use crate::paths;
use crate::types::{DetectedGame, DiskInfo, DriveType, Media, Move, Need, Platform};

/// Un SSD con menos parte libre que esta rinde peor y da problemas al actualizar juegos.
const LOW: f64 = 0.15;
/// Hasta donde se libera.
const GOAL: f64 = 0.25;
/// Lo que siempre debe quedar libre en el disco de destino.
const RESERVE: f64 = 0.10;
/// Por debajo no compensa ni consultarlo.
const MIN_BYTES: u64 = 2 << 30;
/// Para hacer sitio, mover uno menor apenas se nota.
const MIN_LEAVING: u64 = 10 << 30;
const MAX_PER_DISK: usize = 4;
/// Abierto hace menos es un juego en uso: mejor que siga cargando rapido.
const IN_USE: u64 = 30 * 24 * 60 * 60 * 1000;

/// Los de una tienda, que ella misma sabe cambiar de disco o volver a instalar en otro. Una
/// carpeta suelta o los datos de Minecraft dejarian de encontrarse.
pub fn is_movable(game: &DetectedGame) -> bool {
    !matches!(game.platform, Platform::Emulator | Platform::Other) && game.size_bytes >= MIN_BYTES
}

struct Disk {
    drive: String,
    media: Media,
    total: f64,
    free: f64,
}

impl Disk {
    fn is_low(&self) -> bool {
        self.free < self.total * LOW
    }

    fn room(&self) -> f64 {
        self.free - self.total * RESERVE
    }
}

/// `needs` va por clave de ruta. Lo que falta ahi es desconocido y no se mueve.
pub fn suggest(games: &[&DetectedGame], disks: &[DiskInfo], needs: &HashMap<String, Need>, now: u64) -> Vec<Move> {
    let mut disks: Vec<Disk> = disks
        .iter()
        .filter(|d| d.drive_type == DriveType::Fixed)
        .filter_map(|d| {
            Some(Disk { drive: d.drive.clone(), media: d.media?, total: d.total_bytes as f64, free: d.free_bytes as f64 })
        })
        .collect();
    let need = |g: &DetectedGame| needs.get(&paths::key(&g.path)).copied().unwrap_or(Need::Unknown);
    let media = |drive: &str, disks: &[Disk]| disks.iter().find(|d| d.drive == drive).map(|d| d.media);
    let mut moves = Vec::new();

    // Primero se hace sitio en los SSD justos: asi luego caben los que si lo piden.
    for i in 0..disks.len() {
        if disks[i].media != Media::Ssd || !disks[i].is_low() {
            continue;
        }
        let mut leaving: Vec<_> = games
            .iter()
            .filter(|g| g.drive == disks[i].drive && g.size_bytes >= MIN_LEAVING && need(g) == Need::Any)
            .collect();
        let in_use = |g: &DetectedGame| g.last_played.is_some_and(|t| now.saturating_sub(t) < IN_USE);
        leaving.sort_by_key(|g| (in_use(g), std::cmp::Reverse(g.size_bytes)));
        let mut moved = 0;
        for game in leaving {
            if moved == MAX_PER_DISK || disks[i].free >= disks[i].total * GOAL {
                break;
            }
            if let Some(to) = best(&disks, Media::Hdd, game) {
                moves.push(transfer(&mut disks, game, i, to, Need::Any));
                moved += 1;
            }
        }
    }

    let mut wanting: Vec<_> = games
        .iter()
        .filter(|g| media(&g.drive, &disks) == Some(Media::Hdd) && matches!(need(g), Need::Ssd | Need::Recommended))
        .collect();
    wanting.sort_by_key(|g| (need(g) != Need::Ssd, std::cmp::Reverse(g.last_played), std::cmp::Reverse(g.size_bytes)));
    for game in wanting {
        let from = disks.iter().position(|d| d.drive == game.drive).unwrap();
        match best(&disks, Media::Ssd, game) {
            Some(to) => moves.push(transfer(&mut disks, game, from, to, need(game))),
            // Que solo lo recomiende y no quepa no es un problema que contar.
            None if need(game) == Need::Ssd && disks.iter().any(|d| d.media == Media::Ssd) => {
                moves.push(Move { path: game.path.clone(), to: None, need: Need::Ssd });
            }
            None => {}
        }
    }
    moves
}

/// El disco de ese tipo donde mas holgado queda, si cabe.
fn best(disks: &[Disk], media: Media, game: &DetectedGame) -> Option<usize> {
    (0..disks.len())
        .filter(|i| disks[*i].media == media && disks[*i].room() >= game.size_bytes as f64)
        .max_by(|a, b| disks[*a].room().total_cmp(&disks[*b].room()))
}

fn transfer(disks: &mut [Disk], game: &DetectedGame, from: usize, to: usize, need: Need) -> Move {
    disks[from].free += game.size_bytes as f64;
    disks[to].free -= game.size_bytes as f64;
    Move { path: game.path.clone(), to: Some(disks[to].drive.clone()), need }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;
    const DAY: u64 = 24 * 60 * 60 * 1000;
    const NOW: u64 = 1000 * DAY;

    fn disk(drive: &str, media: Option<Media>, total: u64, free: u64) -> DiskInfo {
        DiskInfo {
            drive: drive.into(),
            label: String::new(),
            total_bytes: total * GB,
            used_bytes: (total - free) * GB,
            free_bytes: free * GB,
            drive_type: DriveType::Fixed,
            media,
            physical_disk: None,
        }
    }

    /// Nombre, disco, GB, lo que pide y dias sin abrir.
    fn run(disks: &[DiskInfo], games: &[(&str, &str, u64, Need, u64)]) -> Vec<(String, Option<String>)> {
        let list: Vec<DetectedGame> = games
            .iter()
            .map(|(name, drive, size, _, days)| {
                let mut g = DetectedGame::new(*name, &format!(r"{drive}\{name}"), size * GB, Platform::Steam);
                g.last_played = Some(NOW - days * DAY);
                g
            })
            .collect();
        let needs = list.iter().zip(games).map(|(g, row)| (paths::key(&g.path), row.3)).collect();
        suggest(&list.iter().collect::<Vec<_>>(), disks, &needs, NOW)
            .into_iter()
            .map(|m| (m.path[3..].to_string(), m.to))
            .collect()
    }

    fn to(name: &str, drive: &str) -> (String, Option<String>) {
        (name.into(), Some(drive.into()))
    }

    #[test]
    fn el_que_pide_ssd_sale_del_disco_duro() {
        let disks = [disk("C:", Some(Media::Ssd), 1000, 400), disk("D:", Some(Media::Hdd), 1000, 300)];
        let got = run(&disks, &[
            ("Aconseja", "D:", 50, Need::Recommended, 1),
            ("Exige", "D:", 80, Need::Ssd, 200),
            ("Cualquiera", "D:", 200, Need::Any, 1),
            ("Sin datos", "D:", 90, Need::Unknown, 1),
            // Con sitio de sobra, un juego que no lo pide puede seguir en el SSD.
            ("Comodo", "C:", 90, Need::Any, 500),
        ]);
        assert_eq!(got, [to("Exige", "C:"), to("Aconseja", "C:")]);
    }

    #[test]
    fn un_ssd_justo_suelta_solo_lo_que_no_lo_necesita() {
        let disks = [disk("C:", Some(Media::Ssd), 1000, 100), disk("D:", Some(Media::Hdd), 2000, 900)];
        let got = run(&disks, &[
            ("Exige", "C:", 200, Need::Ssd, 900),
            ("Sin datos", "C:", 200, Need::Unknown, 900),
            ("En uso", "C:", 120, Need::Any, 2),
            ("Grande", "C:", 100, Need::Any, 90),
            ("Mediano", "C:", 60, Need::Any, 90),
            ("Pequeno", "C:", 9, Need::Any, 900),
        ]);
        // Con 260 GB libres ya basta: el que esta en uso se queda.
        assert_eq!(got, [to("Grande", "D:"), to("Mediano", "D:")]);
    }

    #[test]
    fn un_ssd_con_sitio_se_queda_como_esta() {
        let disks = [disk("C:", Some(Media::Ssd), 1000, 190), disk("D:", Some(Media::Hdd), 2000, 900)];
        assert!(run(&disks, &[("Grande", "C:", 100, Need::Any, 900)]).is_empty());
    }

    #[test]
    fn hace_sitio_antes_de_traer_al_que_lo_pide() {
        let disks = [disk("C:", Some(Media::Ssd), 500, 60), disk("D:", Some(Media::Hdd), 1000, 400)];
        let games = [("Viejo", "C:", 90, Need::Any, 400), ("Exige", "D:", 80, Need::Ssd, 1)];
        assert_eq!(run(&disks, &games), [to("Viejo", "D:"), to("Exige", "C:")]);
        // Sin nada que quitar no cabe, y se dice.
        assert_eq!(run(&disks, &games[1..]), [("Exige".to_string(), None)]);
    }

    #[test]
    fn sin_saber_el_tipo_de_disco_no_sugiere() {
        let games = [("Exige", "D:", 80, Need::Ssd, 1), ("Viejo", "C:", 90, Need::Any, 400)];
        assert!(run(&[disk("C:", None, 500, 20), disk("D:", None, 1000, 400)], &games).is_empty());
        // Ni con un solo tipo: no hay donde mejorar.
        assert!(run(&[disk("C:", Some(Media::Hdd), 500, 20), disk("D:", Some(Media::Hdd), 1000, 400)], &games).is_empty());
    }
}
