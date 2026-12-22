//! Game recordings: everything the app took in during one match, in order, and what it decided.
//!
//! A file is a magic line and then records: kind (1 byte), milliseconds since the start (u32),
//! length (u32), payload. Records stand alone, so a recording cut short still plays up to there.
//! Pictures are only the parts of the screen the app looked at. Small ones are exact and stored as
//! changed 16 px blocks; large ones are JPEG.
use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufReader, Read, Write};
use std::path::Path;

const MAGIC: &[u8] = b"MAYHEM-REC 1\n";
const BLOCK: i32 = 16;
/// Rectangles up to this many pixels are kept exactly.
const EXACT: i32 = 130_000;

pub type Rect = (i32, i32, i32, i32);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Header {
    pub version: String,
    /// Unix seconds.
    pub started: f64,
    pub screen: (i32, i32),
    pub flipped: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Entry {
    // League client
    Connected,
    Disconnected,
    Phase(String),
    Session(Option<Value>),
    /// What a client request returned.
    Got(String, Option<Value>),
    /// One read of the live game data.
    Live(Option<Value>),
    // the player and the desktop
    Ui(Value),
    MarkRelic(usize),
    /// Game window: x, y, width, height, dpi.
    View(Option<[i32; 5]>),
    Front(bool),
    Key(u32, bool),
    Cursor(i32, i32),
    /// Our own windows, which the scanner ignores.
    Own(Vec<[f32; 4]>),
    /// What the app did about it. `value` is a measurement, such as how far off a timer was.
    Did { kind: String, text: String, value: Option<f64> },
}

pub enum Record {
    Entry(Entry),
    /// Pixels to put on the canvas: rectangle, and BGRA with alpha 0 where nothing changed.
    Picture(Rect, Vec<u8>),
    /// A file from the data folder.
    File(String, Vec<u8>),
}

// ------------------------------------------------------------------ JSON changes

/// What turns `old` into `new`; small when little changed.
fn diff(old: &Value, new: &Value) -> Value {
    match (old, new) {
        (Value::Object(a), Value::Object(b)) => {
            let gone: Vec<_> = a.keys().filter(|k| !b.contains_key(*k)).collect();
            let set: serde_json::Map<_, _> = b
                .iter()
                .filter(|(k, v)| a.get(*k) != Some(v))
                .map(|(k, v)| (k.clone(), a.get(k).map_or_else(|| json!(["=", v]), |o| diff(o, v))))
                .collect();
            json!(["{", set, gone])
        }
        (Value::Array(a), Value::Array(b)) => {
            let set: Vec<_> = b
                .iter()
                .enumerate()
                .filter(|(i, v)| a.get(*i) != Some(v))
                .map(|(i, v)| json!([i, a.get(i).map_or_else(|| json!(["=", v]), |o| diff(o, v))]))
                .collect();
            json!(["[", set, b.len()])
        }
        _ => json!(["=", new]),
    }
}

fn patch(value: &mut Value, change: &Value) -> Option<()> {
    match change[0].as_str()? {
        "=" => *value = change[1].clone(),
        "{" => {
            let map = value.as_object_mut()?;
            for k in change[2].as_array()? {
                map.remove(k.as_str()?);
            }
            for (k, c) in change[1].as_object()? {
                patch(map.entry(k.clone()).or_insert(Value::Null), c)?;
            }
        }
        "[" => {
            let list = value.as_array_mut()?;
            list.resize(change[2].as_u64()? as usize, Value::Null);
            for c in change[1].as_array()? {
                patch(list.get_mut(c[0].as_u64()? as usize)?, &c[1])?;
            }
        }
        _ => return None,
    }
    Some(())
}

// ------------------------------------------------------------------ the screen

/// The game screen as far as it has been seen. Alpha 255 = exact, 0 = unseen or approximate.
pub struct Canvas {
    pub size: (i32, i32),
    px: Vec<u8>,
}

impl Canvas {
    pub fn new(size: (i32, i32)) -> Self {
        Canvas { size, px: vec![0; (size.0.max(0) * size.1.max(0) * 4) as usize] }
    }

    /// Visit the on-screen part of `rect` row by row: canvas bytes and offset into a rect-sized buffer.
    fn rows(size: (i32, i32), (x, y, w, h): Rect, mut f: impl FnMut(std::ops::Range<usize>, usize)) {
        let (x0, x1) = (x.max(0), (x + w).min(size.0));
        if x1 <= x0 {
            return;
        }
        for row in y.max(0)..(y + h).min(size.1) {
            let at = ((row * size.0 + x0) * 4) as usize;
            f(at..at + ((x1 - x0) * 4) as usize, (((row - y) * w + x0 - x) * 4) as usize);
        }
    }

    /// BGRA pixels, opaque; black where nothing was recorded.
    pub fn read(&self, rect: Rect) -> Vec<u8> {
        let mut out = vec![0; (rect.2 * rect.3 * 4) as usize];
        Self::rows(self.size, rect, |at, to| {
            let n = at.len();
            out[to..to + n].copy_from_slice(&self.px[at]);
        });
        out.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        out
    }

    /// Lay a picture over the canvas, leaving out its transparent pixels.
    pub fn draw(&mut self, rect: Rect, bgra: &[u8]) {
        let px = &mut self.px;
        Self::rows(self.size, rect, |at, from| {
            for (to, p) in px[at.clone()].chunks_exact_mut(4).zip(bgra[from..from + at.len()].chunks_exact(4)) {
                if p[3] > 0 {
                    to.copy_from_slice(p);
                }
            }
        });
    }

    /// Mark a rectangle as only approximately known.
    fn blur(&mut self, rect: Rect) {
        let px = &mut self.px;
        Self::rows(self.size, rect, |at, _| px[at].chunks_exact_mut(4).for_each(|p| p[3] = 0));
    }

    /// The blocks of `rect` that differ from the canvas, packed; `None` if nothing changed.
    fn changes(&mut self, rect: Rect, bgra: &[u8]) -> Option<Vec<u8>> {
        let (_, _, w, h) = rect;
        let mut old = bgra.to_vec(); // off-screen parts never change
        old.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        Self::rows(self.size, rect, |at, to| {
            let n = at.len();
            old[to..to + n].copy_from_slice(&self.px[at]);
        });
        let (mut mask, mut data) = (vec![], vec![]);
        for (n, (bx, by)) in blocks(w, h).enumerate() {
            if n % 8 == 0 {
                mask.push(0u8);
            }
            let changed = spans(w, h, bx, by).any(|r| {
                bgra[r.clone()].chunks_exact(4).zip(old[r].chunks_exact(4)).any(|(a, b)| b[3] != 255 || a[..3] != b[..3])
            });
            if !changed {
                continue;
            }
            *mask.last_mut().unwrap() |= 1 << (n % 8);
            for r in spans(w, h, bx, by) {
                // differences from the pixel to the left pack better than colours
                let mut left = [0u8; 3];
                for p in bgra[r].chunks_exact(4) {
                    data.extend([p[0].wrapping_sub(left[0]), p[1].wrapping_sub(left[1]), p[2].wrapping_sub(left[2])]);
                    left = [p[0], p[1], p[2]];
                }
            }
        }
        if data.is_empty() {
            return None;
        }
        let mut solid = bgra.to_vec();
        solid.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        self.draw(rect, &solid);
        mask.extend(data);
        Some(mask)
    }
}

fn blocks(w: i32, h: i32) -> impl Iterator<Item = (i32, i32)> {
    (0..h).step_by(BLOCK as usize).flat_map(move |y| (0..w).step_by(BLOCK as usize).map(move |x| (x, y)))
}

/// Byte ranges of one block's rows in a `w` x `h` buffer.
fn spans(w: i32, h: i32, bx: i32, by: i32) -> impl Iterator<Item = std::ops::Range<usize>> {
    let end = (bx + BLOCK).min(w);
    (by..(by + BLOCK).min(h)).map(move |y| ((y * w + bx) * 4) as usize..((y * w + end) * 4) as usize)
}

fn unpack_blocks(w: i32, h: i32, bytes: &[u8]) -> Option<Vec<u8>> {
    let count = blocks(w, h).count();
    let (mask, mut data) = bytes.split_at_checked(count.div_ceil(8))?;
    let mut out = vec![0; (w * h * 4) as usize];
    for (n, (bx, by)) in blocks(w, h).enumerate() {
        if mask[n / 8] & (1 << (n % 8)) == 0 {
            continue;
        }
        for r in spans(w, h, bx, by) {
            let (row, rest) = data.split_at_checked(r.len() / 4 * 3)?;
            data = rest;
            let mut left = [0u8; 3];
            for (p, d) in out[r].chunks_exact_mut(4).zip(row.chunks_exact(3)) {
                left = [left[0].wrapping_add(d[0]), left[1].wrapping_add(d[1]), left[2].wrapping_add(d[2])];
                p.copy_from_slice(&[left[0], left[1], left[2], 255]);
            }
        }
    }
    Some(out)
}

// ------------------------------------------------------------------ writing

fn pack(bytes: &[u8]) -> Vec<u8> {
    let mut z = DeflateEncoder::new(Vec::new(), Compression::fast());
    let _ = z.write_all(bytes);
    z.finish().unwrap_or_default()
}

fn unpack(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = vec![];
    DeflateDecoder::new(bytes).take(1 << 28).read_to_end(&mut out).ok()?;
    Some(out)
}

pub struct Writer<W: Write> {
    out: W,
    pub bytes: u64,
    live: Value,
    canvas: Canvas,
    /// When each 32 px cell was last saved, for not saving large pictures too often.
    saved: HashMap<(i32, i32), u32>,
    small: HashMap<Rect, u32>,
    /// The newest large picture of each rectangle that was skipped, in case it turns out to matter.
    held: HashMap<Rect, (u32, Vec<u8>)>,
    files: Vec<String>,
    /// Stop adding pictures beyond this size.
    pub limit: u64,
}

impl<W: Write> Writer<W> {
    pub fn new(mut out: W, header: &Header) -> std::io::Result<Self> {
        out.write_all(MAGIC)?;
        let mut w = Writer {
            out,
            bytes: 0,
            live: Value::Null,
            canvas: Canvas::new(header.screen),
            saved: HashMap::new(),
            small: HashMap::new(),
            held: HashMap::new(),
            files: vec![],
            limit: 400 << 20,
        };
        w.record(b'H', 0, &serde_json::to_vec(header)?)?;
        Ok(w)
    }

    fn record(&mut self, kind: u8, ms: u32, payload: &[u8]) -> std::io::Result<()> {
        self.out.write_all(&[kind])?;
        self.out.write_all(&ms.to_le_bytes())?;
        self.out.write_all(&(payload.len() as u32).to_le_bytes())?;
        self.out.write_all(payload)?;
        self.bytes += payload.len() as u64 + 9;
        self.out.flush()
    }

    pub fn entry(&mut self, ms: u32, e: &Entry) -> std::io::Result<()> {
        if let Entry::Live(Some(v)) = e {
            let change = diff(&self.live, v);
            self.live = v.clone();
            return self.record(b'L', ms, &pack(&serde_json::to_vec(&change)?));
        }
        if let Entry::View(Some([_, _, w, h, _])) = e {
            if self.canvas.size != (*w, *h) {
                self.canvas = Canvas::new((*w, *h));
                self.saved.clear();
                self.small.clear();
                self.held.clear();
            }
        }
        self.record(b'E', ms, &pack(&serde_json::to_vec(e)?))
    }

    /// Add a data file. A file that's already in the recording is skipped unless it's `again`.
    pub fn file(&mut self, ms: u32, name: &str, bytes: &[u8], again: bool) -> std::io::Result<()> {
        if self.files.iter().any(|f| f == name) && !again {
            return Ok(());
        }
        self.files.push(name.into());
        let mut raw = (name.len() as u16).to_le_bytes().to_vec();
        raw.extend(name.as_bytes());
        raw.extend(bytes);
        self.record(b'F', ms, &pack(&raw))
    }

    /// Part of the screen. Saved at most once per `gap` ms; small ones exactly.
    pub fn picture(&mut self, ms: u32, rect: Rect, bgra: &[u8], gap: u32) -> std::io::Result<()> {
        let (_, _, w, h) = rect;
        if w <= 0 || h <= 0 || bgra.len() != (w * h * 4) as usize || self.bytes > self.limit {
            return Ok(());
        }
        if w * h > EXACT {
            // sweeps overlap by half, so every other strip of one is already covered
            let fresh = cells(rect).filter(|c| self.saved.get(c).is_some_and(|t| ms.saturating_sub(*t) < gap)).count();
            if fresh * 5 >= cells(rect).count() * 2 {
                self.held.insert(rect, (ms, bgra.to_vec()));
                return Ok(());
            }
            return self.jpeg(ms, rect, bgra);
        }
        if self.small.get(&rect).is_some_and(|t| ms.saturating_sub(*t) < gap) {
            return Ok(());
        }
        self.small.insert(rect, ms);
        let Some(blocks) = self.canvas.changes(rect, bgra) else { return Ok(()) };
        let mut raw = rect_bytes(rect);
        raw.extend(pack(&blocks));
        self.record(b'B', ms, &raw)
    }

    /// Something was found: save the large pictures from the last second that were skipped.
    pub fn keep(&mut self, ms: u32) -> std::io::Result<()> {
        let mut held: Vec<_> = self.held.drain().filter(|(_, (t, _))| ms.saturating_sub(*t) < 1000).collect();
        held.sort_by_key(|(r, (t, _))| (*t, *r));
        for (rect, (t, px)) in held {
            self.jpeg(t, rect, &px)?;
        }
        Ok(())
    }

    fn jpeg(&mut self, ms: u32, rect: Rect, bgra: &[u8]) -> std::io::Result<()> {
        self.held.remove(&rect);
        for c in cells(rect) {
            self.saved.insert(c, ms);
        }
        self.canvas.blur(rect);
        let rgb: Vec<u8> = bgra.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
        let mut raw = rect_bytes(rect);
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut raw, 90)
            .encode(&rgb, rect.2 as u32, rect.3 as u32, image::ExtendedColorType::Rgb8)
            .map_err(std::io::Error::other)?;
        self.record(b'J', ms, &raw)
    }
}

