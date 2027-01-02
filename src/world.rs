//! Everything the engine and the scanner see of the outside world goes through here, so a match
//! can be recorded and played back. Recording is off unless `record_games` is set; the files
//! stay on this PC.
use crate::capture::View;
use crate::clock;
use crate::config::data_dir;
use crate::tape::{self, Canvas, Entry, Header, Rect, Writer};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Mirrors `Config::record_games`.
pub static ENABLED: AtomicBool = AtomicBool::new(false);
/// Older recordings are deleted beyond this many.
pub const MAX_RECORDINGS: usize = 5;

// ------------------------------------------------------------------ recording

enum Job {
    Entry(Entry),
    File(String, Vec<u8>, bool),
    Picture(Rect, Vec<u8>, u32),
    Keep,
}

struct Recorder {
    tx: Sender<(u32, Job)>,
    start: Instant,
    /// The last of each kind of state, to write only changes.
    state: HashMap<String, Entry>,
}

static RECORDER: Mutex<Option<Recorder>> = Mutex::new(None);
/// Quick check for the hot paths.
static RECORDING: AtomicBool = AtomicBool::new(false);
/// What led up to a match, before we know it's a Mayhem one.
static PRELUDE: Mutex<Vec<Entry>> = Mutex::new(vec![]);
/// Pixels waiting to be written.
static PENDING: AtomicU64 = AtomicU64::new(0);

pub fn dir() -> PathBuf {
    data_dir().join("recordings")
}

/// Finished recordings, oldest first.
pub fn recordings() -> Vec<PathBuf> {
    let files = std::fs::read_dir(dir()).into_iter().flatten().flatten().map(|e| e.path());
    let mut files: Vec<_> = files.filter(|p| p.extension().is_some_and(|e| e == "rec")).collect();
    files.sort();
    files
}

fn job(job: Job) {
    if let Some(r) = RECORDER.lock().unwrap().as_ref() {
        let _ = r.tx.send((r.start.elapsed().as_millis() as u32, job));
    }
}

/// Start recording this match, if recordings are on and none is running.
pub fn begin(flipped: bool) {
    if clock::simulated() || !ENABLED.load(Ordering::Relaxed) || RECORDING.load(Ordering::Relaxed) {
        return;
    }
    let view = View::game().unwrap_or_else(View::primary);
    let header = Header { version: env!("CARGO_PKG_VERSION").into(), started: clock::unix(), screen: (view.width, view.height), flipped };
    // one that was cut short (the app was closed mid-game) still plays up to that point
    for e in std::fs::read_dir(dir()).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|e| e == "part")) {
        let _ = std::fs::rename(e.path(), e.path().with_extension("rec"));
    }
    let path = dir().join(format!("{:.0}.part", header.started));
    let file = std::fs::create_dir_all(dir()).and_then(|_| std::fs::File::create(&path));
    let mut writer = match file.and_then(|f| Writer::new(std::io::BufWriter::new(f), &header)) {
        Ok(w) => w,
        Err(e) => return log::warn!("couldn't start recording: {e}"),
    };
    let (tx, rx) = channel::<(u32, Job)>();
    PENDING.store(0, Ordering::Relaxed);
    let run = move || {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL); // the game comes first
        }
        for (ms, job) in rx {
            let result = match job {
                Job::Entry(Entry::Live(Some(v))) => writer.entry(ms, &Entry::Live(Some(tape::anonymous(&v)))),
                Job::Entry(e) => writer.entry(ms, &e),
                Job::File(name, bytes, again) => writer.file(ms, &name, &bytes, again),
                Job::Keep => writer.keep(ms),
                Job::Picture(rect, px, gap) => {
                    PENDING.fetch_sub(px.len() as u64, Ordering::Relaxed);
                    writer.picture(ms, rect, &px, gap)
                }
            };
            if let Err(e) = result {
                log::warn!("recording stopped: {e}");
                RECORDING.store(false, Ordering::Relaxed);
                break;
            }
        }
        let bytes = writer.bytes;
        drop(writer);
        let done = path.with_extension("rec");
        if std::fs::rename(&path, &done).is_ok() {
            log::info!("recorded this match: {} ({:.1} MB)", done.display(), bytes as f64 / 1e6);
        }
        let all = recordings();
        for old in &all[..all.len().saturating_sub(MAX_RECORDINGS)] {
            let _ = std::fs::remove_file(old);
        }
    };
    if std::thread::Builder::new().name("recorder".into()).spawn(run).is_err() {
        return;
    }
    *RECORDER.lock().unwrap() = Some(Recorder { tx, start: Instant::now(), state: HashMap::new() });
    RECORDING.store(true, Ordering::Relaxed);
    log::info!("recording this match");
    for name in ["config.json", "layout.json", "relic_calibration.json", "picks.json", "relics.json"] {
        keep_file(name);
    }
    let prelude = std::mem::take(&mut *PRELUDE.lock().unwrap());
    for e in std::iter::once(Entry::Connected).chain(prelude) {
        job(Job::Entry(e));
    }
}

