//! Party sharing: friends in the same League party see each other's offers and picks.
//! The room and its key both come from the party's id, so there is nothing to type. Messages are
//! sealed on this PC; the relay passes them on without being able to read them. No names are sent.
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305, NONCE_LEN};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Connector, Message, WebSocket};

/// The relay used when the settings don't name one. Empty: none yet.
pub const RELAY: &str = "";
/// The relay refuses anything longer.
const MAX_BYTES: usize = 4096;
const REPEAT: Duration = Duration::from_secs(25);
const PING: Duration = Duration::from_secs(30);
const SILENT: Duration = Duration::from_secs(80);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mate {
    pub champ: u32,
    pub round: u32,
    /// The cards on screen, each with its place among all of its rarity (0 of 0 when unknown).
    pub offer: Vec<(u32, u32, u32)>,
    pub picked: Vec<u32>,
}
impl Mate {
    /// "Choosing BEES!!! (2nd of 71), ..." or "Took ...".
    pub fn line(&self, name: impl Fn(u32) -> Option<String>) -> Option<String> {
        let cards: Vec<_> = self
            .offer
            .iter()
            .filter_map(|c| Some(if c.2 > 0 { format!("{} ({} of {})", name(c.0)?, c.1, c.2) } else { name(c.0)? }))
            .collect();
        let picks: Vec<_> = self.picked.iter().filter_map(|id| name(*id)).collect();
        match (cards.is_empty(), picks.is_empty()) {
            (false, _) => Some(format!("Choosing {}", cards.join(", "))),
            (true, false) => Some(format!("Took {}", picks.join(", "))),
            _ => None,
        }
    }
}
/// What the companion shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Squad {
    /// You are in a party and sharing is on.
    pub on: bool,
    pub online: bool,
    pub mates: Vec<Mate>,
}

#[derive(Serialize, Deserialize)]
struct Note {
    from: u64,
    seq: u64,
    /// None: leaving.
    mate: Option<Mate>,
}

struct Room {
    id: String,
    key: LessSafeKey,
    rng: SystemRandom,
}
impl Room {
    fn new(party: &str) -> Self {
        let hash = |what: &str| Sha256::digest(format!("mayhem-companion/party/{what}/{party}"));
        let key = UnboundKey::new(&CHACHA20_POLY1305, &hash("key")).expect("a 32 byte key");
        Self { id: format!("{:x}", hash("room"))[..32].into(), key: LessSafeKey::new(key), rng: SystemRandom::new() }
    }
    fn random(&self) -> u64 {
        let mut b = [0; 8];
        let _ = self.rng.fill(&mut b);
        u64::from_le_bytes(b) >> 11 // whole in any JSON reader
    }
    fn seal(&self, note: &Note) -> Option<Vec<u8>> {
        let mut nonce = [0; NONCE_LEN];
        self.rng.fill(&mut nonce).ok()?;
        let mut body = serde_json::to_vec(note).ok()?;
        self.key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut body).ok()?;
        Some([&nonce[..], &body].concat()).filter(|b| b.len() <= MAX_BYTES)
    }
    fn open(&self, bytes: &[u8]) -> Option<Note> {
        let nonce: [u8; NONCE_LEN] = bytes.get(..NONCE_LEN)?.try_into().ok()?;
        let mut body = bytes[NONCE_LEN..].to_vec();
        let plain = self.key.open_in_place(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut body).ok()?;
        let mut note: Note = serde_json::from_slice(plain).ok()?;
        if let Some(m) = &mut note.mate {
            m.offer.truncate(4);
            m.picked.truncate(8);
        }
        Some(note)
    }
}

/// The party to share with: its id, when someone else is in it.
pub fn party(lobby: &serde_json::Value) -> Option<String> {
    let id = lobby["partyId"].as_str().filter(|id| id.len() >= 16)?;
    (lobby["members"].as_array()?.len() > 1).then(|| id.to_string())
}

