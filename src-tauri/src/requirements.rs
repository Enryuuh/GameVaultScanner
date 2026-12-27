//! Si un juego necesita SSD, segun los requisitos que publica Steam. Vale tambien para los de
//! otras tiendas cuando el mismo juego se vende alli. Lo que no se sabe se dice: no se supone.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::OnceLock;

use rayon::prelude::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use windows::core::HSTRING;
use windows::Foundation::Uri;
use windows::Web::Http::Filters::{HttpBaseProtocolFilter, HttpCookieUsageBehavior};
use windows::Web::Http::HttpClient;

use crate::paths;
use crate::storage;
use crate::types::{DetectedGame, Need, Platform};

const DAY: u64 = 24 * 60 * 60 * 1000;
/// Los requisitos apenas cambian. Lo desconocido se vuelve a mirar antes.
const KEEP: u64 = 180 * DAY;
const KEEP_UNKNOWN: u64 = 30 * DAY;

/// Steam admite unas 200 consultas cada cinco minutos.
const MAX_PER_RUN: usize = 150;
const THREADS: usize = 4;

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Known {
    need: Need,
    at: u64,
}

pub type Fetch<'a> = dyn Fn(&str) -> Result<String, String> + Sync + 'a;

/// Lo que necesita cada juego, por clave de su ruta, y el fallo que haya cortado la consulta.
/// `file` recuerda lo ya consultado.
pub fn resolve(file: &Path, games: &[&DetectedGame], now: u64, fetch: &Fetch<'_>) -> (HashMap<String, Need>, Option<String>) {
    let mut known: HashMap<String, Known> = storage::read(file).unwrap_or_default();
    let fresh = |k: &Known| now.saturating_sub(k.at) < if k.need == Need::Unknown { KEEP_UNKNOWN } else { KEEP };
    let mut pending: Vec<&DetectedGame> = games.iter().filter(|g| !known.get(&id_of(g)).is_some_and(fresh)).copied().collect();
    pending.sort_by_key(|g| std::cmp::Reverse(g.size_bytes));
    pending.truncate(MAX_PER_RUN);

    let mut error = None;
    if !pending.is_empty() {
        // Al primer fallo se deja: sin red o con Steam saturado, insistir no arregla nada.
        let stop = AtomicBool::new(false);
        let ask = |game: &&DetectedGame| -> Option<Result<(String, Known), String>> {
            if stop.load(Relaxed) {
                return None;
            }
            let answer = need(game, fetch);
            stop.fetch_or(answer.is_err(), Relaxed);
            Some(answer.map(|need| (id_of(game), Known { need, at: now })))
        };
        let answers: Vec<_> = match rayon::ThreadPoolBuilder::new().num_threads(THREADS).build() {
            Ok(pool) => pool.install(|| pending.par_iter().filter_map(ask).collect()),
            Err(e) => vec![Err(e.to_string())],
        };
        for answer in answers {
            match answer {
                Ok((id, need)) => _ = known.insert(id, need),
                Err(e) => error = Some(e),
            }
        }
        if let Err(e) = storage::write(file, &known) {
            error = Some(e.to_string());
        }
    }

    let need = |g: &DetectedGame| known.get(&id_of(g)).map_or(Need::Unknown, |k| k.need);
    (games.iter().map(|g| (paths::key(&g.path), need(g))).collect(), error)
}

fn steam_id(game: &DetectedGame) -> Option<&str> {
    let id = game.app_id.as_deref().filter(|_| game.platform == Platform::Steam)?;
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then_some(id)
}

fn id_of(game: &DetectedGame) -> String {
    steam_id(game).map_or_else(|| format!("nombre:{}", fold(&game.name)), str::to_string)
}