/// The match is over. The file is finished on its own thread.
pub fn finish() {
    RECORDING.store(false, Ordering::Relaxed);
    RECORDER.lock().unwrap().take();
}

/// Something came in from outside.
pub fn note(e: Entry) {
    if clock::simulated() || !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    if !RECORDING.load(Ordering::Relaxed) {
        let mut prelude = PRELUDE.lock().unwrap();
        match &e {
            Entry::Phase(_) => prelude.clear(), // whatever led up to an earlier lobby
            Entry::Session(_) | Entry::Got(..) => {}
            _ => return,
        }
        if prelude.len() < 64 {
            prelude.push(e);
        }
        return;
    }
    let state = match &e {
        Entry::View(_) => Some("view".to_string()),
        Entry::Front(_) => Some("front".into()),
        Entry::Own(_) => Some("own".into()),
        Entry::Key(vk, _) => Some(format!("key {vk}")),
        _ => None,
    };
    if let (Some(key), Some(r)) = (state, RECORDER.lock().unwrap().as_mut()) {
        if r.state.insert(key, e.clone()).as_ref() == Some(&e) {
            return;
        }
    }
    job(Job::Entry(e));
}

/// What a League client request returned.
pub fn got(path: &str, body: Option<&Value>) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    if let Some((path, clean)) = tape::reply(path, body.unwrap_or(&Value::Null)) {
        note(Entry::Got(path, body.map(|_| clean)));
    }
}

/// The app did something worth comparing between a match and its replay.
pub fn did(kind: &str, text: &str, value: Option<f64>) {
    if let Some(s) = STAGE.get() {
        let mut s = s.lock().unwrap();
        let ms = s.ms();
        s.did.push((ms, kind.into(), text.into(), value));
    } else if RECORDING.load(Ordering::Relaxed) {
        job(Job::Entry(Entry::Did { kind: kind.into(), text: text.into(), value }));
    }
}

/// Put a file from the data folder in the recording, so a replay uses the same statistics.
pub fn keep_file(name: &str) {
    if RECORDING.load(Ordering::Relaxed) {
        if let Ok(bytes) = std::fs::read(data_dir().join(name)) {
            job(Job::File(name.into(), bytes, name == "config.json"));
        }
    }
}

/// Part of the game screen the app just looked at; saved at most once per `gap` ms.
pub fn picture(rect: Rect, bgra: &[u8], gap: u32) {
    if RECORDING.load(Ordering::Relaxed) && PENDING.load(Ordering::Relaxed) < 150 << 20 {
        PENDING.fetch_add(bgra.len() as u64, Ordering::Relaxed);
        job(Job::Picture(rect, bgra.to_vec(), gap));
    }
}

/// Cards were found: the pictures behind them matter.
pub fn keep() {
    if RECORDING.load(Ordering::Relaxed) {
        job(Job::Keep);
    }
}

