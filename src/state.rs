//! State shared between the engine, the card scanner, the overlay and the companion UI.

use crate::config::Config;
use crate::model::{AugRating, BuildProfile, Meta, Tier};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// One detected augment card, rated for the current champion / round / build.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Badge {
    #[serde(default)]
    pub note: String,
    pub aug_id: u32,
    pub name: String,
    /// Screen rectangle of the card title (physical pixels).
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub tier: Tier,
    #[serde(with = "nan_as_null")]
    pub wr: f64,
    #[serde(with = "nan_as_null")]
    pub delta: f64,
    pub round: Option<u32>,
    pub global: bool,
    /// Place among every augment of the same rarity for this champion and round
    /// (1 = highest win rate), and how many there are.
    pub rank: Option<(u32, u32)>,
    /// What the augment gives ("AP", "Cooldown"). It says nothing about how good it is.
    #[serde(default)]
    pub kinds: Vec<String>,
    #[serde(default)]
    pub verdict: Option<crate::draft::Verdict>,
    /// The build it's rated for, by name. Empty: all of them together.
    #[serde(default)]
    pub build: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ScanMode {
    #[default]
    Off,
    /// Alive: picks are unlikely, check every few seconds.
    Slow,
    /// Game start / dead: picks happen now.
    Fast,
}

/// What the card scanner needs; written by the engine, read every scan.
#[derive(Default)]
pub struct ScanCtl {
    pub mode: ScanMode,
    pub worker: Option<std::thread::Thread>,
    pub meta: Option<Arc<Meta>>,
    pub ratings: Arc<HashMap<u32, AugRating>>,
    /// Augment rounds unlocked by level.
    pub max_round: u32,
    /// Card screens seen and closed this game (= picks made). The scanner increments it.
    pub journal: crate::advisor::Journal,
    pub review_path: Option<std::path::PathBuf>,
    pub owned: Vec<u32>,
    pub champion: u32,
    pub enemy: crate::advisor::Opposition,
    pub goal: Vec<u32>,
    pub stars: HashMap<u32, u8>,
    /// Results for each of the champion's builds, and the one being played.
    pub kit: Option<Arc<crate::builds::Builds>>,
    pub playing: Option<crate::builds::Playing>,
    /// What the items add up to, for stat shards.
    pub build: BuildProfile,
    pub error: Option<String>,
    pub rescan: bool,
    pub settings: Option<crate::config::Config>,
    /// What the cards are written in, when it isn't English.
    pub lang: Option<&'static crate::lang::Lang>,
    /// The language asked for last: names that arrive late may be for another one.
    pub wanted: Option<&'static str>,
    pub names: Arc<crate::lang::Names>,
}

fn picks_file() -> std::path::PathBuf {
    crate::config::data_dir().join("picks.json")
}

impl ScanCtl {
    pub fn set_mode(&mut self, mode: ScanMode) {
        if self.mode != mode {
            self.mode = mode;
            self.wake();
        }
    }

    pub fn wake(&self) {
        if let Some(worker) = &self.worker {
            worker.unpark();
            crate::clock::poke(crate::clock::SCANNER);
        }
    }

    /// What each card is worth now: some do more, or less, with one you already have.
    pub fn rated(&self) -> Arc<HashMap<u32, AugRating>> {
        let Some(kit) = &self.kit else { return self.ratings.clone() };
        let taken: Vec<_> = self.journal.picked().collect();
        let cutoffs = self.settings.as_ref().map_or_else(|| Config::default().tier_cutoffs, |c| c.tier_cutoffs);
        kit.with(&self.ratings, &taken, &cutoffs)
    }

    pub fn save_picks(&self) {
        if self.journal.start <= 0. {
            return;
        }
        let Ok(bytes) = serde_json::to_vec(&self.journal) else { return };
        for path in std::iter::once(picks_file()).chain(self.review_path.clone()) {
            let tmp = path.with_extension("tmp");
            if let Err(e) = std::fs::write(&tmp, &bytes).and_then(|_| std::fs::rename(tmp, path)) {
                log::warn!("saving offer history: {e}");
            }
        }
    }
}