fn cells((x, y, w, h): Rect) -> impl Iterator<Item = (i32, i32)> {
    (y / 32..=(y + h - 1) / 32).flat_map(move |cy| (x / 32..=(x + w - 1) / 32).map(move |cx| (cx, cy)))
}

fn rect_bytes(r: Rect) -> Vec<u8> {
    [r.0, r.1, r.2, r.3].iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn parse_rect(b: &[u8]) -> Option<(Rect, &[u8])> {
    let (head, rest) = b.split_at_checked(16)?;
    let v: Vec<i32> = head.chunks_exact(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect();
    let ok = (1..=16384).contains(&v[2]) && (1..=16384).contains(&v[3]);
    ok.then_some(((v[0], v[1], v[2], v[3]), rest))
}

// ------------------------------------------------------------------ reading

pub struct Reader<R: Read> {
    input: R,
    pub header: Header,
    /// Leave the pictures out: they take most of the time.
    pub skip_pictures: bool,
    live: Value,
}

impl Reader<BufReader<std::fs::File>> {
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::new(BufReader::new(std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?))
    }
}

impl<R: Read> Reader<R> {
    pub fn new(mut input: R) -> Result<Self, String> {
        let mut magic = [0; MAGIC.len()];
        input.read_exact(&mut magic).map_err(|e| e.to_string())?;
        if magic != MAGIC {
            return Err("not a game recording this version can read".into());
        }
        let (kind, _, raw) = next_record(&mut input).ok_or("empty recording")?;
        if kind != b'H' {
            return Err("the recording has no header".into());
        }
        let header = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        Ok(Reader { input, header, skip_pictures: false, live: Value::Null })
    }
}

fn next_record(input: &mut impl Read) -> Option<(u8, u32, Vec<u8>)> {
    let mut head = [0; 9];
    input.read_exact(&mut head).ok()?;
    let len = u32::from_le_bytes(head[5..9].try_into().unwrap()) as u64;
    let mut raw = vec![];
    input.take(len).read_to_end(&mut raw).ok()?;
    (raw.len() as u64 == len).then_some((head[0], u32::from_le_bytes(head[1..5].try_into().unwrap()), raw))
}

impl<R: Read> Iterator for Reader<R> {
    type Item = (u32, Record);
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let (kind, ms, raw) = next_record(&mut self.input)?;
            let record = match kind {
                b'E' => Record::Entry(serde_json::from_slice(&unpack(&raw)?).ok()?),
                b'L' => {
                    patch(&mut self.live, &serde_json::from_slice(&unpack(&raw)?).ok()?)?;
                    Record::Entry(Entry::Live(Some(self.live.clone())))
                }
                b'F' => {
                    let raw = unpack(&raw)?;
                    let (len, rest) = raw.split_at_checked(2)?;
                    let (name, bytes) = rest.split_at_checked(u16::from_le_bytes([len[0], len[1]]) as usize)?;
                    Record::File(String::from_utf8(name.to_vec()).ok()?, bytes.to_vec())
                }
                b'B' | b'J' if self.skip_pictures => continue,
                b'B' => {
                    let (rect, rest) = parse_rect(&raw)?;
                    Record::Picture(rect, unpack_blocks(rect.2, rect.3, &unpack(rest)?)?)
                }
                b'J' => {
                    let (rect, rest) = parse_rect(&raw)?;
                    let img = image::load_from_memory_with_format(rest, image::ImageFormat::Jpeg).ok()?.to_rgb8();
                    if img.dimensions() != (rect.2 as u32, rect.3 as u32) {
                        return None;
                    }
                    Record::Picture(rect, img.pixels().flat_map(|p| [p.0[2], p.0[1], p.0[0], 255]).collect())
                }
                _ => continue, // from a newer version
            };
            return Some((ms, record));
        }
    }
}

