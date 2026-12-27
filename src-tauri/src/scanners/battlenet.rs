use super::{program_data, Ctx};
use crate::paths;
use crate::types::{DetectedGame, Platform};

/// Codigo interno de Battle.net -> nombre comercial.
const NAMES: &[(&str, &str)] = &[
    ("prometheus", "Overwatch 2"),
    ("fenris", "Diablo IV"),
    ("viper", "Call of Duty: Black Ops 4"),
    ("odin", "Call of Duty: Modern Warfare"),
    ("auks", "Call of Duty"),
    ("zeus", "Call of Duty: Black Ops Cold War"),
    ("fore", "Call of Duty: Vanguard"),
    ("spot", "Call of Duty: Modern Warfare III"),
    ("lazarus", "Call of Duty: Modern Warfare 2 Campaign Remastered"),
    ("osi", "Diablo II: Resurrected"),
    ("anbs", "Diablo Immortal"),
    ("diablo3", "Diablo III"),
    ("d3", "Diablo III"),
    ("rtro", "Blizzard Arcade Collection"),
    ("w3", "Warcraft III: Reforged"),
    ("s1", "StarCraft: Remastered"),
    ("s2", "StarCraft II"),
    ("heroes", "Heroes of the Storm"),
    ("hero", "Heroes of the Storm"),
    ("hs_beta", "Hearthstone"),
    ("hs", "Hearthstone"),
    ("wow", "World of Warcraft"),
    ("wow_classic", "World of Warcraft Classic"),
    ("wlby", "Crash Bandicoot 4"),
];

pub fn scan(ctx: &Ctx) -> Result<Vec<DetectedGame>, String> {
    // Es la base que usa el propio agente de Battle.net, con la ruta exacta de cada juego.
    let Ok(db) = std::fs::read(program_data().join(r"Battle.net\Agent\product.db")) else {
        return Ok(Vec::new());
    };

    Ok(installs(&db)
        .into_iter()
        .filter(|(_, path)| ctx.ctl.proceed() && paths::is_dir(path))
        .map(|(uid, path)| {
            let mut game = DetectedGame::new(name_of(&uid, &path), &path, ctx.size(&path), Platform::Battlenet);
            game.app_id = Some(uid);
            game
        })
        .collect())
}

/// Todas las carpetas que Battle.net conoce. `None` si no se pudieron leer: el propio programa
/// figura en su base, asi que vacia significa que no se entendio.
pub fn known_folders() -> Option<Vec<String>> {
    let db = std::fs::read(program_data().join(r"Battle.net\Agent\product.db")).ok()?;
    let found: Vec<String> = installs(&db).into_iter().map(|(_, path)| path).collect();
    (!found.is_empty()).then_some(found)
}

fn name_of(uid: &str, path: &str) -> String {
    let uid = uid.to_lowercase();
    match NAMES.iter().find(|(code, _)| *code == uid) {
        Some((_, name)) => name.to_string(),
        None => path.rsplit('\\').next().unwrap_or(&uid).to_string(),
    }
}

/// `product.db` es protobuf: campo 1 repetido, con uid = 1 y settings (3) -> ruta = 1.
fn installs(db: &[u8]) -> Vec<(String, String)> {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    fields(db)
        .into_iter()
        .filter(|(id, _)| *id == 1)
        .filter_map(|(_, product)| {
            let product = fields(product);
            let get = |fs: &[(u64, &[u8])], id| fs.iter().find(|(i, _)| *i == id).map(|(_, b)| b.to_vec());
            let uid = text(&get(&product, 1)?);
            let settings = get(&product, 3)?;
            let path = paths::clean(&text(&get(&fields(&settings), 1)?));
            let is_client = matches!(uid.as_str(), "agent" | "battle.net" | "bna");
            (!is_client && !path.is_empty()).then_some((uid, path))
        })
        .collect()
}

/// Campos de tipo "bytes" de un mensaje protobuf. Se detiene en cuanto algo no cuadra.
fn fields(mut data: &[u8]) -> Vec<(u64, &[u8])> {
    fn varint(data: &mut &[u8]) -> Option<u64> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = data.split_first()?;
            *data = rest;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }
    fn take<'a>(data: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
        let (head, tail) = data.split_at_checked(len)?;
        *data = tail;
        Some(head)
    }

    let mut out = Vec::new();
    while !data.is_empty() {
        let Some(tag) = varint(&mut data) else { break };
        let ok = match tag & 7 {
            0 => varint(&mut data).is_some(),
            1 => take(&mut data, 8).is_some(),
            5 => take(&mut data, 4).is_some(),
            2 => match varint(&mut data).and_then(|len| take(&mut data, usize::try_from(len).ok()?)) {
                Some(bytes) => {
                    out.push((tag >> 3, bytes));
                    true
                }
                None => false,
            },
            _ => false,
        };
        if !ok {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(id: u8, body: &[u8]) -> Vec<u8> {
        let mut v = vec![id << 3 | 2, body.len() as u8];
        v.extend_from_slice(body);
        v
    }

    fn product(uid: &str, path: &str) -> Vec<u8> {
        let settings = [field(1, path.as_bytes()), field(2, b"us"), vec![0x18, 0x00]].concat();
        field(1, &[field(1, uid.as_bytes()), field(2, b"code"), field(3, &settings)].concat())
    }

    #[test]
    fn lee_rutas_y_omite_el_cliente() {
        let db = [
            product("agent", "C:/ProgramData/Battle.net/Agent"),
            product("battle.net", "C:/Program Files (x86)/Battle.net"),
            product("fenris", "D:/Diablo IV"),
        ]
        .concat();
        assert_eq!(installs(&db), [("fenris".to_string(), r"D:\Diablo IV".to_string())]);
    }

    #[test]
    fn datos_corruptos_no_rompen() {
        let mut db = product("fenris", "D:/Diablo IV");
        db.truncate(db.len() - 5);
        assert!(installs(&db).is_empty());
        assert!(installs(&[0xff; 64]).is_empty());
    }

    #[test]
    fn nombre_desconocido_usa_la_carpeta() {
        assert_eq!(name_of("fenris", r"D:\x"), "Diablo IV");
        assert_eq!(name_of("nuevo", r"D:\Juegos\Algo Nuevo"), "Algo Nuevo");
    }
}
