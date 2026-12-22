//! A page for streamers: OBS shows it over the game (Sources, Browser), because the overlay itself
//! is hidden from screen capture. Off unless turned on in Settings. It's served to this PC only,
//! can't change anything, and has no player names.
use crate::data::Data;
use crate::draft;
use crate::state::SharedRef;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const PAGE: &str = include_str!("../assets/stream.html");
const FONT: &[u8] = include_bytes!("../assets/fonts/ChakraPetch-Bold.ttf");

pub struct Server {
    pub port: u16,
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
        let run = move || {
            for stream in listener.incoming().flatten() {
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                serve(stream, port, &|| state(&shared, &data));
            }
        };
        std::thread::Builder::new().name("stream".into()).spawn(run).map_err(|e| e.to_string())?;
        log::info!("stream page on port {port}");
        Ok(Server { port, stop })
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
    let headers = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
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
    match request.next().unwrap_or_default().split('?').next().unwrap_or_default() {
        "/" => ("200 OK", "text/html; charset=utf-8", PAGE.into()),
        "/state.json" => ("200 OK", "application/json", state().to_string().into_bytes()),
        "/font.ttf" => ("200 OK", "font/ttf", FONT.into()),
        _ => ("404 Not Found", text, b"Not found".to_vec()),
    }
}

/// What viewers see: your champion, picks and the offer on screen.
fn state(shared: &SharedRef, data: &Data) -> Value {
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
        .map(|b| {
            let mut v = card(b.aug_id);
            v["name"] = json!(b.name);
            v["tier"] = json!(b.tier.label());
            v["color"] = json!(b.tier.rgb());
            v["wr"] = json!(b.wr.is_finite().then(|| (b.wr * 1000.).round() / 10.));
            v["call"] = json!(b.verdict.as_ref().map(|v| (v.call.label(), v.call.rgb())));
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
        assert!(ask("GET /config.json HTTP/1.1\r\nHost: 127.0.0.1:4717\r\n\r\n").0.starts_with("404"));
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