/// A data file name from a recording, if it stays inside the folder it's unpacked to.
pub fn safe_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['\\', ':']) && name.split('/').all(|p| !p.is_empty() && p != "." && p != "..")
}

// ------------------------------------------------------------------ keeping people out of it

/// Keep only what the app uses from a client reply. Account details, chat and server keys go.
/// `None` for requests that don't belong in a recording.
pub fn reply(path: &str, body: &Value) -> Option<(String, Value)> {
    let pick = |v: &Value, keys: &[&str]| -> Value {
        keys.iter().filter_map(|k| Some((k.to_string(), v.get(*k)?.clone()))).collect::<serde_json::Map<_, _>>().into()
    };
    let body = match path {
        "/lol-gameflow/v1/session" => {
            let mut data = pick(&body["gameData"], &["gameId"]);
            for side in ["teamOne", "teamTwo"] {
                if let Some(team) = body["gameData"][side].as_array() {
                    data[side] = team.iter().map(|p| pick(p, &["championId"])).collect();
                }
            }
            data["queue"] = pick(&body["gameData"]["queue"], &["id", "gameMode", "type"]);
            // custom games only name the mode elsewhere in the reply
            let mode = body.to_string().to_ascii_uppercase().contains("\"KIWI\"").then_some("KIWI");
            json!({ "gameData": data, "mode": mode })
        }
        "/lol-champ-select/v1/session" => {
            let mut s = pick(body, &["localPlayerCellId", "benchChampions", "benchEnabled", "trades", "championSwaps"]);
            let team = body["myTeam"].as_array().into_iter().flatten();
            s["myTeam"] = team.map(|p| pick(p, &["cellId", "championId", "spell1Id", "spell2Id"])).collect();
            s
        }
        "/lol-summoner/v1/current-summoner" => json!({ "puuid": "recorded", "summonerId": 1 }),
        "/riotclient/region-locale" => pick(body, &["locale"]),
        "/lol-summoner/v1/current-summoner/rerollPoints" => pick(body, &["numberOfRolls"]),
        _ if path.starts_with("/lol-item-sets/v1/item-sets/") => {
            return Some(("/lol-item-sets/v1/item-sets/1/sets".into(), json!({ "itemSets": body["itemSets"] })));
        }
        _ => return None,
    };
    Some((path.into(), body))
}