pub fn load_picks(start: f64) -> Option<crate::advisor::Journal> {
    let journal: crate::advisor::Journal = serde_json::from_slice(&std::fs::read(picks_file()).ok()?).ok()?;
    ((journal.start - start).abs() < 30.).then_some(journal)
}

fn relics_file() -> std::path::PathBuf {
    crate::config::data_dir().join("relics.json")
}

pub fn save_relics(game_start: f64, ready_at: [f64; 4], margin: [f64; 4]) {
    if game_start > 0.0 {
        let v = serde_json::json!({ "start": game_start.round(), "ready_at": ready_at, "margin": margin });
        let _ = std::fs::write(relics_file(), v.to_string());
    }
}

/// Saved relic timers, if they belong to the game that started at `game_start`.
pub fn load_relics(game_start: f64) -> Option<([f64; 4], [f64; 4])> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(relics_file()).ok()?).ok()?;
    if (v["start"].as_f64()? - game_start).abs() >= 30.0 {
        return None;
    }
    let four = |key: &str| -> Option<[f64; 4]> {
        v[key].as_array()?.iter().filter_map(|x| x.as_f64()).collect::<Vec<_>>().try_into().ok()
    };
    Some((four("ready_at")?, four("margin").unwrap_or_default()))
}

impl ScanCtl {
    /// The round the next cards belong to. Without knowing what came before: the newest one unlocked.
    pub fn round(&self) -> u32 {
        let next = if self.journal.late && self.journal.picks == 0 { 4 } else { self.journal.picks + 1 };
        next.min(self.max_round.max(1)).clamp(1, 4)
    }

