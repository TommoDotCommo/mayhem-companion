//! A page for streamers: OBS shows it over the game (Sources, Browser), because the overlay itself
//! is hidden from screen capture. Off unless turned on in Settings. It's served to this PC only,
//! can't change anything, and has no player names.
use crate::art::{lap, Ranks};
use crate::data::Data;
use crate::draft;
use crate::face::{glow, reacts, Face, FONT, SEMI};
use crate::model::Tier;
use crate::overlay;
use crate::state::SharedRef;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const PAGE: &str = include_str!("../assets/stream.html");
/// Goes after a picture's address: the page keeps pictures, but not those of another version.
const EDITION: &str = concat!("?v=", env!("CARGO_PKG_VERSION"));

pub struct Server {
    pub port: u16,
    /// Whether the creature is on the cards.
    pub faces: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl Server {
    pub fn start(port: u16, shared: SharedRef, data: Arc<Data>) -> Result<Server, String> {
        let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| {
            log::warn!("stream page: port {port}: {e}");
            format!("Port {port} is in use by another program. Choose a different one.")
        })?;
        let port = listener.local_addr().map_or(port, |a| a.port());
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let faces = Arc::new(AtomicBool::new(true));
        let shown = faces.clone();
        let run = move || {
            for stream in listener.incoming().flatten() {
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                serve(stream, port, &|| state(&shared, &data, shown.load(Ordering::Relaxed)));
            }
        };
        std::thread::Builder::new().name("stream".into()).spawn(run).map_err(|e| e.to_string())?;
        log::info!("stream page on port {port}");
        Ok(Server { port, faces, stop })
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect_timeout(&([127, 0, 0, 1], self.port).into(), Duration::from_millis(300)); // wakes it up
    }
}

fn serve(mut stream: TcpStream, port: u16, state: &dyn Fn() -> Value) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1000)));
    let mut head = vec![];
    let mut buf = [0u8; 2048];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buf) {
            Ok(n) if n > 0 && head.len() < 16_384 => head.extend_from_slice(&buf[..n]),
            _ => return,
        }
    }
    let (status, kind, body) = answer(&String::from_utf8_lossy(&head), port, state);
    let keep = if kind == "image/png" { "max-age=86400" } else { "no-store" };
    let headers = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: {keep}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(headers.as_bytes()).and_then(|_| stream.write_all(&body));
}

/// Only plain requests addressed to this PC: a website can't read it through a name of its own.
fn answer(head: &str, port: u16, state: &dyn Fn() -> Value) -> (&'static str, &'static str, Vec<u8>) {
    let mut lines = head.lines();
    let mut request = lines.next().unwrap_or_default().split(' ');
    let host = lines.find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("host"))).map(|h| h.1.trim());
    let ours = host.is_some_and(|h| h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}"));
    let text = "text/plain; charset=utf-8";
    if request.next() != Some("GET") || !ours {
        return ("403 Forbidden", text, b"Not available".to_vec());
    }
    let path = request.next().unwrap_or_default().split('?').next().unwrap_or_default();
    match path {
        "/" => ("200 OK", "text/html; charset=utf-8", PAGE.into()),
        "/state.json" => ("200 OK", "application/json", state().to_string().into_bytes()),
        "/font.ttf" => ("200 OK", "font/ttf", FONT.into()),
        "/semi.ttf" => ("200 OK", "font/ttf", SEMI.into()),
        _ => match picture(path) {
            Some(png) => ("200 OK", "image/png", png),
            None => ("404 Not Found", text, b"Not found".to_vec()),
        },
    }
}