/// Swap every player's name in the live game data for "Player 1", "Player 2"...
pub fn anonymous(live: &Value) -> Value {
    fn walk(v: &Value, names: &HashMap<String, String>) -> Value {
        match v {
            Value::String(s) => match s.split_once('#') {
                Some((name, _)) if names.contains_key(name) => format!("{}#0", names[name]).into(),
                _ => names.get(s).unwrap_or(s).clone().into(),
            },
            Value::Array(a) => a.iter().map(|v| walk(v, names)).collect(),
            Value::Object(o) => {
                let tag = |k: &str| k.eq_ignore_ascii_case("riotIdTagLine");
                o.iter().map(|(k, v)| (k.clone(), if tag(k) { "0".into() } else { walk(v, names) })).collect::<serde_json::Map<_, _>>().into()
            }
            _ => v.clone(),
        }
    }
    let mut names = HashMap::new();
    let players = live["allPlayers"].as_array().into_iter().flatten().chain([&live["activePlayer"]]);
    let mut n = 0;
    for p in players {
        let own: Vec<&str> = ["riotId", "riotIdGameName", "summonerName"]
            .iter()
            .filter_map(|k| p[*k].as_str())
            .map(|s| s.split_once('#').map_or(s, |s| s.0))
            .filter(|s| !s.is_empty())
            .collect();
        let known = own.iter().find_map(|s| names.get(*s).cloned());
        let alias: String = known.unwrap_or_else(|| {
            n += 1;
            format!("Player {n}")
        });
        for s in own {
            names.insert(s.to_string(), alias.clone());
        }
    }
    walk(live, &names)
}