// ------------------------------------------------------------------ playing back

/// The world as the recording has it at this moment.
pub struct Stage {
    pub started: f64,
    pub view: Option<View>,
    pub front: bool,
    pub keys: HashSet<u32>,
    pub cursor: (i32, i32),
    pub own: Vec<[f32; 4]>,
    /// Newest live data and when it was read (unix seconds).
    pub live: Option<(f64, Value)>,
    pub canvas: Canvas,
    pub replies: HashMap<String, Vec<(u32, Option<Value>)>>,
    pub did: Vec<(u32, String, String, Option<f64>)>,
}

impl Stage {
    fn ms(&self) -> u32 {
        ((clock::unix() - self.started) * 1000.).max(0.) as u32
    }
}

pub static STAGE: OnceLock<Mutex<Stage>> = OnceLock::new();

fn stage<T>(f: impl FnOnce(&mut Stage) -> T) -> Option<T> {
    STAGE.get().map(|s| f(&mut s.lock().unwrap()))
}

/// The reply recorded around now: requests may come a little earlier than they did live.
pub fn replayed_reply(path: &str) -> Option<Value> {
    let path = tape::reply(path, &Value::Null)?.0;
    stage(|s| {
        let now = s.ms() + 2000;
        let all = s.replies.get(&path)?;
        all.iter().rev().find(|(t, _)| *t <= now).or(all.first())?.1.clone()
    })?
}

/// The game's own live data, about once a second.
pub fn live() -> Option<Value> {
    if clock::simulated() {
        return stage(|s| {
            let (at, mut v) = s.live.clone()?;
            // replayed polls fall between the recorded ones: keep the game clock running
            if let Some(t) = v["gameData"]["gameTime"].as_f64() {
                v["gameData"]["gameTime"] = (t + (clock::unix() - at).clamp(0., 2.)).into();
            }
            Some(v)
        })?;
    }
    let reply = crate::net::local().get("https://127.0.0.1:2999/liveclientdata/allgamedata").timeout(Duration::from_millis(900)).call();
    let body = reply.ok().and_then(|r| r.into_json::<Value>().ok());
    if RECORDING.load(Ordering::Relaxed) {
        note(Entry::Live(body.clone()));
    }
    body
}

/// The game window.
pub fn view() -> Option<View> {
    if clock::simulated() {
        return stage(|s| s.view)?;
    }
    let v = View::game();
    if RECORDING.load(Ordering::Relaxed) {
        note(Entry::View(v.map(|v| [v.x, v.y, v.width, v.height, v.dpi as i32])));
    }
    v
}

/// The game window is in front (not alt-tabbed, not another app over it).
pub fn in_front() -> bool {
    if let Some(front) = stage(|s| s.front) {
        return front;
    }
    use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow};
    let front = unsafe {
        let mut name = [0u16; 64];
        let n = GetClassNameW(GetForegroundWindow(), &mut name);
        String::from_utf16_lossy(&name[..n.max(0) as usize]) == "RiotWindowClass"
    };
    note(Entry::Front(front));
    front
}

/// For the scoreboard key and, while cards are up, the left mouse button. The overlay looks at its own shortcuts itself.
pub fn key(vk: u32) -> bool {
    if let Some(down) = stage(|s| s.keys.contains(&vk)) {
        return down;
    }
    let down = unsafe { (windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 };
    if down && vk == 1 && RECORDING.load(Ordering::Relaxed) {
        // a replay looks these up the moment it sees the click
        in_front();
        cursor();
    }
    note(Entry::Key(vk, down));
    down
}

pub fn cursor() -> Option<(i32, i32)> {
    if let Some(at) = stage(|s| s.cursor) {
        return Some(at);
    }
    let mut pt = windows::Win32::Foundation::POINT::default();
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt) }.ok()?;
    note(Entry::Cursor(pt.x, pt.y));
    Some((pt.x, pt.y))
}