/// The creature at `/face/75/-1.png`: its mood in percent, and whether it looks left, at you or right. A tier's
/// letter at `/rank/0.png`, from S+ down. What doesn't keep still has all its pictures side by side.
fn picture(path: &str) -> Option<Vec<u8>> {
    let path = path.strip_suffix(".png")?;
    if let Some(tier) = path.strip_prefix("/rank/") {
        let tier = *Tier::ALL.get(tier.parse::<usize>().ok()?)?;
        let ranks = Ranks::open();
        return Some(crate::art::png(&(0..lap(tier).0).map(|i| ranks.at(tier, i, 120.)).collect::<Vec<_>>()));
    }
    let (mood, way) = path.strip_prefix("/face/")?.split_once('/')?;
    let mood = mood.parse::<u8>().ok().filter(|m| *m <= 100)?;
    let way = way.parse::<i8>().ok().filter(|w| (-1..=1).contains(w))?;
    let face = Face { mood: mood as f64 / 100., gaze: [way as f64, 0.1], asleep: false };
    let png = face.png(192);
    crate::face::let_go();
    Some(png)
}

/// Such a picture, how many are in it, how many seconds they take, and for the creature how much more room than
/// an ordinary one it needs, how bright the light behind it is and how high it jumps, see `reacts`.
fn face(f: Face) -> Value {
    // the picture goes by the percentage, so all of this does
    let f = Face { mood: (f.mood * 100.).round() / 100., ..f };
    let (all, rate) = f.loops();
    json!({
        "src": format!("face/{:.0}/{:.0}.png{EDITION}", f.mood * 100., f.gaze[0]),
        "count": all.len(),
        "lap": all.len() as f64 / rate.max(1.),
        "room": f.room(),
        "light": glow(f.mood),
        "up": reacts(f.mood, 0.4).1,
    })
}

fn rank(tier: Tier) -> Value {
    let (count, rate) = lap(tier);
    json!({ "src": format!("rank/{}.png{EDITION}", tier as usize), "count": count, "lap": count as f64 / rate })
}

