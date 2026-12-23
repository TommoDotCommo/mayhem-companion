//! `--replay <file.rec>`: run the real engine and scanner over a recorded match and compare what
//! they decide with what the app decided at the time. Nothing real is touched: it works in a
//! folder of its own, and client requests are answered from the recording.
use crate::clock::{self, ENGINE, FEEDER, SCANNER};
use crate::config::{Config, OTHER_DIR};
use crate::engine::{Engine, Msg};
use crate::lcu::{Lcu, LcuEvent};
use crate::overlay::OverlayHandle;
use crate::state::{self, ScanCtl, Shared, UiCmd};
use crate::tape::{self, Canvas, Change, Did, Entry, Reader, Record};
use crate::world::{self, Stage};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::time::Duration;

/// The recorded settings, minus anything that reaches outside the replay.
fn tame(bytes: &[u8], league: &Path) -> Vec<u8> {
    let mut c: Config = serde_json::from_slice(bytes).unwrap_or_default();
    c.league_dir = league.display().to_string();
    c.record_games = false;
    c.save_diagnostics = false;
    c.open_companion_in_champ_select = false;
    c.dashboard = false;
    c.auto_update_app = false;
    c.auto_update_data = false;
    c.battery_saver = false;
    serde_json::to_vec_pretty(&c).unwrap_or_default()
}

fn stamp(ms: u32) -> String {
    format!("{}:{:02}", ms / 60000, ms / 1000 % 60)
}