/// Pixels of the recorded game window.
pub fn pixels(rect: Rect) -> Option<Vec<u8>> {
    stage(|s| s.canvas.read(rect))
}

/// Recorded rectangles of our own windows, in desktop pixels.
pub fn own_windows() -> Option<Vec<(f32, f32, f32, f32)>> {
    stage(|s| s.own.iter().map(|r| (r[0], r[1], r[2], r[3])).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tape::{Reader, Record};
    use serde_json::json;

    #[test]
    fn a_match_is_recorded_from_champion_select_to_the_end() {
        // the data folder is process-wide: record in a child
        if std::env::var_os("MAYHEM_RECORD_TEST").is_none() {
            let me = std::env::current_exe().unwrap();
            let name = "world::tests::a_match_is_recorded_from_champion_select_to_the_end";
            let ok = std::process::Command::new(me).args([name, "--exact"]).env("MAYHEM_RECORD_TEST", "1").output().unwrap();
            assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stdout));
            return;
        }
        let home = std::env::temp_dir().join(format!("mayhem-record-test-{}", std::process::id()));
        crate::config::OTHER_DIR.set(home.clone()).unwrap();
        std::fs::create_dir_all(dir()).unwrap();
        std::fs::write(home.join("config.json"), "{}").unwrap();
        std::fs::write(dir().join("1.part"), "cut short").unwrap();
        for i in 10..10 + MAX_RECORDINGS {
            std::fs::write(dir().join(format!("{i}.rec")), "old").unwrap();
        }

        note(Entry::Phase("ChampSelect".into()));
        begin(false);
        assert!(!RECORDING.load(Ordering::Relaxed), "off unless asked for");
        ENABLED.store(true, Ordering::Relaxed);
        note(Entry::Phase("Lobby".into()));
        note(Entry::Phase("ChampSelect".into()));
        got("/lol-gameflow/v1/session", Some(&json!({"gameData": {"gameId": 3, "queue": {"id": 2400}}})));
        got("/lol-chat/v1/me", Some(&json!({"name": "Ann"})));
        begin(true);
        begin(true); // already running
        note(Entry::Key(9, true));
        note(Entry::Key(9, true));
        note(Entry::Live(Some(json!({"activePlayer": {"riotId": "Ann#1"}, "allPlayers": []}))));
        picture((0, 0, 20, 20), &[7; 1600], 0);
        did("cards", "none", None);
        note(Entry::Phase("EndOfGame".into()));
        finish();
        did("cards", "late", None);

        let done = (0..200).find_map(|_| {
            std::thread::sleep(Duration::from_millis(25));
            recordings().into_iter().find(|p| p.metadata().is_ok_and(|m| m.len() > 100)).filter(|_| recordings().len() == MAX_RECORDINGS)
        });
        let reader = Reader::open(&done.unwrap()).unwrap();
        assert!(reader.header.flipped);
        let (mut entries, mut other) = (vec![], vec![]);
        for (_, r) in reader {
            match r {
                Record::Entry(e) => entries.push(e),
                Record::File(n, _) => other.push(n),
                Record::Picture(r, px) => other.push(format!("{r:?} {}", px[0])),
            }
        }
        assert_eq!(other, ["config.json", "(0, 0, 20, 20) 7"]);
        assert_eq!(
            entries,
            [
                Entry::Connected,
                Entry::Phase("ChampSelect".into()),
                Entry::Got("/lol-gameflow/v1/session".into(), Some(json!({"gameData": {"gameId": 3, "queue": {"id": 2400}}, "mode": null}))),
                Entry::Key(9, true),
                Entry::Live(Some(json!({"activePlayer": {"riotId": "Player 1#0"}, "allPlayers": []}))),
                Entry::Did { kind: "cards".into(), text: "none".into(), value: None },
                Entry::Phase("EndOfGame".into()),
            ]
        );
        std::fs::remove_dir_all(home).unwrap();
    }
}