/// What viewers see: your champion, picks and the offer on screen.
fn state(shared: &SharedRef, data: &Data, faces: bool) -> Value {
    let s = shared.read().unwrap();
    let Some((g, meta)) = s.game.as_ref().zip(data.meta_cached()) else { return json!({ "on": false }) };
    let champion = g.champ.and_then(|id| meta.champs.get(&id.to_string()));
    let card = |id: u32| {
        let a = meta.augs.get(&id.to_string());
        json!({ "name": a.map_or("", |a| a.name_en.as_str()), "rarity": a.map_or("", |a| a.rarity.trim_start_matches('k')), "icon": meta.aug_icon(id) })
    };
    let offers = &s.scan_health.offers;
    let scores: Vec<f64> = offers.iter().filter_map(draft::score).map(|o| o.score).collect();
    let cards: Vec<Value> = s
        .cards
        .iter()
        .zip(overlay::faces(&s.cards))
        .map(|(b, looks)| {
            let mut v = card(b.aug_id);
            v["name"] = json!(b.name);
            v["tier"] = json!(b.tier.label());
            v["letter"] = rank(b.tier);
            v["wr"] = json!(b.wr.is_finite().then(|| (b.wr * 1000.).round() / 10.));
            v["call"] = json!(b.verdict.as_ref().map(|v| v.call.label()));
            v["best"] = json!(b.verdict.as_ref().is_some_and(|v| v.call.best()));
            v["face"] = json!(looks.filter(|_| faces).map(face));
            v
        })
        .collect();
    json!({
        "on": true,
        "champion": champion.map(|c| json!({ "name": c.name_en, "icon": c.image })),
        "level": g.level,
        "round": g.round,
        "picks": offers.iter().filter(|o| o.round > 0).map(|o| o.recorded.or(o.picked).map(card)).collect::<Vec<_>>(),
        "score": (!scores.is_empty()).then(|| (scores.iter().sum::<f64>() / scores.len() as f64).round()),
        "chance": s.matchup.as_ref().and_then(|m| m.chance).map(|c| (c * 100.).round()),
        "cards": cards,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_pc_can_read_it() {
        let ask = |head: &str| answer(head, 4717, &|| json!({ "on": true }));
        assert_eq!(ask("GET /state.json?x=1 HTTP/1.1\r\nHost: 127.0.0.1:4717\r\n\r\n").2, br#"{"on":true}"#);
        assert!(ask("GET / HTTP/1.1\r\nhost: localhost:4717\r\n\r\n").0.starts_with("200"));
        for bad in [
            "GET /state.json HTTP/1.1\r\nHost: evil.example:4717\r\n\r\n",
            "GET /state.json HTTP/1.1\r\n\r\n",
            "POST /state.json HTTP/1.1\r\nHost: 127.0.0.1:4717\r\n\r\n",
        ] {
            assert!(ask(bad).0.starts_with("403"), "{bad}");
        }
        let paths = [("config.json", false), ("face/75/-1.png", true), ("face/101/0.png", false), ("face/50/2.png", false), ("face/../0.png", false), ("rank/6.png", true), ("rank/7.png", false)];
        for (path, there) in paths {
            let status = ask(&format!("GET /{path} HTTP/1.1\r\nHost: 127.0.0.1:4717\r\n\r\n")).0;
            assert_eq!(status.starts_with("200"), there, "{path}: {status}");
        }
    }

    #[test]
    fn everything_the_page_asks_for_is_there() {
        for file in ["font.ttf", "semi.ttf", "state.json"] {
            assert!(PAGE.contains(file), "{file}");
            assert!(answer(&format!("GET /{file} HTTP/1.1\r\nHost: 127.0.0.1:1\r\n\r\n"), 1, &|| json!({})).0.starts_with("200"), "{file}");
        }
    }

    #[test]
    fn pictures_are_as_long_as_the_page_is_told() {
        let sleepy = Face { mood: 0.1, ..Default::default() };
        let all = [face(sleepy), face(Face { mood: 0.9, ..sleepy }), face(Face { mood: 1., ..sleepy }), rank(Tier::B), rank(Tier::A), rank(Tier::SPlus)];
        assert_eq!(all.each_ref().map(|p| p["count"].as_u64().unwrap()), [1, 4, 10, 1, 40, 10]);
        for p in all {
            let head = format!("GET /{} HTTP/1.1\r\nHost: 127.0.0.1:1\r\n\r\n", p["src"].as_str().unwrap());
            let (_, kind, png) = answer(&head, 1, &|| json!({}));
            assert_eq!(kind, "image/png");
            let png = image::load_from_memory(&png).unwrap();
            let one = png.width() as f64 / p["count"].as_f64().unwrap();
            // the creature's are square, and the letters' as the page has them
            let shape = if p["room"].is_null() { 1.467 / 1.333 } else { 1. };
            assert!((one / png.height() as f64 - shape).abs() < 0.01, "{p}: {} x {}", png.width(), png.height());
        }
    }

    /// Its mood goes into the address as a whole percentage. That may not make it another creature than the
    /// one in the game.
    #[test]
    fn viewers_see_the_creature_of_that_tier() {
        for tier in Tier::ALL {
            for good in 0..=1000 {
                let f = Face { mood: crate::face::mood(tier, good as f64 / 1000.), ..Default::default() };
                assert_eq!(face(f)["count"], f.loops().0.len(), "{} at {}", tier.label(), f.mood);
            }
        }
    }

    #[test]
    fn starts_answers_and_stops() {
        let shared: SharedRef = Default::default();
        let data = Data::new("http://127.0.0.1:1", 1.);
        let server = Server::start(0, shared.clone(), data.clone()).unwrap();
        assert!(Server::start(server.port, shared, data).err().unwrap().contains("in use"));
        let port = server.port;
        let ask = || {
            let mut s = TcpStream::connect(("127.0.0.1", port)).ok()?;
            s.write_all(format!("GET /state.json HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").as_bytes()).ok()?;
            let mut out = String::new();
            s.read_to_string(&mut out).ok()?;
            Some(out)
        };
        assert!(ask().unwrap().ends_with(r#"{"on":false}"#));
        drop(server);
        std::thread::sleep(Duration::from_millis(300));
        assert!(ask().is_none_or(|s| s.is_empty()));
    }
}