/// Returns the report and whether every decision matched.
pub fn run(path: &Path) -> Result<(String, bool), String> {
    let real = std::time::Instant::now();
    // the clock waits for every thread, so one that's gone would leave the rest waiting forever
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |why| {
        log::error!("{why}");
        usual(why);
        std::process::exit(2);
    }));
    // first pass: files, replies and decisions
    let mut reader = Reader::open(path)?;
    reader.skip_pictures = true;
    let header = reader.header.clone();
    let home = std::env::temp_dir().join(format!("mayhem-replay-{}", std::process::id()));
    let league = home.join("league");
    let write = |name: &str, bytes: &[u8]| -> Result<(), String> {
        let to = home.join(name);
        std::fs::create_dir_all(to.parent().unwrap_or(&home)).and_then(|_| std::fs::write(&to, bytes)).map_err(|e| format!("{}: {e}", to.display()))
    };
    let mut seen = std::collections::HashSet::new();
    let mut replies: HashMap<String, Vec<_>> = HashMap::new();
    let mut recorded = vec![];
    let mut length = 0;
    for (ms, record) in reader {
        length = ms;
        match record {
            Record::File(name, bytes) if tape::safe_name(&name) => {
                if seen.insert(name.clone()) {
                    write(&name, &if name == "config.json" { tame(&bytes, &league) } else { bytes })?;
                }
            }
            Record::Entry(Entry::Got(path, body)) => replies.entry(path).or_default().push((ms, body)),
            Record::Entry(Entry::Did { kind, text, value }) => recorded.push((ms, kind, text, value)),
            _ => {}
        }
    }
    if !seen.contains("config.json") {
        write("config.json", &tame(b"{}", &league))?;
    }
    write("league/Config/game.cfg", format!("FlipMiniMap={}\n", header.flipped as u8).as_bytes())?;
    let _ = OTHER_DIR.set(home.clone());
    crate::logger::init("rpl");
    log::info!("replaying {} (recorded with {})", path.display(), header.version);

    let cfg = Config::load();
    let _ = world::STAGE.set(Mutex::new(Stage {
        started: header.started,
        view: None,
        front: false,
        keys: Default::default(),
        cursor: (0, 0),
        own: vec![],
        live: None,
        canvas: Canvas::new(header.screen),
        replies,
        did: vec![],
    }));
    clock::simulate(header.started, 0.);
    let data = crate::data::Data::new("http://replay.invalid", 1e6);
    let shared = Arc::new(RwLock::new(Shared::default()));
    let scan = Arc::new(Mutex::new(ScanCtl { max_round: 1, ..Default::default() }));
    let relics: state::RelicRef = Default::default();
    let overlay = OverlayHandle::silent();
    if cfg.scan_cards {
        crate::scan::spawn(cfg.clone(), scan.clone(), shared.clone(), relics.clone(), overlay.clone());
    } else {
        std::thread::spawn(|| {
            clock::sit(SCANNER);
            clock::leave();
        });
    }
    let (tx, rx) = mpsc::channel();
    let engine = Engine::new(cfg.clone(), data, shared.clone(), scan, relics.clone(), overlay);
    std::thread::spawn(move || {
        clock::sit(ENGINE);
        engine.run(rx);
        clock::leave();
    });

    // second pass: play it
    clock::sit(FEEDER);
    let stage = || world::STAGE.get().unwrap().lock().unwrap();
    let tell = |m: Msg| {
        let _ = tx.send(m);
        clock::poke(ENGINE);
    };
    for (ms, record) in Reader::open(path)? {
        let due = Duration::from_millis(ms as u64);
        let now = Duration::from_secs_f64((clock::unix() - header.started).max(0.));
        if due > now {
            clock::sleep(due - now);
        }
        match record {
            Record::Picture(rect, px) => stage().canvas.draw(rect, &px),
            // only settings are ever recorded twice
            Record::File(name, bytes) if name == "config.json" && ms > 0 => write(&name, &tame(&bytes, &league))?,
            Record::File(..) => {}
            Record::Entry(e) => match e {
                Entry::Connected => tell(Msg::Lcu(LcuEvent::Connected(Lcu::default()))),
                Entry::Disconnected => tell(Msg::Lcu(LcuEvent::Disconnected)),
                Entry::Phase(p) => tell(Msg::Lcu(LcuEvent::Phase(p))),
                Entry::Session(s) => tell(Msg::Lcu(LcuEvent::Session(s))),
                Entry::Ui(v) => match serde_json::from_value(v) {
                    Ok(UiCmd::CheckUpdates | UiCmd::RefreshData | UiCmd::SyncHistory) | Err(_) => {}
                    Ok(cmd) => tell(Msg::Ui(cmd)),
                },
                Entry::MarkRelic(i) if i < 4 => relics.lock().unwrap().mark(i, cfg.relic_beam_delay, cfg.relic_respawn),
                Entry::Live(v) => stage().live = v.map(|v| (clock::unix(), v)),
                Entry::View(v) => {
                    let view = v.map(|[x, y, width, height, dpi]| crate::capture::View { x, y, width, height, dpi: dpi as u32 });
                    let mut s = stage();
                    if let Some(size) = view.map(|v| (v.width, v.height)).filter(|size| *size != s.canvas.size) {
                        s.canvas = Canvas::new(size);
                    }
                    s.view = view;
                }
                Entry::Front(f) => stage().front = f,
                Entry::Key(vk, true) => drop(stage().keys.insert(vk)),
                Entry::Key(vk, false) => drop(stage().keys.remove(&vk)),
                Entry::Cursor(x, y) => stage().cursor = (x, y),
                Entry::Own(r) => stage().own = r,
                Entry::MarkRelic(_) | Entry::Got(..) | Entry::Did { .. } => {}
            },
        }
    }
    clock::sleep(Duration::from_secs(3)); // let the last decisions through
    let replayed = std::mem::take(&mut stage().did);

    let plain = |all: &[(u32, String, String, Option<f64>)]| -> Vec<Did> {
        all.iter().filter(|d| d.3.is_none()).map(|d| (d.0, d.1.clone(), d.2.clone())).collect()
    };
    let (same, changes) = tape::compare(&plain(&recorded), &plain(&replayed), 3000);
    let mut out = format!(
        "{}\nRecorded with {}, replayed with {}: {} of play in {:.1} s\n{same} decisions the same, {} different\n",
        path.display(),
        header.version,
        env!("CARGO_PKG_VERSION"),
        stamp(length),
        real.elapsed().as_secs_f64(),
        changes.len()
    );
    for (name, all) in [("then", &recorded), ("now", &replayed)] {
        let off: Vec<f64> = all.iter().filter_map(|d| d.3).map(f64::abs).collect();
        if !off.is_empty() {
            let mean = off.iter().sum::<f64>() / off.len() as f64;
            let worst = off.iter().copied().fold(0., f64::max);
            let close = off.iter().filter(|v| **v <= 2.).count();
            out += &format!("Relic timers {name}: {close} of {} scoreboard checks within 2 s, {mean:.1} s off on average, {worst:.1} s at worst\n", off.len());
        }
    }
    for c in &changes {
        out += &match c {
            Change::Missing((t, k, s)) => format!("{:>6}  {k}: no longer \"{s}\"\n", stamp(*t)),
            Change::New((t, k, s)) => format!("{:>6}  {k}: new \"{s}\"\n", stamp(*t)),
            Change::Differs((t, k, s), n) => format!("{:>6}  {k}: \"{s}\"\n        now \"{n}\"\n", stamp(*t)),
        };
    }
    if std::env::var_os("ARAM_DEBUG").is_some() {
        out += "\nEverything the replay decided:\n";
        for (t, k, s, v) in &replayed {
            out += &format!("{:>6}  {k}: {s}{}\n", stamp(*t), v.map(|v| format!(" ({v:+.1})")).unwrap_or_default());
        }
    } else {
        let _ = std::fs::remove_dir_all(&home); // the log stays open on Windows; the rest goes
    }
    Ok((out, changes.is_empty()))
}