/// The room's address. Unencrypted servers are only allowed on this PC.
fn address(server: &str, room: &str) -> Result<String, String> {
    let server = server.trim().trim_end_matches('/');
    let local = ["ws://127.0.0.1:", "ws://localhost:"].iter().any(|l| server.starts_with(l));
    if !server.starts_with("wss://") && !local {
        return Err("the party server's address has to start with wss://".into());
    }
    Ok(format!("{server}/room/{room}"))
}

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

fn connect(url: &str) -> Result<Socket, String> {
    let err = |e: &dyn std::fmt::Display| e.to_string();
    let req = url.into_client_request().map_err(|e| err(&e))?;
    let host = req.uri().host().ok_or("no host")?.to_string();
    let port = req.uri().port_u16().unwrap_or(if url.starts_with("wss") { 443 } else { 80 });
    let mut last = "no address".to_string();
    for addr in (host.as_str(), port).to_socket_addrs().map_err(|e| err(&e))? {
        let tcp = match TcpStream::connect_timeout(&addr, Duration::from_secs(5)) {
            Ok(tcp) => tcp,
            Err(e) => {
                last = e.to_string();
                continue;
            }
        };
        let _ = tcp.set_nodelay(true);
        tcp.set_read_timeout(Some(Duration::from_secs(8))).map_err(|e| err(&e))?;
        tcp.set_write_timeout(Some(Duration::from_secs(8))).map_err(|e| err(&e))?;
        let tls = Connector::Rustls(crate::net::web_tls());
        let (ws, _) = tungstenite::client_tls_with_config(req, tcp, None, Some(tls)).map_err(|e| err(&e))?;
        let tcp = match ws.get_ref() {
            MaybeTlsStream::Plain(s) => s,
            MaybeTlsStream::Rustls(s) => &s.sock,
            _ => return Err("unexpected stream".into()),
        };
        tcp.set_read_timeout(Some(Duration::from_millis(400))).map_err(|e| err(&e))?;
        return Ok(ws);
    }
    Err(last)
}

/// A connection to the party's room, kept up until this is dropped.
pub struct Link {
    tx: Sender<Mate>,
    alive: Arc<AtomicBool>,
}
impl Drop for Link {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::SeqCst);
    }
}
impl Link {
    pub fn start(server: &str, party: &str, changed: impl Fn(Squad) + Send + 'static) -> Result<Self, String> {
        let room = Room::new(party);
        let url = address(server, &room.id)?;
        let (tx, rx) = channel();
        let alive = Arc::new(AtomicBool::new(true));
        let worker = Worker {
            url,
            me: room.random(),
            room,
            rx,
            alive: alive.clone(),
            seq: 0,
            mine: None,
            peers: HashMap::new(),
            shown: Squad::default(),
            changed: Box::new(changed),
        };
        std::thread::Builder::new().name("party".into()).spawn(move || worker.run()).map_err(|e| e.to_string())?;
        Ok(Self { tx, alive })
    }
    /// Your own state; repeats cost nothing.
    pub fn tell(&self, mate: Mate) {
        let _ = self.tx.send(mate);
    }
}