// ------------------------------------------------------------------ comparing decisions

/// One decision: milliseconds, kind, text.
pub type Did = (u32, String, String);

#[derive(Debug, PartialEq)]
pub enum Change {
    Missing(Did),
    New(Did),
    /// Same kind, about the same moment, different text.
    Differs(Did, String),
}

impl Change {
    pub fn at(&self) -> u32 {
        match self {
            Change::Missing(d) | Change::New(d) | Change::Differs(d, _) => d.0,
        }
    }
}

/// Match a replay's decisions to the recorded ones, kind by kind, allowing `slack` ms.
/// Returns how many matched and everything that didn't, in order.
pub fn compare(recorded: &[Did], replayed: &[Did], slack: u32) -> (usize, Vec<Change>) {
    let mut kinds: Vec<&String> = recorded.iter().chain(replayed).map(|d| &d.1).collect();
    kinds.sort();
    kinds.dedup();
    let (mut same, mut out) = (0, vec![]);
    for kind in kinds {
        let a: Vec<&Did> = recorded.iter().filter(|d| &d.1 == kind).collect();
        let b: Vec<&Did> = replayed.iter().filter(|d| &d.1 == kind).collect();
        let near = |x: &Did, y: &Did| x.0.abs_diff(y.0) <= slack;
        // longest common subsequence of equal decisions
        let mut best = vec![vec![0usize; b.len() + 1]; a.len() + 1];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                best[i][j] = if a[i].2 == b[j].2 && near(a[i], b[j]) { best[i + 1][j + 1] + 1 } else { best[i + 1][j].max(best[i][j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        let (mut missing, mut new) = (vec![], vec![]);
        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i].2 == b[j].2 && near(a[i], b[j]) && best[i][j] == best[i + 1][j + 1] + 1 {
                same += 1;
                i += 1;
                j += 1;
            } else if j == b.len() || i < a.len() && best[i + 1][j] >= best[i][j + 1] {
                missing.push(a[i]);
                i += 1;
            } else {
                new.push(b[j]);
                j += 1;
            }
        }
        for m in missing {
            match new.iter().position(|n| near(m, n)) {
                Some(k) => out.push(Change::Differs(m.clone(), new.remove(k).2.clone())),
                None => out.push(Change::Missing(m.clone())),
            }
        }
        out.extend(new.into_iter().cloned().map(Change::New));
    }
    out.sort_by_key(|c| c.at());
    (same, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header() -> Header {
        Header { version: "t".into(), started: 5., screen: (640, 480), flipped: false }
    }
    fn noise(rect: Rect, seed: u32) -> Vec<u8> {
        let mut s = seed.max(1);
        (0..rect.2 * rect.3)
            .flat_map(|_| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                [(s >> 8) as u8, (s >> 16) as u8, (s >> 24) as u8, 255]
            })
            .collect()
    }
    fn read(bytes: &[u8]) -> Vec<(u32, Record)> {
        Reader::new(bytes).unwrap().collect()
    }

    #[test]
    fn json_changes_are_small_and_exact() {
        let a = json!({"t": 1.5, "p": [{"hp": 10, "items": [1, 2]}, {"hp": 9}], "gone": true, "n": null});
        let b = json!({"t": 2.5, "p": [{"hp": 10, "items": [1]}, {"hp": 8}, {"hp": 1}], "n": ["="], "new": {"a": null}});
        for (from, to) in [(&a, &b), (&b, &a), (&Value::Null, &a), (&a, &a)] {
            let mut v = from.clone();
            patch(&mut v, &diff(from, to)).unwrap();
            assert_eq!(&v, to);
        }
    }

    #[test]
    fn a_recording_plays_back_exactly_even_when_cut_short() {
        let live = |t: f64| Entry::Live(Some(json!({"gameData": {"gameTime": t}, "allPlayers": [1, 2, 3]})));
        let entries = [Entry::Phase("ChampSelect".into()), live(1.), Entry::Live(None), live(2.), Entry::Key(9, true)];
        let mut w = Writer::new(vec![], &header()).unwrap();
        for (i, e) in entries.iter().enumerate() {
            w.entry(i as u32 * 10, e).unwrap();
        }
        w.file(60, "cache/a.json", b"{}", false).unwrap();
        w.file(61, "cache/a.json", b"changed", false).unwrap();
        w.file(62, "cache/a.json", b"again", true).unwrap();
        let bytes = w.out;
        let got = read(&bytes);
        let back: Vec<_> = got.iter().filter_map(|(t, r)| if let Record::Entry(e) = r { Some((*t, e.clone())) } else { None }).collect();
        assert_eq!(back, entries.iter().enumerate().map(|(i, e)| (i as u32 * 10, e.clone())).collect::<Vec<_>>());
        let files: Vec<_> = got.iter().filter_map(|(_, r)| if let Record::File(n, b) = r { Some((n.as_str(), b.as_slice())) } else { None }).collect();
        assert_eq!(files, [("cache/a.json", b"{}".as_slice()), ("cache/a.json", b"again")]);
        assert_eq!(read(&bytes[..bytes.len() - 3]).len(), got.len() - 1);
        assert!(Reader::new(&b"something else entirely"[..]).is_err());
    }

    #[test]
    fn small_pictures_are_exact_and_only_changes_are_stored() {
        let rect = (600, 100, 70, 50); // hangs over the right edge
        let mut w = Writer::new(vec![], &header()).unwrap();
        let mut px = noise(rect, 7);
        w.picture(0, rect, &px, 0).unwrap();
        let first = w.bytes;
        w.picture(10, rect, &px, 0).unwrap();
        px[(20 * 70 + 5) * 4] ^= 0x55;
        w.picture(20, rect, &px, 0).unwrap();
        assert!(w.bytes - first < 900, "one block, not {} bytes", w.bytes - first);
        // an approximate picture over it means the next exact one is stored in full
        let big = (400, 0, 240, 480);
        w.jpeg(30, big, &noise(big, 3)).unwrap();
        w.picture(40, rect, &px, 0).unwrap();
        let mut canvas = Canvas::new((640, 480));
        let mut seen = 0;
        for (t, r) in read(&w.out) {
            let Record::Picture(at, p) = r else { panic!() };
            canvas.draw(at, &p);
            seen += 1;
            if t == 20 || t == 40 {
                let inside = (600, 100, 40, 50);
                let want: Vec<u8> = px.chunks_exact(4).enumerate().filter(|(i, _)| i % 70 < 40).flat_map(|(_, p)| p.to_vec()).collect();
                assert!(canvas.read(inside) == want, "at {t}");
            }
        }
        assert_eq!(seen, 4);
        assert_eq!(canvas.read((-2, -2, 3, 3))[..4], [0, 0, 0, 255]);
    }

    #[test]
    fn large_pictures_are_thinned_out_but_kept_when_something_was_found() {
        let strip = (0, 100, 640, 210);
        let mut w = Writer::new(vec![], &header()).unwrap();
        for t in 0..10 {
            w.picture(t * 200, strip, &noise(strip, t + 1), 1500).unwrap();
        }
        w.keep(1900).unwrap();
        let times: Vec<u32> = read(&w.out).iter().map(|r| r.0).collect();
        assert_eq!(times, [0, 1600, 1800]);
        w.limit = 0;
        let size = w.bytes;
        w.picture(9000, strip, &noise(strip, 99), 0).unwrap();
        assert_eq!(w.bytes, size);
    }

    #[test]
    fn nobody_is_named() {
        let live = json!({
            "activePlayer": {"riotId": "Ann#EUW", "riotIdGameName": "Ann", "riotIdTagLine": "EUW", "summonerName": "Ann#EUW", "level": 3},
            "allPlayers": [
                {"riotId": "Bob#1", "riotIdGameName": "Bob", "summonerName": "Bob#1", "championName": "Annie"},
                {"riotId": "Ann#EUW", "riotIdGameName": "Ann", "summonerName": "Ann#EUW", "championName": "Viktor"},
            ],
            "events": {"Events": [{"EventName": "ChampionKill", "KillerName": "Ann", "VictimName": "Bob", "Assisters": ["Bob"]}]},
        });
        let out = anonymous(&live);
        let text = out.to_string();
        assert!(!text.contains("\"Ann\"") && !text.contains("Ann#") && !text.contains("Bob") && !text.contains("EUW"), "{text}");
        assert_eq!(out["activePlayer"]["riotId"], out["allPlayers"][1]["riotId"]);
        assert_eq!(out["events"]["Events"][0]["KillerName"], out["allPlayers"][1]["riotIdGameName"]);
        assert_eq!(out["allPlayers"][0]["championName"], "Annie");

        let session = json!({"localPlayerCellId": 2, "chatDetails": {"multiUserChatPassword": "secret"},
            "myTeam": [{"cellId": 2, "championId": 1, "puuid": "abc", "gameName": "Ann"}]});
        let (_, body) = reply("/lol-champ-select/v1/session", &session).unwrap();
        assert_eq!(body, json!({"localPlayerCellId": 2, "myTeam": [{"cellId": 2, "championId": 1}]}));
        let flow = json!({"gameClient": {"encryptionKey": "k"}, "gameData": {"gameId": 4, "queue": {"id": -1},
            "teamOne": [{"championId": 1, "puuid": "abc", "summonerName": "Ann"}]}, "map": {"gameMode": "KIWI"}});
        let (_, body) = reply("/lol-gameflow/v1/session", &flow).unwrap();
        assert_eq!(body, json!({"gameData": {"gameId": 4, "queue": {"id": -1}, "teamOne": [{"championId": 1}]}, "mode": "KIWI"}));
        assert!(reply("/lol-match-history/v1/games", &json!({})).is_none());
        assert_eq!(reply("/lol-item-sets/v1/item-sets/123/sets", &json!({"accountId": 9, "itemSets": []})).unwrap().1, json!({"itemSets": []}));
        assert!(safe_name("cache/a.json") && !safe_name("../a") && !safe_name("C:/a") && !safe_name("/a"));
    }

    #[test]
    fn decisions_are_matched_by_kind_text_and_time() {
        let d = |t: u32, k: &str, s: &str| (t * 1000, k.to_string(), s.to_string());
        let old = [d(1, "cards", "A"), d(5, "cards", "B"), d(9, "relic", "0 taken"), d(20, "cards", "C")];
        let new = [d(1, "cards", "A"), d(6, "cards", "X"), d(10, "relic", "0 taken"), d(40, "cards", "C")];
        let (same, changes) = compare(&old, &new, 3000);
        assert_eq!(same, 2);
        assert_eq!(changes, [Change::Differs(d(5, "cards", "B"), "X".into()), Change::Missing(d(20, "cards", "C")), Change::New(d(40, "cards", "C"))]);
    }
}