    /// What to wait for, in words.
    pub fn next_up(&self, levels: &[u32]) -> String {
        let taken = self.journal.picks;
        match levels.get(taken as usize) {
            _ if self.journal.late && taken == 0 => "Waiting for cards".into(),
            None => "No more augments to come".into(),
            Some(level) if taken >= self.max_round => format!("Augment {} at level {level}", taken + 1),
            Some(_) => format!("Augment {} is next", taken + 1),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ChampSelectState {
    pub my_champ: u32,
    pub bench: Vec<u32>,
    pub teammates: Vec<u32>,
    pub rerolls: Option<u32>,
    pub bench_enabled: bool,
    #[serde(default)]
    pub trades: Vec<Trade>,
}

/// A champion swap with a teammate, as the client reports it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trade {
    pub id: i64,
    pub champ: u32,
    /// AVAILABLE (can ask), SENT, RECEIVED, ...
    pub state: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TradeAct {
    Request,
    Cancel,
    Accept,
    Decline,
}

impl TradeAct {
    pub fn path(self) -> &'static str {
        match self {
            TradeAct::Request => "request",
            TradeAct::Cancel => "cancel",
            TradeAct::Accept => "accept",
            TradeAct::Decline => "decline",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GameState {
    pub champ: Option<u32>,
    pub level: u32,
    pub round: u32,
    #[serde(default)]
    pub next_up: String,
    pub dead: bool,
    pub build: Vec<String>,
    pub build_expected: bool,
    #[serde(default)]
    pub builds: Vec<(u32, Vec<u32>)>,
    #[serde(default)]
    pub advice: Vec<(String, String)>,
    /// The build the cards are rated for.
    #[serde(default)]
    pub playing: Option<crate::builds::Playing>,
}

/// How adding a champion's builds to the in-game shop went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Import {
    pub champ: u32,
    /// The build that opens first, as an index into the champion's clusters.
    pub first: usize,
    pub ok: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Client {
    #[default]
    NotRunning,
    Connected,
}

pub struct Shared {
    pub client: Client,
    pub phase: String,
    /// None = not checked yet / not in a game flow.
    pub mayhem: Option<bool>,
    pub champ_select: Option<ChampSelectState>,
    /// None = nothing added for this champion yet.
    pub import: Option<Import>,
    pub game: Option<GameState>,
    /// The last champion we played or picked (keeps the companion useful after a game).
    pub last_champ: Option<u32>,
    pub status: String,
    pub update_status: String,
    /// The version waiting to be installed, if any.
    pub update_ready: String,
    pub mastery: std::collections::HashMap<u32, u32>,
    pub history_account: String,
    pub history_revision: u64,
    pub history_status: String,
    pub scan_health: ScanHealth,
    pub cards: Vec<Badge>,
    pub squad: crate::squad::Squad,
    pub matchup: Option<crate::matchup::Matchup>,
    pub board: Option<crate::board::Board>,
    /// Where the page for OBS is, or why it isn't there.
    pub stream: Result<String, String>,
    /// Engine asks the UI to jump to the champ select tab.
    pub show_champ_select: bool,
    pub demo: bool,
}

impl Default for Shared {
    fn default() -> Self {
        Shared {
            client: Client::default(),
            phase: String::new(),
            mayhem: None,
            champ_select: None,
            import: None,
            game: None,
            last_champ: None,
            status: String::new(),
            update_status: String::new(),
            update_ready: String::new(),
            mastery: Default::default(),
            history_account: String::new(),
            history_revision: 0,
            history_status: String::new(),
            scan_health: Default::default(),
            cards: vec![],
            squad: Default::default(),
            matchup: None,
            board: None,
            stream: Ok(String::new()),
            show_champ_select: false,
            demo: false,
        }
    }
}

pub type SharedRef = Arc<RwLock<Shared>>;

/// Lets background threads poke the companion window to repaint.
pub static EGUI_CTX: OnceLock<egui::Context> = OnceLock::new();

/// State changed: repaint the companion (in its process) / push a snapshot (in the service).
pub fn repaint() {
    if let Some(ctx) = EGUI_CTX.get() {
        ctx.request_repaint();
    }
    crate::ipc::notify();
}

/// Commands from the companion UI to the engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum UiCmd {
    Sleep { until_next: bool },
    Resume,
    Rescan,
    Correct { start: f64, index: usize, id: u32 },
    ReloadSettings,
    CheckUpdates,
    InstallUpdate,
    RefreshData,
    SyncHistory,
    ImportBuild { champ: u32, cluster: usize },
    /// Rate cards for this build (`Build::key`); empty = work it out from here on.
    PickBuild(String),
    SwapBench(u32),
    Trade { id: i64, act: TradeAct },
    Reroll,
}

pub type ScanRef = Arc<Mutex<ScanCtl>>;

/// Heal relic timers, in scoreboard order: blue inner, blue outer, red outer, red inner.
/// Times are game-clock seconds; `game_time` + `at` let anyone extrapolate "now".
#[derive(Clone, Copy, Debug, Default)]
pub struct RelicClock {
    pub active: bool,
    pub ready_at: [f64; 4],
    /// How far off each time could be, in seconds.
    pub margin: [f64; 4],
    pub game_time: f64,
    pub at: Option<std::time::Instant>,
    pub my_side_blue: Option<bool>,
    /// When a slot was last marked by hotkey (for press-again-to-undo).
    pub marked: [Option<std::time::Instant>; 4],
    pub before_mark: [(f64, f64); 4],
    /// Minimap map area on screen (x, y, size in physical px), found by the scanner.
    pub minimap: Option<(f32, f32, f32)>,
}

impl RelicClock {
    pub fn now(&self) -> f64 {
        self.game_time + self.at.map(|a| crate::clock::since(a).as_secs_f64()).unwrap_or(0.0)
    }

    pub fn start(&mut self, first_outer: f64, first_inner: f64) {
        *self = RelicClock { active: true, ready_at: [first_inner, first_outer, first_outer, first_inner], margin: [0.0; 4], ..*self };
        self.marked = [None; 4];
    }

    /// The player says relic `i` was just taken; again within 3 s undoes it.
    pub fn mark(&mut self, i: usize, delay: f64, respawn: f64) {
        if self.marked[i].is_some_and(|t| crate::clock::since(t).as_secs_f64() < 3.0) {
            (self.ready_at[i], self.margin[i]) = self.before_mark[i];
            self.marked[i] = None;
            log::info!("relic {i}: mark undone");
        } else {
            self.before_mark[i] = (self.ready_at[i], self.margin[i]);
            self.ready_at[i] = self.now() + delay + respawn;
            self.margin[i] = 1.0;
            self.marked[i] = Some(crate::clock::now());
            log::info!("relic {i}: taken (hotkey)");
        }
    }
}

pub type RelicRef = Arc<Mutex<RelicClock>>;

/// Relic centres on the Howling Abyss minimap (fraction of the map area), scoreboard order:
/// blue inner, blue outer, red outer, red inner. Measured in game.
pub const RELIC_UV: [(f32, f32); 4] = [(0.3748, 0.6895), (0.4627, 0.5925), (0.5912, 0.4659), (0.6941, 0.3818)];

/// 1 -> "1st", 22 -> "22nd", 13 -> "13th".
pub fn ordinal(n: u32) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// Rank colour: top 10% green, bottom 10% red, otherwise neutral.
pub fn rank_band(rank: u32, of: u32) -> i8 {
    let p = if of > 1 { (rank - 1) as f64 / (of - 1) as f64 } else { 0.0 };
    if p <= 0.1 {
        1
    } else if p >= 0.9 {
        -1
    } else {
        0
    }
}

/// JSON has no NaN ("no data"): send it as null.
mod nan_as_null {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
        if v.is_finite() {
            s.serialize_f64(*v)
        } else {
            s.serialize_none()
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        Ok(Option::<f64>::deserialize(d)?.unwrap_or(f64::NAN))
    }
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct ScanHealth {
    pub last_ms: u64,
    pub summary: String,
    pub start: f64,
    /// This game's closed offers, for correcting picks.
    #[serde(default)]
    pub offers: Vec<crate::advisor::Offer>,
    /// The language cards are read in, and what's missing for it (empty: nothing).
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub missing: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::advisor::{Journal, Offer};

    #[test]
    fn rounds_are_right_when_the_app_joins_late() {
        let levels = [3, 7, 11, 15];
        let mut c = ScanCtl { max_round: 1, ..Default::default() };
        let take = |c: &mut ScanCtl| c.journal.close(Offer { round: c.round(), choices: vec![(4, "S 1/5".into())], ..Default::default() });
        assert_eq!((c.round(), c.next_up(&levels).as_str()), (1, "Augment 1 is next"));
        take(&mut c);
        assert_eq!(c.next_up(&levels), "Augment 2 at level 7");
        c.max_round = 3; // two offers waiting
        assert_eq!(c.round(), 2);
        take(&mut c);
        assert_eq!((c.round(), c.next_up(&levels).as_str()), (3, "Augment 3 is next"));

        // opened at level 11, with nothing known about the first three
        let mut c = ScanCtl { max_round: 3, journal: Journal { late: true, ..Default::default() }, ..Default::default() };
        assert_eq!((c.round(), c.next_up(&levels).as_str()), (3, "Waiting for cards"));
        take(&mut c);
        assert_eq!((c.round(), c.next_up(&levels).as_str()), (3, "Augment 4 at level 15"));
        assert_eq!((c.journal.reopen().unwrap().round, c.round(), c.journal.picks), (3, 3, 0));
        take(&mut c);
        c.max_round = 4;
        assert_eq!(c.round(), 4);
        take(&mut c);
        assert_eq!(c.next_up(&levels), "No more augments to come");
    }
}