struct Worker {
    url: String,
    room: Room,
    me: u64,
    rx: Receiver<Mate>,
    alive: Arc<AtomicBool>,
    seq: u64,
    mine: Option<Mate>,
    peers: HashMap<u64, (u64, Mate, Instant)>,
    shown: Squad,
    changed: Box<dyn Fn(Squad) + Send>,
}
impl Worker {
    fn run(mut self) {
        let mut wait = Duration::from_secs(2);
        loop {
            match connect(&self.url) {
                Ok(ws) => {
                    log::info!("party: connected");
                    let since = Instant::now();
                    if let Err(e) = self.session(ws) {
                        log::info!("party: disconnected: {e}");
                    }
                    if since.elapsed() > Duration::from_secs(60) {
                        wait = Duration::from_secs(2);
                    }
                }
                Err(e) => log::info!("party: can't connect: {e}"),
            }
            self.show(false);
            let until = Instant::now() + wait;
            loop {
                match self.rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                    Ok(m) => self.mine = Some(m),
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            wait = (wait * 2).min(Duration::from_secs(60));
        }
    }

    fn show(&mut self, online: bool) {
        self.peers.retain(|_, p| p.2.elapsed() < SILENT);
        let mut mates: Vec<_> = self.peers.values().map(|p| p.1.clone()).collect();
        mates.sort_by_key(|m| m.champ);
        let now = Squad { on: true, online, mates };
        if now != self.shown && self.alive.load(Ordering::SeqCst) {
            self.shown = now.clone();
            (self.changed)(now);
        }
    }

    fn send(&mut self, ws: &mut Socket, mate: Option<Mate>) -> Result<(), String> {
        self.seq += 1;
        let Some(bytes) = self.room.seal(&Note { from: self.me, seq: self.seq, mate }) else { return Ok(()) };
        ws.send(Message::Binary(bytes)).map_err(|e| e.to_string())
    }

    /// Until the connection breaks (Err) or the party is over (Ok).
    fn session(&mut self, mut ws: Socket) -> Result<(), String> {
        let (mut heard, mut pinged) = (Instant::now(), Instant::now());
        let mut sent: Option<Instant> = None;
        loop {
            loop {
                match self.rx.try_recv() {
                    Ok(m) if self.mine.as_ref() == Some(&m) => {}
                    Ok(m) => (self.mine, sent) = (Some(m), None),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        let _ = self.send(&mut ws, None);
                        let _ = ws.close(None);
                        let _ = ws.flush();
                        return Ok(());
                    }
                }
            }
            if self.mine.is_some() && sent.is_none_or(|t| t.elapsed() > REPEAT) {
                self.send(&mut ws, self.mine.clone())?;
                sent = Some(Instant::now());
            }
            if pinged.elapsed() > PING {
                ws.send(Message::Text("ping".into())).map_err(|e| e.to_string())?;
                pinged = Instant::now();
            }
            match ws.read() {
                Ok(Message::Close(_)) => return Err("closed by the server".into()),
                Ok(m) => {
                    heard = Instant::now();
                    match m {
                        Message::Text(t) if t.as_str() == "join" => sent = None, // they need to hear from us
                        Message::Binary(b) => self.take(&b),
                        _ => {}
                    }
                }
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(e) => return Err(e.to_string()),
            }
            if heard.elapsed() > PING * 3 {
                return Err("the server went quiet".into());
            }
            self.show(true);
        }
    }