/// «ELDEN RING™» y «Elden Ring» son el mismo.
fn fold(name: &str) -> String {
    name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn need(game: &DetectedGame, fetch: &Fetch<'_>) -> Result<Need, String> {
    let id = match steam_id(game) {
        Some(id) => id.to_string(),
        None => {
            let url = format!("https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US", encode(&game.name));
            match same_game(&json(&fetch(&url)?)?, &game.name) {
                Some(id) => id,
                None => return Ok(Need::Unknown),
            }
        }
    };
    let url = format!("https://store.steampowered.com/api/appdetails?appids={id}&l=english&filters=basic");
    let requirements = &json(&fetch(&url)?)?[&id]["data"]["pc_requirements"];
    let text = |level: &str| requirements[level].as_str().unwrap_or_default().to_string();
    Ok(need_of(&text("minimum"), &text("recommended")))
}

/// Cuando Steam pide esperar responde `null`: eso no es un juego sin requisitos.
fn json(body: &str) -> Result<Value, String> {
    let answer = serde_json::from_str(body).ok().filter(Value::is_object);
    answer.ok_or_else(|| "La tienda de Steam no responde ahora. Prueba dentro de unos minutos.".into())
}

/// Solo con el nombre identico: «Minecraft» no es «Minecraft Dungeons».
fn same_game(search: &Value, name: &str) -> Option<String> {
    let name = fold(name);
    let items = search["items"].as_array()?;
    let found = items.iter().find(|i| i["name"].as_str().is_some_and(|n| !name.is_empty() && fold(n) == name))?;
    Some(found["id"].as_u64()?.to_string())
}

/// Interpreta los requisitos en ingles. Los escribe cada estudio a su manera.
fn need_of(minimum: &str, recommended: &str) -> Need {
    static STORAGE: OnceLock<Regex> = OnceLock::new();
    match (mention(minimum), mention(recommended)) {
        (Some(true), _) => Need::Ssd,
        (Some(false), _) | (None, Some(_)) => Need::Recommended,
        (None, None) => {
            let storage = STORAGE.get_or_init(|| Regex::new(r"(?i)storage|hard dis[ck]|hard drive|hdd|disk space").unwrap());
            if storage.is_match(minimum) || storage.is_match(recommended) { Need::Any } else { Need::Unknown }
        }
    }
}

/// `Some(true)` si exige SSD, `Some(false)` si solo lo aconseja y `None` si no lo nombra.
fn mention(html: &str) -> Option<bool> {
    static PARTS: OnceLock<Regex> = OnceLock::new();
    static SSD: OnceLock<Regex> = OnceLock::new();
    static SOFT: OnceLock<Regex> = OnceLock::new();
    let parts = PARTS.get_or_init(|| Regex::new(r"<[^>]*>|[.;\n]").unwrap());
    let ssd = SSD.get_or_init(|| Regex::new(r"(?i)\bssd\b|solid[ -]state|\bnvme\b").unwrap());
    let soft = SOFT.get_or_init(|| Regex::new(r"(?i)recommend|prefer|optional|suggest|\bhdd\b|hard dis[ck]|hard drive").unwrap());
    let hard = |part: &str| {
        let part = part.to_lowercase();
        part.contains("ssd required") || part.contains("requires ssd") || part.contains("requires an ssd") || part.contains("not supported")
    };
    let mut found = None;
    for part in parts.split(html).filter(|p| ssd.is_match(p) && !p.to_lowercase().contains("not required")) {
        found = Some(found == Some(true) || hard(part) || !soft.is_match(part));
    }
    found
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// Solo la direccion: sin cookies, para que Steam no relacione unas consultas con otras.
pub fn fetch(url: &str) -> Result<String, String> {
    let get = || -> windows::core::Result<String> {
        let filter = HttpBaseProtocolFilter::new()?;
        filter.SetAllowUI(false)?;
        filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
        let client = HttpClient::Create(&filter)?;
        Ok(client.GetStringAsync(&Uri::CreateUri(&HSTRING::from(url))?)?.join()?.to_string_lossy())
    };
    // El detalle de Windows es un codigo que no ayuda: casi siempre es que no hay conexion.
    get().map_err(|_| "No se pudo consultar la tienda de Steam. Comprueba tu conexión a Internet.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn como_lo_escriben_los_estudios() {
        // Copiado de fichas reales.
        let row = |text: &str| format!("<ul><li><strong>Storage:</strong> 70 GB available space<br></li><li><strong>Additional Notes:</strong> {text}</li></ul>");
        for (minimum, recommended, expected) in [
            (row("SSD required. Attention: In this game you will encounter visual effects"), row("SSD required."), Need::Ssd),
            (row("SSD Required"), String::new(), Need::Ssd),
            ("<strong>Storage:</strong> 60 SSD GB available space".into(), String::new(), Need::Ssd),
            (row("SSD (Preferred), HDD (Supported), 720p/30 fps"), row("SSD, 1080p/60 fps"), Need::Recommended),
            (row("SSD Recommended"), row("SSD Required"), Need::Recommended),
            (row(""), row("NVMe SSD"), Need::Recommended),
            (row("SSD required, HDD not supported"), String::new(), Need::Ssd),
            (row("SSD is not required"), String::new(), Need::Any),
            (row("Windows 11 Compatible"), row(""), Need::Any),
            ("<strong>Hard Drive:</strong> 2 GB".into(), String::new(), Need::Any),
            ("<strong>OS:</strong> Windows 10".into(), String::new(), Need::Unknown),
            (String::new(), String::new(), Need::Unknown),
        ] {
            assert_eq!(need_of(&minimum, &recommended), expected, "{minimum}");
        }
    }

    #[test]
    fn consulta_una_vez_y_lo_recuerda() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("requisitos.json");
        let mut steam = DetectedGame::new("Doom", r"D:\s\Doom", 9, Platform::Steam);
        steam.app_id = Some("10".into());
        let xbox = DetectedGame::new("Elden Ring", r"D:\x\Elden", 8, Platform::Xbox);
        let absent = DetectedGame::new("Fortnite & co", r"D:\e\F", 7, Platform::Epic);
        let games = [&steam, &xbox, &absent];
        let asked = Mutex::new(Vec::new());
        let fetch = |url: &str| -> Result<String, String> {
            asked.lock().unwrap().push(url.to_string());
            let game = |id: &str, text: &str| format!(r#"{{"{id}":{{"success":true,"data":{{"pc_requirements":{{"minimum":"Storage: {text}"}}}}}}}}"#);
            Ok(match url {
                u if u.contains("appids=10&") => game("10", "50 GB"),
                u if u.contains("appids=20&") => game("20", "60 GB, SSD required"),
                u if u.contains("Elden%20Ring") => r#"{"items":[{"id":19,"name":"ELDEN RING NIGHTREIGN"},{"id":20,"name":"ELDEN RING™"}]}"#.into(),
                u if u.contains("Fortnite%20%26%20co") => r#"{"items":[]}"#.into(),
                _ => return Err("inesperada".into()),
            })
        };
        let (needs, error) = resolve(&file, &games, 1000, &fetch);
        let of = |needs: &HashMap<String, Need>| games.map(|g| needs[&paths::key(&g.path)]);
        assert_eq!((of(&needs), error), ([Need::Any, Need::Ssd, Need::Unknown], None));
        assert_eq!(asked.lock().unwrap().len(), 4);

        // Recien consultado no vuelve a preguntar. Al mes, solo por lo que no se supo.
        assert_eq!(of(&resolve(&file, &games, 2000, &fetch).0), [Need::Any, Need::Ssd, Need::Unknown]);
        assert_eq!(asked.lock().unwrap().len(), 4);
        resolve(&file, &games, 31 * DAY, &fetch);
        assert_eq!(asked.lock().unwrap().len(), 5);
    }

    #[test]
    fn si_steam_pide_esperar_no_se_da_por_consultado() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("requisitos.json");
        let game = DetectedGame::new("Doom", r"D:\Doom", 9, Platform::Epic);
        let (needs, error) = resolve(&file, &[&game], 1, &|_| Ok("null".into()));
        assert_eq!(needs[&paths::key(&game.path)], Need::Unknown);
        assert!(error.is_some());
        assert_eq!(std::fs::read_to_string(&file).unwrap().trim(), "{}");
    }

    /// Una direccion que no existe, como cuando no hay red.
    #[test]
    fn un_fallo_de_red_se_cuenta() {
        assert!(fetch("https://no-existe.invalid/").unwrap_err().contains("conexión"));
    }

    #[test]
    fn sin_conexion_conserva_lo_que_sabia() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("requisitos.json");
        let game = DetectedGame::new("Doom", r"D:\Doom", 9, Platform::Epic);
        std::fs::write(&file, format!(r#"{{"nombre:doom":{{"need":"ssd","at":{}}}}}"#, 5)).unwrap();
        let offline = |_: &str| -> Result<String, String> { Err("sin red".into()) };
        let (needs, error) = resolve(&file, &[&game], 400 * DAY, &offline);
        assert_eq!((needs[&paths::key(&game.path)], error.as_deref()), (Need::Ssd, Some("sin red")));
    }
}