    fn take(&mut self, bytes: &[u8]) {
        let Some(note) = self.room.open(bytes).filter(|n| n.from != self.me) else { return };
        if self.peers.get(&note.from).is_some_and(|p| p.0 >= note.seq) {
            return;
        }
        match note.mate {
            // a League party has five; the rest is someone restarting the app
            Some(m) if self.peers.len() < 8 || self.peers.contains_key(&note.from) => {
                self.peers.retain(|id, p| *id == note.from || p.1.champ != m.champ);
                self.peers.insert(note.from, (note.seq, m, Instant::now()));
            }
            Some(_) => {}
            None => {
                self.peers.remove(&note.from);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex;

    /// What the real relay does, in a few lines.
    fn relay() -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("ws://127.0.0.1:{}", listener.local_addr().unwrap().port());
        std::thread::spawn(move || {
            let mut all: Vec<WebSocket<TcpStream>> = vec![];
            listener.set_nonblocking(true).unwrap();
            loop {
                if let Ok((s, _)) = listener.accept() {
                    s.set_nonblocking(false).unwrap();
                    let ws = tungstenite::accept(s).unwrap();
                    ws.get_ref().set_read_timeout(Some(Duration::from_millis(5))).unwrap();
                    for o in &mut all {
                        let _ = o.send(Message::Text("join".into()));
                    }
                    all.push(ws);
                }
                for i in 0..all.len() {
                    if let Ok(m @ Message::Binary(_)) = all[i].read() {
                        for (j, o) in all.iter_mut().enumerate() {
                            if j != i {
                                let _ = o.send(m.clone());
                            }
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        });
        at
    }
    fn join(server: &str, party: &str) -> (Link, Arc<Mutex<Squad>>) {
        let seen = Arc::new(Mutex::new(Squad::default()));
        let s = seen.clone();
        (Link::start(server, party, move |v| *s.lock().unwrap() = v).unwrap(), seen)
    }
    fn wait(seen: &Mutex<Squad>, what: &str, ok: impl Fn(&Squad) -> bool) {
        for _ in 0..600 {
            if ok(&seen.lock().unwrap()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("{what}: {:?}", seen.lock().unwrap());
    }

    /// Also run against the real relay: RELAY_URL=ws://127.0.0.1:8787 cargo test --lib squad
    #[test]
    fn a_party_sees_each_other_and_nobody_else_does() {
        let server = std::env::var("RELAY_URL").unwrap_or_else(|_| relay());
        let party = format!("test-{:?}-{}", Instant::now(), std::process::id());
        let (a, a_sees) = join(&server, &party);
        let ann = Mate { champ: 1, round: 2, offer: vec![(10, 3, 71), (11, 0, 0)], picked: vec![9] };
        a.tell(ann.clone());
        wait(&a_sees, "online", |s| s.online);
        let (_c, c_sees) = join(&server, "another party of the same length");
        // joins later and still gets what was said before
        let (b, b_sees) = join(&server, &party);
        wait(&b_sees, "ann's state", |s| s.mates == [ann.clone()]);
        assert!(a_sees.lock().unwrap().mates.is_empty(), "nothing to show before b says something");
        b.tell(Mate { champ: 2, ..Default::default() });
        wait(&a_sees, "b's state", |s| s.mates.iter().map(|m| m.champ).eq([2]));
        a.tell(Mate { picked: vec![9, 10], offer: vec![], ..ann.clone() });
        wait(&b_sees, "the pick", |s| s.mates.first().is_some_and(|m| m.picked == [9, 10] && m.offer.is_empty()));
        drop(a);
        wait(&b_sees, "ann leaving", |s| s.mates.is_empty());
        assert!(c_sees.lock().unwrap().mates.is_empty());
    }

    #[test]
    fn only_the_same_party_can_read_a_message() {
        let (room, other) = (Room::new("one party's id"), Room::new("other party's id"));
        assert_ne!(room.id, other.id);
        assert!(!room.id.contains("party"));
        let note = Note { from: 1, seq: 1, mate: Some(Mate { champ: 112, picked: vec![1; 50], ..Default::default() }) };
        let mut sealed = room.seal(&note).unwrap();
        assert!(!String::from_utf8_lossy(&sealed).contains("champ"));
        assert_eq!(room.open(&sealed).unwrap().mate.unwrap().picked.len(), 8);
        assert!(other.open(&sealed).is_none());
        *sealed.last_mut().unwrap() ^= 1;
        assert!(room.open(&sealed).is_none(), "changed on the way");
        assert!(room.open(&[1, 2, 3]).is_none());
        let long = Note { from: 1, seq: 1, mate: Some(Mate { picked: vec![1234; 2000], ..Default::default() }) };
        assert!(room.seal(&long).is_none());
        let mut m = Mate { offer: vec![(1, 2, 71), (2, 0, 0), (3, 1, 9)], picked: vec![2], ..Default::default() };
        let name = |id| (id < 3).then(|| format!("Card {id}"));
        assert_eq!(m.line(name).unwrap(), "Choosing Card 1 (2 of 71), Card 2");
        m.offer.clear();
        assert_eq!(m.line(name).unwrap(), "Took Card 2");
        m.picked.clear();
        assert_eq!(m.line(name), None);
    }

    #[test]
    fn a_party_needs_company_and_a_safe_server() {
        let lobby = |n: usize| json!({"partyId": "0f3b0a52-7d0c-4f0e-9d55-000000000000", "members": vec![json!({}); n]});
        assert!(party(&lobby(2)).is_some());
        assert_eq!((party(&lobby(1)), party(&json!({"members": [{}, {}]})), party(&json!(null))), (None, None, None));
        assert_eq!(address("wss://relay.example/ ", "ab").unwrap(), "wss://relay.example/room/ab");
        assert!(address("ws://127.0.0.1:8787", "ab").is_ok());
        assert!(["", "ws://relay.example", "https://relay.example", "ws://127.0.0.1.evil.example"].iter().all(|a| address(a, "ab").is_err()));
    }
}
