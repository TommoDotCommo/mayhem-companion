//! The coordinator: League client events, champ select, imports, in-game polling,
//! and feeding the card scanner, overlay and companion UI.

use crate::advisor;
use crate::builds::{Builds, Playing, Why};
use crate::config::Config;
use crate::data::Data;
use crate::lcu::{Lcu, LcuEvent};
use crate::model::*;
use crate::overlay::{Activity, Hud, MatchCard, OverlayCmd, OverlayHandle, PanelCol, PanelContent};
use crate::state::*;
use crate::tape::Entry;
use crate::{clock, world};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

pub enum Msg {
    Lcu(LcuEvent),
    Ui(UiCmd),
    /// A champion's builds have loaded.
    Builds,
}

use crate::item_sets::{make_item_sets, merge_item_sets, remove_tool_files};

pub struct Engine {
    cfg: Config,
    data: Arc<Data>,
    shared: SharedRef,
    scan: ScanRef,
    relics: RelicRef,
    overlay: OverlayHandle,
    lcu: Option<Lcu>,
    phase: String,
    paused: Option<bool>,
    mayhem: Option<bool>,
    /// Champion we imported for in this champ select.
    imported: Option<u32>,
    spells: (u32, u32),
    game_champ: Option<u32>,
    expected_items: Vec<u32>,
    /// To hear about background loads.
    pub me: Option<std::sync::mpsc::Sender<Msg>>,
    /// The core of the build that was imported, and for which champion.
    planned: Option<(u32, Vec<u32>)>,
    /// The build to expect before the first item, once worked out, and how sure that is.
    lean: Option<(Option<(usize, f64)>, Why)>,
    build: Option<BuildProfile>,
    level: u32,
    game_seen: bool,
    /// Pick count restored (or started fresh) for the current game.
    picks_loaded: bool,
    fights: crate::fights::Log,
    fights_file: Option<std::path::PathBuf>,
    squad: Option<crate::squad::Link>,
    /// What the client is set to, e.g. "de_DE".
    locale: String,
    matchup: Option<crate::matchup::Matchup>,
    next_matchup: Instant,
    caller: crate::callouts::Caller,
    voice: Option<crate::voice::Voice>,
    born: Instant,
    /// The next item, once there's gold for it.
    can_buy: Option<String>,
    stream: Option<crate::stream::Server>,
    /// Readings missed in a row while playing.
    missed: u32,
    /// The match is over or its data has stopped: nothing on screen or out loud.
    silent: bool,
    /// Relic timers as last saved to disk (kept across a restart mid-game).
    relics_saved: [f64; 4],
    hide_panel_at: Option<Instant>,
    /// What the overlay was last told: (dead, augment cards up).
    death: (bool, bool),
    next_live: Instant,
    next_history: Instant,
    history_busy: Arc<AtomicBool>,
    history_epoch: Arc<AtomicU64>,
    /// Unix seconds of the last challenge fetch (the response is large, so it's throttled).
    challenges_at: Arc<AtomicU64>,
}

/// Leads the F8 panel and the Live tab.
pub const NEXT_BUY: &str = "Next buy";
/// Who has more in items.
pub const ITEMS: &str = "Items";
/// Starts the title of each friend's line.
pub const PARTY: &str = "Party · ";

/// Measured in a real match: for a minute of loading the clock said 0.02 and there were no events.
fn still_loading(live: &Value) -> bool {
    let started = live["events"]["Events"].as_array().into_iter().flatten().any(|e| e["EventName"] == "GameStart");
    !started && live["gameData"]["gameTime"].as_f64().unwrap_or(0.) < 3.
}

#[test]
fn the_loading_screen_is_not_the_match() {
    let live = |t: f64, events: Value| serde_json::json!({"gameData": {"gameTime": t}, "events": {"Events": events}});
    assert!(still_loading(&live(0.02, serde_json::json!([]))));
    assert!(!still_loading(&live(0.96, serde_json::json!([{"EventName": "GameStart"}]))));
    // opened in the middle of one, should the first event ever be missing
    assert!(!still_loading(&live(420., serde_json::json!([]))));
}

fn u32_of(v: &Value) -> u32 {
    v.as_u64().unwrap_or(0) as u32
}

impl Engine {
    pub fn new(cfg: Config, data: Arc<Data>, shared: SharedRef, scan: ScanRef, relics: RelicRef, overlay: OverlayHandle) -> Engine {
        Engine {
            cfg,
            data,
            shared,
            scan,
            relics,
            overlay,
            lcu: None,
            phase: String::new(),
            paused: None,
            mayhem: None,
            imported: None,
            spells: (0, 0),
            game_champ: None,
            expected_items: vec![],
            me: None,
            planned: None,
            lean: None,
            build: None,
            level: 0,
            game_seen: false,
            picks_loaded: false,
            fights: Default::default(),
            fights_file: None,
            squad: None,
            locale: String::new(),
            matchup: None,
            next_matchup: clock::now(),
            caller: Default::default(),
            voice: None,
            born: clock::now(),
            can_buy: None,
            missed: 0,
            silent: false,
            stream: None,
            relics_saved: [0.0; 4],
            hide_panel_at: None,
            death: (false, false),
            next_live: clock::now(),
            next_history: clock::now(),
            history_busy: Arc::new(AtomicBool::new(false)),
            history_epoch: Arc::new(AtomicU64::new(0)),
            challenges_at: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn run(mut self, rx: Receiver<Msg>) {
        self.serve_stream();
        loop {
            let message = if self.in_game() {
                clock::recv(&rx, Some(Duration::from_millis(250)))
            } else if self.can_sync_history() {
                clock::recv(&rx, Some(self.next_history.saturating_duration_since(clock::now())))
            } else {
                clock::recv(&rx, None)
            };
            match message {
                Ok(Msg::Lcu(e)) => self.on_lcu(e),
                Ok(Msg::Ui(c)) => {
                    if matches!(c, UiCmd::ReloadSettings) {
                        world::keep_file("config.json");
                    }
                    world::note(Entry::Ui(serde_json::to_value(&c).unwrap_or_default()));
                    self.on_ui(c)
                }
                Ok(Msg::Builds) => self.show_build(),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if self.can_sync_history() && clock::now() >= self.next_history {
                self.next_history = clock::now() + Duration::from_secs(60);
                self.sync_history(false);
            }
            if self.in_game() && clock::now() >= self.next_live {
                self.next_live = clock::now() + Duration::from_secs(1);
                self.poll_live();
            }
            if self.in_game() {
                self.speak();
            }
            if self.hide_panel_at.is_some_and(|t| clock::now() >= t) {
                self.hide_panel_at = None;
                self.overlay.send(OverlayCmd::PanelVisible(Some(false)));
            }
        }
    }

    /// `force` also refreshes challenge progress now instead of on its slower schedule.
    fn sync_history(&self, force: bool) {
        let Some(lcu) = self.lcu.clone() else { return };
        if self.history_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let busy = self.history_busy.clone();
        let epoch = self.history_epoch.clone();
        let generation = epoch.load(Ordering::SeqCst);
        let shared = self.shared.clone();
        let queues = self.cfg.mayhem_queue_ids.clone();
        let challenges_at = self.challenges_at.clone();
        shared.write().unwrap().history_status = "Importing recent Mayhem matches…".into();
        repaint();
        std::thread::spawn(move || {
            let result = crate::history::sync(
                &crate::config::data_dir().join("history"),
                &queues,
                |path| lcu.get(path).ok_or_else(|| "League match history is unavailable; the app will retry".into()),
                |account| {
                    if epoch.load(Ordering::SeqCst) == generation {
                        let mut s = shared.write().unwrap();
                        if s.history_account != account {
                            s.mastery.clear();
                            s.history_account = account.into();
                            s.history_revision += 1;
                        }
                        drop(s);
                        repaint();
                    }
                },
            );
            // Challenge progress: after a new game, on request, or every 10 minutes.
            let mut challenges_changed = false;
            if let Ok(result) = &result {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
                let dir = crate::config::data_dir().join("history");
                if result.added > 0 || force || shared.read().unwrap().mastery.is_empty() {
                    if let Some(Value::Array(rows)) = lcu.get("/lol-champion-mastery/v1/local-player/champion-mastery") {
                        let levels = rows
                            .iter()
                            .filter_map(|r| {
                                let id = u32_of(&r["championId"]);
                                (id > 0).then(|| (id, u32_of(&r["championLevel"])))
                            })
                            .collect();
                        let mut state = shared.write().unwrap();
                        if epoch.load(Ordering::SeqCst) == generation && state.history_account == result.account {
                            state.mastery = levels;
                        }
                    }
                }
                let baseline = crate::challenges::load(&dir, &result.account);
                let missing = baseline.is_none();
                if force || missing || result.added > 0 || now.as_secs().saturating_sub(challenges_at.load(Ordering::SeqCst)) >= 600 {
                    match crate::challenges::sync(
                        &dir,
                        &result.account,
                        |path| lcu.get(path).ok_or_else(|| "League challenges are unavailable".into()),
                        now.as_millis() as u64,
                    ) {
                        Ok(_) => {
                            if result.added == 1 {
                                if let (Some(old), Some(new), Ok(mut history)) =
                                    (baseline, crate::challenges::load(&dir, &result.account), crate::history::load(&dir, &result.account))
                                {
                                    // Do not assign a multi-game backfill to an individual game.
                                    if let Some(g) = history.first_mut().filter(|g| {
                                        Some(g.game_id) == result.added_id
                                            && old.fetched_ms > 0
                                            && old.fetched_ms <= g.created_ms
                                            && g.created_ms - old.fetched_ms <= 3_600_000
                                            && new.fetched_ms.saturating_sub(g.created_ms) < 7_200_000
                                    }) {
                                        g.challenge_gains = crate::challenges::gains(&old, &new);
                                        if let Err(e) = crate::history::save(&dir, &result.account, &history) {
                                            log::warn!("challenge history: {e}");
                                        }
                                    }
                                }
                            }
                            challenges_at.store(now.as_secs(), Ordering::SeqCst);
                            // Reload in the companion even when nothing moved, so "updated" stays current.
                            challenges_changed = true;
                        }
                        Err(e) => log::warn!("challenges: {e}"),
                    }
                }
            }
            if epoch.load(Ordering::SeqCst) == generation {
                let mut s = shared.write().unwrap();
                if challenges_changed {
                    s.history_revision += 1;
                }
                match result {
                    Ok(result) => {
                        if s.history_account != result.account || result.added > 0 {
                            s.history_revision += 1;
                        }
                        s.history_account = result.account;
                        s.history_status =
                            format!("{} saved matches · {} imported · {} awaiting details", result.games, result.added, result.unavailable);
                    }
                    Err(e) => s.history_status = format!("History sync: {e}"),
                }
            }
            busy.store(false, Ordering::SeqCst);
            repaint();
        });
    }

    fn can_sync_history(&self) -> bool {
        self.paused.is_none()
            && !clock::simulated()
            && self.lcu.is_some()
            && !matches!(self.phase.as_str(), "ChampSelect" | "GameStart" | "InProgress" | "Reconnect")
    }

    fn in_game(&self) -> bool {
        self.mayhem == Some(true) && matches!(self.phase.as_str(), "InProgress" | "Reconnect")
    }

    fn status(&self, text: impl Into<String>) {
        let text = text.into();
        log::info!("status: {text}");
        self.shared.write().unwrap().status = text;
        repaint();
    }

    // ------------------------------------------------------------------ client events

    fn on_lcu(&mut self, e: LcuEvent) {
        world::note(match &e {
            LcuEvent::Connected(_) => Entry::Connected,
            LcuEvent::Disconnected => Entry::Disconnected,
            LcuEvent::Phase(p) => Entry::Phase(p.clone()),
            LcuEvent::Session(s) => {
                Entry::Session(s.as_ref().and_then(|s| Some(crate::tape::reply("/lol-champ-select/v1/session", s)?.1)))
            }
        });
        match e {
            LcuEvent::Connected(l) => {
                self.history_epoch.fetch_add(1, Ordering::SeqCst);
                self.next_history = clock::now();
                self.lcu = Some(l);
                if self.paused.is_none() {
                    self.overlay.send(OverlayCmd::Activity(Activity::Lobby));
                }
                self.shared.write().unwrap().client = Client::Connected;
                repaint();
            }
            LcuEvent::Disconnected => {
                self.history_epoch.fetch_add(1, Ordering::SeqCst);
                self.lcu = None;
                self.imported = None;
                self.phase.clear();
                self.mayhem = None;
                self.reset_game();
                let mut s = self.shared.write().unwrap();
                s.history_account.clear();
                s.mastery.clear();
                s.client = Client::NotRunning;
                s.phase.clear();
                s.mayhem = None;
                s.champ_select = None;
                drop(s);
                repaint();
            }
            LcuEvent::Phase(p) => self.on_phase(p),
            LcuEvent::Session(s) => self.on_session(s),
        }
    }

    fn check_mayhem(&mut self) {
        let Some(lcu) = &self.lcu else { return };
        let Some(session) = lcu.get("/lol-gameflow/v1/session") else { return };
        let queue = &session["gameData"]["queue"];
        let Some(id) = queue["id"].as_i64() else { return };
        let mode = queue["gameMode"].as_str().unwrap_or("");
        // custom games have queue -1: the mode ("KIWI") shows up elsewhere in the session
        let is = self.cfg.mayhem_queue_ids.contains(&id) || session.to_string().to_ascii_uppercase().contains("\"KIWI\"");
        log::info!("queue {id} ({mode}) mayhem={is}");
        self.mayhem = Some(is);
        if is {
            world::begin(crate::scan::minimap_flipped(&self.cfg.league_dir));
            let locale = lcu.get("/riotclient/region-locale").and_then(|v| Some(v["locale"].as_str()?.to_string()));
            self.locale = locale.unwrap_or_default();
            self.overlay.send(OverlayCmd::Activity(Activity::Mayhem));
        }
        self.shared.write().unwrap().mayhem = Some(is);
        if !is {
            self.status("Not an ARAM Mayhem game: standing by");
        }
    }

    fn on_phase(&mut self, p: String) {
        if p == self.phase {
            return;
        }
        log::info!("phase {} -> {p}", self.phase);
        let new_game = !matches!(self.phase.as_str(), "ChampSelect" | "GameStart" | "InProgress" | "Reconnect")
            && matches!(p.as_str(), "ChampSelect" | "GameStart" | "InProgress" | "Reconnect");
        self.phase = p.clone();
        if let Some(until_next) = self.paused {
            self.shared.write().unwrap().phase = p.clone();
            if !until_next || !new_game {
                return;
            }
            self.paused = None;
            crate::runtime::PAUSED.store(false, Ordering::Relaxed);
            self.overlay.send(OverlayCmd::Activity(Activity::Lobby));
            self.status("Resumed");
        }
        if matches!(p.as_str(), "EndOfGame" | "PreEndOfGame" | "WaitingForStats") {
            self.next_history = clock::now();
        }
        self.shared.write().unwrap().phase = p.clone();
        self.serve_stream(); // in case its port was busy
        match p.as_str() {
            "ChampSelect" | "GameStart" | "InProgress" | "Reconnect" => {
                if self.mayhem.is_none() {
                    self.check_mayhem();
                }
            }
            _ => {
                self.reset_game();
                self.mayhem = None;
                self.imported = None;
                let mut s = self.shared.write().unwrap();
                s.mayhem = None;
                s.champ_select = None;
            }
        }
        if self.mayhem == Some(true) {
            self.join_squad();
            if matches!(p.as_str(), "GameStart" | "InProgress" | "Reconnect") {
                self.next_matchup = clock::now();
                self.find_matchup();
            }
            match p.as_str() {
                "ChampSelect" => {
                    self.shared.write().unwrap().show_champ_select = true;
                    if self.cfg.open_companion_in_champ_select {
                        crate::overlay::ensure_companion();
                    }
                    crate::ipc::send(&crate::ipc::ToCompanion::ShowChampSelect);
                    if let Some(s) = self.lcu.as_ref().and_then(|l| l.get("/lol-champ-select/v1/session")) {
                        self.on_session(Some(s));
                    }
                }
                "InProgress" | "Reconnect" => {
                    self.overlay.send(OverlayCmd::FollowGame);
                    self.shared.write().unwrap().champ_select = None;
                    self.overlay.send(OverlayCmd::PanelVisible(Some(false)));
                    if self.cfg.dashboard {
                        crate::overlay::ensure_companion();
                        crate::ipc::send(&crate::ipc::ToCompanion::ShowChampSelect);
                    } else if self.cfg.close_companion_in_game {
                        crate::ipc::send(&crate::ipc::ToCompanion::Close); // free its GPU memory
                    }
                    self.next_live = clock::now();
                }
                _ => {}
            }
        }
        repaint();
    }

    fn rerolls(&self) -> Option<u32> {
        let v = self.lcu.as_ref()?.get("/lol-summoner/v1/current-summoner/rerollPoints")?;
        v["numberOfRolls"].as_u64().map(|n| n as u32)
    }

    fn on_session(&mut self, session: Option<Value>) {
        if self.paused.is_some() {
            return;
        }
        if self.phase == "ChampSelect" && self.mayhem.is_none() {
            self.check_mayhem();
        }
        if self.mayhem != Some(true) {
            return;
        }
        let Some(s) = session else { return };
        let cell = s["localPlayerCellId"].as_i64().unwrap_or(-1);
        let team = s["myTeam"].as_array().cloned().unwrap_or_default();
        let me = team.iter().find(|p| p["cellId"].as_i64() == Some(cell));
        let my_champ = me.map(|p| u32_of(&p["championId"])).unwrap_or(0);
        self.spells = me.map(|p| (u32_of(&p["spell1Id"]), u32_of(&p["spell2Id"]))).unwrap_or((0, 0));
        let bench: Vec<u32> = s["benchChampions"]
            .as_array()
            .map(|b| b.iter().map(|c| if c.is_object() { u32_of(&c["championId"]) } else { u32_of(c) }).filter(|c| *c > 0).collect())
            .unwrap_or_default();
        let teammates: Vec<u32> =
            team.iter().filter(|p| p["cellId"].as_i64() != Some(cell)).map(|p| u32_of(&p["championId"])).filter(|c| *c > 0).collect();
        // swaps with teammates; the client has used both names for this list
        let trades: Vec<Trade> = ["trades", "championSwaps"]
            .iter()
            .filter_map(|key| s[*key].as_array())
            .flatten()
            .filter_map(|t| {
                let other = team.iter().find(|p| p["cellId"] == t["cellId"] && p["cellId"].as_i64() != Some(cell))?;
                let champ = u32_of(&other["championId"]);
                (champ > 0).then_some(Trade { id: t["id"].as_i64()?, champ, state: t["state"].as_str()?.to_string() })
            })
            .collect();
        let asked = |list: &[Trade]| list.iter().filter(|t| t.state == "RECEIVED").map(|t| t.id).collect::<Vec<_>>();
        let known = self.shared.read().unwrap().champ_select.as_ref().map(|c| asked(&c.trades)).unwrap_or_default();
        if asked(&trades).iter().any(|id| !known.contains(id)) {
            crate::ipc::send(&crate::ipc::ToCompanion::ShowChampSelect);
        }
        let champ_changed = my_champ > 0 && self.imported != Some(my_champ);
        let rerolls = if champ_changed || self.shared.read().unwrap().champ_select.is_none() {
            self.rerolls()
        } else {
            self.shared.read().unwrap().champ_select.as_ref().and_then(|c| c.rerolls)
        };
        {
            let mut sh = self.shared.write().unwrap();
            sh.champ_select =
                Some(ChampSelectState { my_champ, bench, teammates, rerolls, bench_enabled: s["benchEnabled"].as_bool().unwrap_or(true), trades });
            if my_champ > 0 {
                sh.last_champ = Some(my_champ);
            }
            if champ_changed {
                sh.import = None;
            }
        }
        repaint();
        if champ_changed {
            self.imported = Some(my_champ);
            self.on_my_champ(my_champ, true, None);
        }
    }

    /// Load a champion's data, hand it to the scanner/overlay, and import the build.
    fn on_my_champ(&mut self, cid: u32, import: bool, prefer_cluster: Option<usize>) {
        let (meta, detail) = match (self.data.meta(), self.data.champ(cid)) {
            (Ok(m), Ok(d)) => (m, d),
            (Err(e), _) | (_, Err(e)) => {
                if import {
                    self.shared.write().unwrap().import = Some(Import { champ: cid, first: prefer_cluster.unwrap_or(0), ok: false });
                }
                self.status(format!("Couldn't load data: {e}"));
                return;
            }
        };
        let _ = self.data.items();
        self.load_card_names();
        for name in ["tier-list.json".into(), crate::data::PRIORS.into(), format!("champions_{cid}.json"), format!("ddragon-items-{}.json", meta.ddv)] {
            world::keep_file(&format!("cache/{name}"));
        }
        let ratings = Arc::new(champ_ratings(&meta, &detail, cid, &self.cfg));
        self.expected_items = detail.clusters.groups.first().map(|g| g.core.iter().map(|i| i.id).collect()).unwrap_or_default();
        if let Some(g) = prefer_cluster.and_then(|i| detail.clusters.groups.get(i)) {
            self.planned = Some((cid, g.core.iter().map(|i| i.id).collect()));
        }
        self.lean = None;
        {
            let mut c = self.scan.lock().unwrap();
            (c.kit, c.playing) = (None, None);
            c.meta = Some(meta.clone());
            c.champion = cid;
            c.ratings = ratings;
            c.stars = self.cfg.augment_stars.clone();
            c.goal = self.cfg.augment_goal.clone();
        }
        self.load_builds(cid);
        self.follow_build(&[]);
        self.overlay.send(OverlayCmd::Panel(Some(self.panel(&meta, &detail, cid))));
        if import {
            self.import(&meta, &detail, cid, prefer_cluster);
        }
    }

    /// Results for each of a champion's builds: at once in a replay, else in the background.
    fn load_builds(&self, cid: u32) {
        if !self.cfg.aramkit {
            return;
        }
        let keep = move || {
            for name in [crate::data::VERSIONS.into(), crate::data::builds_file(cid)] {
                world::keep_file(&format!("cache/{name}"));
            }
        };
        if self.data.builds_cached(cid).is_some() {
            keep();
        } else if clock::simulated() {
            if let Err(e) = self.data.builds(cid) {
                log::info!("builds: {e}");
            }
        } else {
            let load = move |d: &Data| d.builds(cid).map(|_| keep());
            let me = self.me.clone();
            self.data.load_async(format!("builds{cid}"), load, move || {
                me.map(|tx| tx.send(Msg::Builds));
            });
        }
    }

    /// The build to expect before there are items to go by.
    fn expected_build(&self, kit: &Builds, cid: u32) -> (Option<(usize, f64)>, Why) {
        let planned = self.planned.as_ref().filter(|p| p.0 == cid).and_then(|p| kit.guess(&p.1)).filter(|g| g.1 > 0);
        if let Some((at, _)) = planned {
            return (Some((at, 0.9)), Why::Imported);
        }
        if let Some(at) = kit.usual(self.cfg.plans.iter().filter(|p| p.champion == cid).map(|p| p.items.as_slice()), 1) {
            return (Some((at, 0.8)), Why::Preset);
        }
        // the recording gets the answer, not your matches
        let file = "cache/usual-build.json";
        let path = crate::config::data_dir().join(file);
        let usual = if clock::simulated() {
            let saved = std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<(u32, String)>(&b).ok());
            saved.filter(|s| s.0 == cid).and_then(|s| kit.find(&s.1))
        } else {
            let dir = crate::config::data_dir().join("history");
            let games = crate::history::last_account(&dir).and_then(|a| crate::history::load(&dir, &a).ok()).unwrap_or_default();
            let at = kit.usual(games.iter().filter(|g| g.champion == cid).take(10).map(|g| g.items.as_slice()), 2);
            let key = at.map_or("", |i| kit.list[i].key.as_str());
            let _ = std::fs::write(path, json!((cid, key)).to_string());
            world::keep_file(file);
            at
        };
        usual.map_or((None, Why::Common), |at| (Some((at, 0.8)), Why::Usual))
    }

    /// Work out which build is being played and rate the cards for it. True if anything changed.
    fn follow_build(&mut self, items: &[u32]) -> bool {
        let (cid, had, was, chosen) = {
            let c = self.scan.lock().unwrap();
            (c.champion, c.kit.clone(), c.playing.clone(), c.journal.build.clone())
        };
        if cid == 0 {
            return false;
        }
        // what's in use stays if the cache is emptied during a match
        let kit = self.data.builds_cached(cid).or(had.clone()).filter(|_| self.cfg.aramkit);
        let same = match (&kit, &had) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        if !same {
            self.lean = None;
        }
        let playing = kit.as_ref().filter(|k| !k.list.is_empty()).map(|k| {
            let (lean, why) = self.lean.unwrap_or_else(|| self.expected_build(k, cid));
            self.lean = Some((lean, why));
            k.playing(k.find(&chosen).map(|i| (i, 1.)).or(lean), why, items, self.data.items_cached().as_deref())
        });
        if same && playing == was {
            return false;
        }
        let at = playing.as_ref().map(|p| p.at);
        let odds = |p: &Option<Playing>| p.as_ref().map(|p| p.odds.clone()).unwrap_or_default();
        if !same || odds(&playing) != odds(&was) {
            let (Ok(meta), Ok(detail)) = (self.data.meta(), self.data.champ(cid)) else { return false };
            let ratings = Arc::new(crate::builds::ratings(&meta, &detail, cid, kit.as_deref(), &odds(&playing), &self.cfg));
            let ours = |g: &&Cluster| self.fits(kit.as_deref(), at, g) > 0;
            if let Some(g) = detail.clusters.groups.iter().filter(ours).max_by_key(|g| self.fits(kit.as_deref(), at, g)) {
                self.expected_items = g.core.iter().map(|i| i.id).collect();
            }
            if let Some(p) = playing.as_ref().filter(|p| was.as_ref().is_none_or(|w| w.name != p.name)) {
                log::info!("rating cards for {}: {} {:?}", p.name, p.reason(), p.odds);
                world::did("build", &format!("{}, {}", p.name, p.reason()), None);
            }
            self.scan.lock().unwrap().ratings = ratings;
        }
        let mut c = self.scan.lock().unwrap();
        (c.kit, c.playing) = (kit, playing);
        c.wake();
        true
    }

    /// How well a page of items goes with the build being played: 2 = the very one that was imported.
    fn fits(&self, kit: Option<&Builds>, at: Option<usize>, g: &Cluster) -> usize {
        let core: Vec<u32> = g.core.iter().map(|i| i.id).collect();
        let Some(guess) = kit.and_then(|k| k.guess(&core)).filter(|x| x.1 > 0) else { return 0 };
        usize::from(at == Some(guess.0)) * (1 + usize::from(self.planned.as_ref().is_some_and(|p| p.1 == core)))
    }

    /// After a load or a choice in the window. During a match the next reading shows it.
    fn show_build(&mut self) {
        let owned = self.scan.lock().unwrap().owned.clone();
        if !self.follow_build(&owned) {
            return;
        }
        if self.in_game() {
            self.next_live = clock::now();
            return;
        }
        let (cid, playing) = {
            let c = self.scan.lock().unwrap();
            (c.champion, c.playing.clone())
        };
        if let (Some(meta), Some(detail)) = (self.data.meta_cached(), self.data.champ_cached(cid)) {
            self.overlay.send(OverlayCmd::Panel(Some(self.panel(&meta, &detail, cid))));
        }
        if let Some(g) = self.shared.write().unwrap().game.as_mut() {
            g.playing = playing;
        }
        repaint();
    }

    /// Read cards in the language League is set to, once its names are here.
    fn load_card_names(&self) {
        let lang = crate::lang::pick(&self.cfg.card_language, &self.locale);
        let (data, scan) = (self.data.clone(), self.scan.clone());
        scan.lock().unwrap().wanted = lang.map(|l| l.code);
        let load = move || {
            let names = lang.and_then(|l| match data.card_names(l) {
                Ok(names) => {
                    world::keep_file(&format!("cache/cards-{}.json", l.code));
                    Some(names)
                }
                Err(e) => {
                    log::warn!("{e}");
                    None
                }
            });
            let mut c = scan.lock().unwrap();
            if c.wanted != lang.map(|l| l.code) {
                return;
            }
            let lang = lang.filter(|_| names.is_some());
            if c.lang.map(|l| l.code) != lang.map(|l| l.code) || names.as_ref().is_some_and(|n| !Arc::ptr_eq(n, &c.names)) {
                c.lang = lang;
                c.names = names.unwrap_or_default();
                c.wake();
            }
        };
        // a replay has the file, and has to come out the same every time
        if lang.is_none() || clock::simulated() {
            load();
        } else {
            std::thread::spawn(load);
        }
    }

    /// Both teams from the client, as soon as it lists them: that's before the game does.
    fn find_matchup(&mut self) {
        if self.matchup.is_some() || clock::now() < self.next_matchup {
            return;
        }
        self.next_matchup = clock::now() + Duration::from_secs(3);
        let mine = self.game_champ.or(self.imported).unwrap_or(0);
        let session = self.lcu.as_ref().and_then(|l| l.get("/lol-gameflow/v1/session"));
        if let Some((ours, theirs, blue)) = session.and_then(|s| crate::matchup::teams(&s, mine)) {
            self.set_matchup(&ours, &theirs, Some(blue), true);
        }
    }

    fn set_matchup(&mut self, ours: &[u32], theirs: &[u32], blue: Option<bool>, loading: bool) {
        let Ok(meta) = self.data.meta() else { return };
        let m = crate::matchup::build(&meta, ours, theirs, blue);
        let chance = m.chance.map_or("no estimate".into(), |c| format!("{:.1}%", c * 100.));
        log::info!("matchup: {chance}, {} against {}", ours.len(), theirs.len());
        world::did("matchup", &chance, None);
        let card = MatchCard::new(&m);
        if self.cfg.matchup_card && loading && card != MatchCard::default() {
            self.overlay.send(OverlayCmd::Matchup(Some(card)));
        }
        self.matchup = Some(m.clone());
        self.shared.write().unwrap().matchup = Some(m);
        repaint();
    }

    fn import(&self, meta: &Meta, detail: &ChampDetail, cid: u32, prefer_cluster: Option<usize>) {
        let Some(lcu) = &self.lcu else { return };
        let mut notes: Vec<String> = vec![];
        // a build picked by hand is added with the automatic import off too
        if self.cfg.import_item_set || prefer_cluster.is_some() {
            if self.cfg.replace_tool_builds {
                let alias = meta.champs.get(&cid.to_string()).map(|c| c.alias.as_str()).unwrap_or("");
                for title in remove_tool_files(std::path::Path::new(&self.cfg.league_dir), alias) {
                    log::info!("removed leftover tool build file: {title}");
                }
            }
            let recipes = self.data.items().ok();
            let sets =
                make_item_sets(meta, detail, cid, prefer_cluster, self.cfg.combined_item_sets, recipes.as_deref(), self.cfg.starting_gold);
            let ok = !sets.is_empty() && import_item_sets(lcu, &sets, cid, self.cfg.replace_tool_builds);
            self.shared.write().unwrap().import = Some(Import { champ: cid, first: prefer_cluster.unwrap_or(0), ok });
            notes.push(if !ok {
                "item sets ✗".to_string()
            } else if sets.len() == 1 {
                "item set ✓".to_string()
            } else {
                format!("{} build pages ✓", sets.len())
            });
        }
        if self.cfg.set_summoner_spells && prefer_cluster.is_none() {
            let want: Vec<u32> = detail.spells.top.first().map(|s| s.items.iter().map(|i| i.id).collect()).unwrap_or_default();
            if want.len() == 2 {
                match pick_spell_slots(self.spells, &want) {
                    None => notes.push("spells ✓".into()),
                    Some((a, b)) => {
                        let ok =
                            lcu.send("PATCH", "/lol-champ-select/v1/session/my-selection", Some(&json!({"spell1Id": a, "spell2Id": b})));
                        notes.push(if ok { "spells ✓" } else { "spells ✗" }.into());
                    }
                }
            }
        }
        let build = prefer_cluster.and_then(|i| detail.clusters.groups.get(i)).map(|g| format!(" ({})", g.name_en)).unwrap_or_default();
        self.status(format!("{} imported{build}: {}", meta.champ_name(cid), notes.join(", ")));
    }

    fn panel(&self, meta: &Meta, detail: &ChampDetail, cid: u32) -> PanelContent {
        let (ratings, kit, playing) = {
            let c = self.scan.lock().unwrap();
            (c.rated(), c.kit.is_some(), c.playing.clone())
        };
        panel(&self.cfg, meta, detail, &ratings, kit, playing.as_ref(), cid)
    }

    // ------------------------------------------------------------------ companion commands

    fn on_ui(&mut self, cmd: UiCmd) {
        match cmd {
            UiCmd::Sleep { until_next } => {
                self.paused = Some(until_next);
                crate::runtime::PAUSED.store(true, Ordering::Relaxed);
                self.mayhem = None;
                self.imported = None;
                self.reset_game();
                {
                    let mut s = self.shared.write().unwrap();
                    s.champ_select = None;
                    s.mayhem = None;
                }
                self.status(if until_next { "Paused until next game" } else { "Sleeping until resumed from the tray" });
                return;
            }
            UiCmd::Resume => {
                self.paused = None;
                crate::runtime::PAUSED.store(false, Ordering::Relaxed);
                self.overlay.send(OverlayCmd::Activity(if self.lcu.is_some() { Activity::Lobby } else { Activity::Offline }));
                self.status("Resumed");
                let phase = std::mem::take(&mut self.phase);
                self.on_phase(phase);
                return;
            }
            UiCmd::InstallUpdate => {
                if matches!(self.phase.as_str(), "ChampSelect" | "GameStart" | "InProgress" | "Reconnect") {
                    self.status("The update can be installed after this match");
                } else {
                    crate::updates::install_now(&self.shared);
                }
                return;
            }
            UiCmd::Rescan => {
                if self.in_game() && self.cfg.scan_cards {
                    let mut c = self.scan.lock().unwrap();
                    c.rescan = true;
                    c.error = None;
                    c.wake();
                } else {
                    self.status("Rescan needs an active Mayhem game and card scanning");
                }
                return;
            }
            UiCmd::Correct { start, index, id } => {
                let mut c = self.scan.lock().unwrap();
                if self.in_game() && c.journal.start == start && c.meta.as_ref().is_some_and(|m| m.augs.contains_key(&id.to_string())) {
                    if let Some(o) = c.journal.offers.get_mut(index) {
                        o.picked = Some(id);
                        c.save_picks();
                        c.rescan = true;
                        c.wake();
                    }
                }
                return;
            }
            UiCmd::ReloadSettings => {
                let was_auto = self.cfg.auto_update_app;
                let previous = std::mem::replace(&mut self.cfg, Config::load());
                let reimport = previous.import_item_set != self.cfg.import_item_set
                    || previous.combined_item_sets != self.cfg.combined_item_sets
                    || previous.replace_tool_builds != self.cfg.replace_tool_builds
                    || previous.set_summoner_spells != self.cfg.set_summoner_spells;
                self.overlay.send(OverlayCmd::Configure(Box::new(self.cfg.clone())));
                {
                    let mut c = self.scan.lock().unwrap();
                    c.settings = Some(self.cfg.clone());
                    if self.in_game() {
                        c.rescan = true;
                        c.wake();
                    }
                }
                self.scan.lock().unwrap().goal = self.cfg.augment_goal.clone();
                self.scan.lock().unwrap().stars = self.cfg.augment_stars.clone();
                let champion = self.scan.lock().unwrap().champion;
                if champion > 0 {
                    self.lean = None; // presets may have changed
                    self.load_builds(champion);
                    self.show_build();
                }
                crate::diagnostics::ENABLED.store(self.cfg.save_diagnostics, Ordering::Relaxed);
                world::ENABLED.store(self.cfg.record_games, Ordering::Relaxed);
                if (previous.share_with_party, &previous.party_server) != (self.cfg.share_with_party, &self.cfg.party_server) {
                    self.leave_squad();
                    self.join_squad();
                }
                if (&previous.voice_name, previous.voice_volume, previous.voice_speed, previous.voice)
                    != (&self.cfg.voice_name, self.cfg.voice_volume, self.cfg.voice_speed, self.cfg.voice)
                {
                    self.voice = None; // the next line starts it again
                }
                if previous.card_language != self.cfg.card_language && self.game_champ.or(self.imported).is_some() {
                    self.load_card_names();
                }
                self.serve_stream();
                if crate::runtime::automatic_updates(&self.cfg) && !was_auto {
                    crate::updates::check_async(self.shared.clone(), false);
                }
                if reimport && self.phase == "ChampSelect" {
                    if let Some(cid) = self.imported {
                        self.on_my_champ(cid, true, None);
                    }
                }
                self.status("Settings saved");
                return;
            }
            UiCmd::PickBuild(key) => {
                {
                    let mut c = self.scan.lock().unwrap();
                    c.journal.build = key;
                    c.save_picks();
                }
                self.show_build();
                return;
            }
            UiCmd::SyncHistory => {
                if matches!(self.phase.as_str(), "ChampSelect" | "GameStart" | "InProgress" | "Reconnect") {
                    self.shared.write().unwrap().history_status = "History sync resumes after the game".into();
                    repaint();
                } else if self.lcu.is_some() {
                    self.sync_history(true);
                } else {
                    self.shared.write().unwrap().history_status = "Open League to import recent Mayhem matches".into();
                    repaint();
                }
                return;
            }
            UiCmd::CheckUpdates => {
                crate::updates::check_async(self.shared.clone(), true);
                return;
            }
            UiCmd::RefreshData => {
                let d = self.data.clone();
                let shared = self.shared.clone();
                std::thread::spawn(move || {
                    let result = d.refresh();
                    shared.write().unwrap().status = match result {
                        Ok(_) => "ARAM data refreshed".into(),
                        Err(e) => format!("Data refresh failed: {e}"),
                    };
                    repaint();
                });
                return;
            }
            _ => {}
        }
        let Some(lcu) = self.lcu.clone() else {
            self.status("League client not running");
            return;
        };
        match cmd {
            UiCmd::ImportBuild { champ, cluster } => {
                let in_cs = self.phase == "ChampSelect" && self.imported == Some(champ);
                if !in_cs {
                    self.status("Builds import during champ select for your current champion");
                    return;
                }
                self.on_my_champ(champ, true, Some(cluster));
            }
            UiCmd::SwapBench(cid) => {
                if !lcu.send("POST", &format!("/lol-champ-select/v1/session/bench/swap/{cid}"), None) {
                    self.status("Swap failed (someone else may have taken it)");
                }
            }
            UiCmd::Trade { id, act } => {
                let ok = ["champion-swaps", "trades"]
                    .iter()
                    .any(|kind| lcu.send("POST", &format!("/lol-champ-select/v1/session/{kind}/{id}/{}", act.path()), None));
                self.status(match (ok, act) {
                    (true, TradeAct::Request) => "Swap requested",
                    (true, TradeAct::Cancel) => "Swap request cancelled",
                    (true, TradeAct::Accept) => "Swap accepted",
                    (true, TradeAct::Decline) => "Swap declined",
                    (false, _) => "Swap failed (the request may have expired)",
                });
            }
            UiCmd::Resume
            | UiCmd::Sleep { .. }
            | UiCmd::Correct { .. }
            | UiCmd::PickBuild(_)
            | UiCmd::Rescan
            | UiCmd::ReloadSettings
            | UiCmd::CheckUpdates
            | UiCmd::InstallUpdate
            | UiCmd::RefreshData
            | UiCmd::SyncHistory => unreachable!(),
            UiCmd::Reroll => {
                if !lcu.send("POST", "/lol-champ-select/v1/session/my-selection/reroll", None) {
                    self.status("Reroll failed");
                }
                let rr = self.rerolls();
                if let Some(cs) = self.shared.write().unwrap().champ_select.as_mut() {
                    cs.rerolls = rr;
                }
                repaint();
            }
        }
    }

    // ------------------------------------------------------------------ in game

    fn reset_game(&mut self) {
        {
            let mut c = self.scan.lock().unwrap();
            c.set_mode(ScanMode::Off);
            c.rescan = false;
            c.meta = None;
            c.ratings = Default::default();
            c.journal = Default::default();
            c.review_path = None;
            (c.kit, c.playing) = (None, None);
            c.enemy = Default::default();
            c.owned.clear();
            c.champion = 0;
            c.max_round = 1;
            c.build = BuildProfile::default();
        }
        world::finish();
        self.relics.lock().unwrap().active = false;
        self.game_champ = None;
        self.planned = None;
        self.lean = None;
        self.build = None;
        self.level = 0;
        self.game_seen = false;
        self.picks_loaded = false;
        self.save_fights(); // with the final time
        self.fights = Default::default();
        self.fights_file = None;
        self.leave_squad();
        self.hide_panel_at = None;
        self.death = (false, false);
        self.matchup = None;
        self.caller = Default::default();
        self.voice = None;
        self.can_buy = None;
        (self.missed, self.silent) = (0, false);
        self.data.release_game_data();
        let idle = if let Some(until_next) = self.paused {
            if until_next {
                Activity::UntilNext
            } else {
                Activity::Sleeping
            }
        } else if self.lcu.is_some() {
            Activity::Lobby
        } else {
            Activity::Offline
        };
        self.overlay.send(OverlayCmd::Activity(idle));
        let mut s = self.shared.write().unwrap();
        s.game = None;
        s.matchup = None;
        s.board = None;
        let ScanHealth { language, missing, .. } = std::mem::take(&mut s.scan_health);
        s.scan_health = ScanHealth { language, missing, ..Default::default() };
        s.cards.clear();
    }

    fn leave_squad(&mut self) {
        self.squad = None;
        self.shared.write().unwrap().squad = Default::default();
    }

    /// Share with the League party, if that's on and there is one.
    fn join_squad(&mut self) {
        let server = if self.cfg.party_server.trim().is_empty() { crate::squad::RELAY } else { &self.cfg.party_server };
        if !self.cfg.share_with_party || self.squad.is_some() || server.is_empty() || self.mayhem != Some(true) || clock::simulated() {
            return;
        }
        let Some(party) = self.lcu.as_ref().and_then(|l| crate::squad::party(&l.get("/lol-lobby/v2/lobby")?)) else { return };
        let shared = self.shared.clone();
        let changed = move |squad| {
            shared.write().unwrap().squad = squad;
            repaint();
        };
        match crate::squad::Link::start(server, &party, changed) {
            Ok(link) => {
                self.squad = Some(link);
                self.shared.write().unwrap().squad.on = true;
            }
            Err(e) => log::warn!("party: {e}"),
        }
    }

    /// Tell the party what you have, and list theirs for the panel.
    fn share_squad(&self, round: u32, picked: Vec<u32>, meta: &Meta) -> Vec<(String, String)> {
        let Some(link) = &self.squad else { return vec![] };
        let s = self.shared.read().unwrap();
        let offer = s.cards.iter().map(|b| (b.aug_id, b.rank.map_or(0, |r| r.0), b.rank.map_or(0, |r| r.1))).collect();
        link.tell(crate::squad::Mate { champ: self.game_champ.unwrap_or(0), round, offer, picked });
        let name = |id: u32| meta.augs.get(&id.to_string()).map(|a| a.name_en.clone());
        s.squad.mates.iter().filter_map(|m| Some((format!("{PARTY}{}", meta.champ_name(m.champ)), m.line(name)?))).collect()
    }

    fn save_fights(&self) {
        if let Some(path) = self.fights_file.as_ref().filter(|_| !self.fights.players.is_empty()) {
            if let Err(e) = self.fights.save(path) {
                log::warn!("saving the fight log: {e}");
            }
        }
    }

    /// The game answers during the loading screen too: all ten players, and a clock that stands still.
    fn while_loading(&mut self, v: &Value) {
        self.scan.lock().unwrap().set_mode(ScanMode::Off);
        let Ok(meta) = self.data.meta() else { return };
        let active = &v["activePlayer"];
        let name = active["riotId"].as_str().or(active["summonerName"].as_str()).unwrap_or("");
        let players = v["allPlayers"].as_array().map(Vec::as_slice).unwrap_or_default();
        let me = players.iter().find(|p| p["riotId"].as_str() == Some(name) || p["summonerName"].as_str() == Some(name));
        let Some(side) = me.and_then(|p| p["team"].as_str()) else { return self.find_matchup() };
        let team = |mine: bool| -> Vec<u32> {
            let all = players.iter().filter(|p| (p["team"].as_str() == Some(side)) == mine);
            all.filter_map(|p| meta.find_champ(p["rawChampionName"].as_str()?.rsplit('_').next()?)).collect()
        };
        let (ours, theirs) = (team(true), team(false));
        // the client may have listed only some of them
        let known = self.matchup.as_ref().is_some_and(|m| m.ours.len() >= ours.len() && m.theirs.len() >= theirs.len());
        if !known && !theirs.is_empty() {
            self.set_matchup(&ours, &theirs, Some(side == "ORDER"), true);
        }
    }

    fn poll_live(&mut self) {
        let live = world::live();
        if let Some(v) = live.as_ref().filter(|v| !self.game_seen && still_loading(v)) {
            return self.while_loading(v);
        }
        let Some(v) = live else {
            self.scan.lock().unwrap().set_mode(ScanMode::Off); // loading screen
            if !self.game_seen {
                self.find_matchup();
            } else {
                self.missed += 1;
                if self.missed == 3 {
                    self.hush(); // crashed or disconnected: what we last knew is out of date
                }
            }
            return;
        };
        self.missed = 0;
        if !self.game_seen {
            self.overlay.send(OverlayCmd::Matchup(None));
        }
        let active = &v["activePlayer"];
        let name = active["riotId"].as_str().or(active["summonerName"].as_str()).unwrap_or("").to_string();
        let level = active["level"].as_u64().unwrap_or(1) as u32;
        let players = v["allPlayers"].as_array().cloned().unwrap_or_default();
        let me = players
            .iter()
            .find(|p| p["riotId"].as_str() == Some(&name) || p["summonerName"].as_str() == Some(&name))
            .cloned()
            .unwrap_or(Value::Null);
        let dead = me["isDead"].as_bool().unwrap_or(false);
        let items: Vec<u32> = me["items"].as_array().map(|a| a.iter().map(|i| u32_of(&i["itemID"])).collect()).unwrap_or_default();
        let game_time = v["gameData"]["gameTime"].as_f64().unwrap_or(0.0);
        if !self.picks_loaded {
            self.picks_loaded = true;
            let start = clock::unix() - game_time;
            let review = self.lcu.as_ref().and_then(|l| {
                let game = l.get("/lol-gameflow/v1/session")?["gameData"]["gameId"].as_u64().filter(|id| *id > 0)?;
                let summoner = l.get("/lol-summoner/v1/current-summoner")?;
                let key = crate::history::account_key(summoner["puuid"].as_str().filter(|s| !s.is_empty())?);
                let dir = crate::config::data_dir().join("history").join(key);
                std::fs::create_dir_all(&dir).ok()?;
                Some(dir.join(format!("{game}.json")))
            });
            self.fights_file = review.as_ref().map(|p| p.with_extension("fights.json"));
            let saved = self.fights_file.as_deref().and_then(crate::fights::Log::load);
            self.fights = saved.filter(|l| (l.start - start).abs() < 30.).unwrap_or_else(|| crate::fights::Log::new(start));
            let mut c = self.scan.lock().unwrap();
            c.journal = crate::state::load_picks(start).unwrap_or_else(|| advisor::Journal { start, late: game_time > 30., ..Default::default() });
            c.review_path = review;
        }
        if self.fights.observe(&v) {
            self.save_fights();
        }
        if self.cfg.relic_timers {
            let mut r = self.relics.lock().unwrap();
            // new game (or the clock jumped back): first spawns at 1:45 outer / 2:30 inner
            if !r.active || game_time + 5.0 < r.game_time {
                r.start(self.cfg.relic_first_outer, self.cfg.relic_first_inner);
                let start = self.scan.lock().unwrap().journal.start;
                match crate::state::load_relics(start) {
                    Some(saved) => {
                        (r.ready_at, r.margin) = saved;
                        log::info!("relic timers resumed at {game_time:.0}s");
                    }
                    None => log::info!("relic timers started at {game_time:.0}s"),
                }
            }
            if r.ready_at != self.relics_saved {
                self.relics_saved = r.ready_at;
                crate::state::save_relics(self.scan.lock().unwrap().journal.start, r.ready_at, r.margin);
            }
            r.game_time = game_time;
            r.at = Some(clock::now());
            r.my_side_blue = me["team"].as_str().map(|t| t == "ORDER");
        }

        if self.game_champ.is_none() {
            let from_cs = self.imported;
            let from_live =
                me["rawChampionName"].as_str().and_then(|r| r.rsplit('_').next()).and_then(|raw| self.data.meta().ok()?.find_champ(raw));
            let Some(cid) = from_live.or(from_cs) else { return };
            self.game_champ = Some(cid);
            self.shared.write().unwrap().last_champ = Some(cid);
            self.on_my_champ(cid, false, None);
        }
        if self.scan.lock().unwrap().kit.is_none() && !clock::simulated() {
            self.load_builds(self.game_champ.unwrap_or(0)); // tries again now and then
        }
        self.follow_build(&items);

        self.read_board(&v, &me);
        let mode = if dead || game_time < 150.0 { ScanMode::Fast } else { ScanMode::Slow };
        let unlocked = self.cfg.augment_levels.iter().filter(|l| level >= **l).count().max(1) as u32;
        let profile = self.data.items().ok().map(|dd| {
            let p = build_profile(&dd, &items);
            if p.cats.is_empty() {
                (build_profile(&dd, &self.expected_items), true)
            } else {
                (p, false)
            }
        });
        let (round, next_up, scan_error) = {
            let mut c = self.scan.lock().unwrap();
            if let Some(chance) = self.matchup.as_ref().and_then(|m| m.chance).filter(|_| c.journal.chance.is_none()) {
                c.journal.chance = Some(chance);
                c.save_picks();
            }
            let changed = c.journal.observe_inventory(game_time.max(0.) as u32, &items);
            if changed || c.journal.goal != c.goal {
                c.journal.goal = c.goal.clone();
                c.save_picks();
            }
            c.set_mode(mode);
            c.max_round = unlocked;
            if let Some((p, _)) = &profile {
                c.build = p.clone();
            }
            (c.round(), c.next_up(&self.cfg.augment_levels), c.error.clone())
        };
        if let Some((p, expected)) = &profile {
            if self.build.as_ref() != Some(p) {
                self.build = Some(p.clone());
                if let Some(meta) = self.data.meta_cached() {
                    log::info!("build ({}): {:?}", if *expected { "expected" } else { "items" }, p.labels(&meta));
                }
            }
        }
        let meta = self.data.meta_cached();
        let mut builds = vec![];
        let mut advice = vec![];
        self.can_buy = None;
        let journal = self.scan.lock().unwrap().journal.clone();
        if let (Some(m), Some(cid)) = (&meta, self.game_champ) {
            let mut needs = vec![];
            let mut picks = vec![];
            for offer in &journal.offers {
                if let Some(a) = offer.picked.and_then(|id| m.augs.get(&id.to_string())) {
                    picks.push(a.name_en.clone());
                    for n in advisor::requirements(&a.name_en) {
                        if !items.iter().any(|id| m.item_name(*id) == n) && !needs.contains(&n) {
                            needs.push(n);
                        }
                    }
                } else {
                    picks.push("?".into())
                }
            }
            if !picks.is_empty() {
                advice.push(("Picks (inferred)".into(), picks.join(" · ")))
            }
            let taken: Vec<_> = journal.picked().collect();
            let detail = self.data.champ_cached(cid);
            let pool = detail.as_ref().map(|d| d.pool.as_slice()).unwrap_or_default();
            let kit = self.scan.lock().unwrap().kit.clone();
            let gone: Vec<_> = journal.shown().filter(|id| !taken.contains(id)).collect();
            advice.extend(crate::combos::tracker(m, kit.as_deref(), &taken, &gone, &self.cfg.augment_goal, pool));
            if !needs.is_empty() {
                advice.push(("Item links".into(), needs.join(" · ")))
            }
        }
        if let (Some(m), Some(cid), Some(dd)) = (&meta, self.game_champ, self.data.items_cached()) {
            let mut enemies = vec![];
            for player in &players {
                let Some(id) = player["rawChampionName"].as_str().and_then(|s| s.rsplit('_').next()).and_then(|s| m.find_champ(s)) else {
                    continue;
                };
                let inventory: Vec<_> =
                    player["items"].as_array().into_iter().flatten().map(|i| u32_of(&i["itemID"])).filter(|id| *id > 0).collect();
                if me["team"].is_string() && player["team"].is_string() && player["team"] != me["team"] {
                    enemies.push((id, inventory.clone()));
                }
                if !inventory.is_empty() {
                    builds.push((id, inventory));
                }
            }
            let enemy = advisor::opposition(m, &dd, &enemies);
            let (kit, playing, build) = {
                let mut c = self.scan.lock().unwrap();
                c.owned = items.clone();
                c.enemy = enemy.clone();
                (c.kit.clone(), c.playing.clone(), c.build.clone())
            };
            if let Some(line) = self.shared.read().unwrap().board.as_ref().and_then(|b| b.line(m)) {
                advice.push((ITEMS.into(), line));
            }
            if let Some(p) = enemy.physical {
                advice.push((
                    "Enemy estimate".into(),
                    format!("{p}% physical · {}% magic   |   Armor on {} · MR on {}", 100 - p, enemy.armor, enemy.resist),
                ));
            }
            if let Some(detail) = self.data.champ_cached(cid) {
                let taken: Vec<_> = journal.picked().collect();
                let at = playing.as_ref().map(|p| p.at);
                let sure = playing.as_ref().is_some_and(|p| p.why == Why::Chosen);
                let lean = |g: &Cluster| self.fits(kit.as_deref(), at, g) * if sure { 40 } else { 5 };
                let paths = advisor::paths(&detail, m, &dd, &items, &taken, lean);
                if let Some(best) = paths.first() {
                    let g = best.group;
                    advice.push(("Core progress".into(), best.summary()));
                    for alt in paths.iter().skip(1).take(2) {
                        let next = alt.core.iter().find(|id| !items.contains(id)).map(|id| m.item_name(*id)).unwrap_or_default();
                        advice.push((format!("Alternative · {}", alt.group.name_en), format!("{}   {next}", alt.summary())));
                    }
                    let core: Vec<_> = g.core.iter().map(|i| i.id).collect();
                    if journal.core != core {
                        let mut c = self.scan.lock().unwrap();
                        c.journal.core = core;
                        c.save_picks();
                    }
                    let path = g
                        .core
                        .iter()
                        .chain(g.options.iter().take(2))
                        .map(|i| {
                            let prefix = if items.contains(&i.id) { "✓ " } else { "" };
                            format!("{prefix}{}", m.item_name(i.id))
                        })
                        .collect::<Vec<_>>();
                    advice.push((format!("Fit · {}", g.name_en), path.join(" · ")));
                    if let Some(gold) = active["currentGold"].as_f64() {
                        let route: Vec<_> = if g.completion.is_empty() { &g.core } else { &g.completion }.iter().map(|i| i.id).collect();
                        let mut missing = crate::item_sets::to_buy(&dd, &route, &items).into_iter();
                        let next = missing.next().and_then(|id| Some((id, advisor::remaining(&dd, id, &items, gold)?)));
                        if let Some((id, left)) = next {
                            let mut line = m.item_name(id);
                            if left == 0 {
                                self.can_buy = Some(line.clone());
                                line += " · you can afford it";
                            } else {
                                line += &format!(" · ~{left}g short");
                                if let Some(part) = advisor::affordable_part(&dd, id, &items, gold) {
                                    line += &format!(" · get {} now", m.item_name(part));
                                }
                            }
                            advice.insert(0, (NEXT_BUY.into(), line));
                        }
                        if let Some(id) = missing.next() {
                            advice.push(("Then".into(), m.item_name(id)));
                        }
                    }
                }
            }
            let options = advisor::situational(&build, &enemy, &items, m);
            if let Some(detail) = self.data.champ_cached(cid) {
                // leave out anything suggested above, or already bought
                let suggested = |name: &str| advice.iter().map(|a| &a.1).chain(&options).any(|line| line.contains(name));
                let traps = detail.single_items.popular_bad.iter().filter_map(|c| Some((c.items.first()?.id, c)));
                let traps: Vec<_> = traps
                    .filter(|(id, _)| !items.contains(id) && !suggested(&m.item_name(*id)))
                    .take(3)
                    .map(|(id, c)| format!("{} ({:+.1}%)", m.item_name(id), c.lift * 100.))
                    .collect();
                if !traps.is_empty() {
                    advice.push(("Popular but below average".into(), traps.join(" · ")));
                }
            }
            if !options.is_empty() {
                advice.push(("Situational".into(), options.join(" · ")))
            }
            // Champions with non-standard ranks or transformations only get the priority list.
            let abilities = if matches!(cid, 60 | 76 | 126 | 77 | 43 | 523 | 350) { &Value::Null } else { &active["abilities"] };
            let skills = kit.map(|k| k.skill_lines(level, abilities)).unwrap_or_default();
            advice.extend(skills.into_iter().map(|(title, line)| (title.to_string(), line)));
        }
        {
            let mut s = self.shared.write().unwrap();
            s.scan_health.start = journal.start;
            s.scan_health.offers = journal.offers.clone();
        }
        if let Some(m) = &meta {
            let at = usize::from(advice.first().is_some_and(|a| a.0 == NEXT_BUY));
            advice.splice(at..at, self.share_squad(round, journal.picked().collect(), m));
        }
        let new_state = GameState {
            advice,
            builds,
            champ: self.game_champ,
            level,
            round,
            next_up,
            dead,
            build: match (&profile, &meta) {
                (Some((p, _)), Some(m)) => p.labels(m),
                _ => vec![],
            },
            build_expected: profile.as_ref().map(|p| p.1).unwrap_or(true),
            playing: self.scan.lock().unwrap().playing.clone(),
        };
        {
            let changed = self.shared.read().unwrap().game.as_ref() != Some(&new_state);
            let next = |g: &GameState| {
                let line = &g.advice.iter().find(|(title, _)| title == NEXT_BUY)?.1;
                Some(line.split(" · ").next().unwrap_or_default().to_string())
            };
            if let Some(item) = next(&new_state).filter(|n| self.shared.read().unwrap().game.as_ref().and_then(next).as_ref() != Some(n)) {
                world::did("next buy", &item, None);
            }
            if changed {
                if let (Some(m), Some(cid)) = (&meta, self.game_champ) {
                    if let Some(d) = self.data.champ_cached(cid) {
                        let mut panel = self.panel(m, &d, cid);
                        panel.lead = new_state.advice.iter().find(|(title, _)| title == NEXT_BUY).cloned();
                        if new_state.advice.iter().any(|(title, _)| title.starts_with("Fit ·")) {
                            panel.builds.clear();
                        }
                        // Keep the overlay compact. The Live tab has every candidate pair.
                        let mut possible = 0;
                        let mut alternatives = 0;
                        panel.builds.splice(
                            0..0,
                            new_state
                                .advice
                                .iter()
                                .filter(|(title, _)| {
                                    if title == NEXT_BUY {
                                        return false; // it leads the panel
                                    }
                                    if title.starts_with("Alternative") {
                                        alternatives += 1;
                                        return alternatives == 1;
                                    }
                                    if !title.starts_with("Possible") {
                                        return true;
                                    }
                                    possible += 1;
                                    possible <= 2
                                })
                                .cloned(),
                        );
                        self.overlay.send(OverlayCmd::Panel(Some(panel)));
                    }
                }
                self.shared.write().unwrap().game = Some(new_state);
                repaint();
            }
        }

        // open the panel for the respawn wait, but never over augment cards
        let cards = !self.shared.read().unwrap().cards.is_empty();
        let death = (dead && self.cfg.panel_on_death, dead && self.cfg.panel_on_death && cards);
        if death != self.death {
            self.death = death;
            self.overlay.send(OverlayCmd::Death { dead: death.0, cards: death.1 });
        }

        // without OCR, pop the panel up when an augment is due
        if let Some(error) = scan_error {
            self.shared.write().unwrap().scan_health.summary = format!("Scanner unavailable · {error}");
            let due = !self.game_seen || (level != self.level && self.cfg.augment_levels.contains(&level));
            if due {
                self.overlay.send(OverlayCmd::PanelVisible(Some(true)));
                self.hide_panel_at = Some(clock::now() + Duration::from_secs(25));
            }
        }
        self.game_seen = true;
        self.level = level;
    }

    /// Who's ahead, who's dead and what's coming back; the strip on screen follows from it.
    fn read_board(&mut self, v: &Value, me: &Value) {
        let (Ok(meta), Ok(items)) = (self.data.meta(), self.data.items()) else { return };
        let mine = v["allPlayers"].as_array().and_then(|all| all.iter().position(|p| p == me));
        let Some(board) = crate::board::read(v, mine, &meta, &items, &self.fights.fallen) else { return self.hush() };
        self.silent = false;
        let team = |s: usize| board.rows[s].iter().map(|r| r.champ).filter(|c| *c > 0).collect::<Vec<_>>();
        let (ours, theirs) = (team(0), team(1));
        let known = self.matchup.as_ref().is_some_and(|m| m.ours.len() >= ours.len() && m.theirs.len() >= theirs.len());
        if !known && !theirs.is_empty() {
            self.set_matchup(&ours, &theirs, me["team"].as_str().map(|t| t == "ORDER"), false);
        }
        let call = board.call.as_ref().filter(|_| self.cfg.hud_calls);
        let was = self.shared.read().unwrap().board.as_ref().and_then(|b| Some(b.call.as_ref()?.push));
        if let Some(c) = board.call.as_ref().filter(|c| was != Some(c.push)) {
            world::did("call", &format!("{}: {}", c.word(), c.why()), None);
        }
        if was.is_some() && board.call.is_none() {
            world::did("call", "over", None);
        }
        self.overlay.send(OverlayCmd::Hud(Hud {
            call: call.map(|c| (c.push, c.word().into(), c.why(), c.target.clone())),
            inhibitors: if self.cfg.hud_inhibitors { board.inhibitors.clone() } else { vec![] },
        }));
        if self.shared.read().unwrap().board.as_ref() != Some(&board) {
            self.shared.write().unwrap().board = Some(board);
            repaint();
        }
    }

    /// Take back what only holds while the match is running.
    fn hush(&mut self) {
        if std::mem::replace(&mut self.silent, true) {
            return;
        }
        self.overlay.send(OverlayCmd::Hud(Hud::default()));
        let was = self.shared.write().unwrap().board.take();
        if was.as_ref().is_some_and(|b| b.call.is_some()) {
            world::did("call", "over", None);
        }
        if was.is_some() {
            repaint();
        }
    }

    /// Callouts, several times a second: card advice has to come while you're still choosing.
    fn speak(&mut self) {
        if !self.cfg.voice || !self.game_seen || self.silent {
            return;
        }
        let lines = {
            let s = self.shared.read().unwrap();
            let mut cards: Vec<_> = s.cards.iter().map(|b| (b.x, (b.aug_id, b.name.as_str(), b.verdict.as_ref()))).collect();
            cards.sort_by(|a, b| a.0.total_cmp(&b.0));
            let r = *self.relics.lock().unwrap();
            let relics = [0, 1, 2, 3].map(|i| Some(r.ready_at[i] - r.now()).filter(|_| r.active && r.margin[i] <= 3.));
            let board = s.board.as_ref();
            let now = crate::callouts::Moment {
                cards: cards.into_iter().map(|c| c.1).collect(),
                call: board.and_then(|b| b.call.as_ref()),
                relics,
                blue: r.my_side_blue,
                inhibitors: board.map_or(&[], |b| &b.inhibitors),
                dead: s.game.as_ref().is_some_and(|g| g.dead),
                buy: self.can_buy.as_deref(),
            };
            self.caller.next(clock::since(self.born).as_secs_f64(), &now, &self.cfg.voice_topics)
        };
        for line in lines {
            world::did("voice", &line.text, None);
            if !clock::simulated() {
                let cfg = &self.cfg;
                self.voice.get_or_insert_with(|| crate::voice::Voice::start(&cfg.voice_name, cfg.voice_volume, cfg.voice_speed)).say(&line.text, line.now);
            }
        }
    }

    /// Start, move or stop the page for OBS, as the settings have it.
    fn serve_stream(&mut self) {
        let port = Some(self.cfg.stream_port).filter(|_| self.cfg.stream && !clock::simulated());
        if self.stream.as_ref().map(|s| s.port) == port {
            if let Some(s) = &self.stream {
                s.faces.store(self.cfg.badge_face, Ordering::Relaxed);
            }
            return;
        }
        self.stream = None;
        let started = port.map(|p| crate::stream::Server::start(p, self.shared.clone(), self.data.clone()));
        let status = match started {
            Some(Ok(server)) => {
                let url = server.url();
                server.faces.store(self.cfg.badge_face, Ordering::Relaxed);
                self.stream = Some(server);
                Ok(url)
            }
            Some(Err(e)) => Err(e),
            None => Ok(String::new()),
        };
        self.shared.write().unwrap().stream = status;
        repaint();
    }

    // ------------------------------------------------------------------ demo

    /// The demo only follows the build picked in the window.
    pub fn demo_run(mut self, rx: Receiver<Msg>) {
        for m in rx {
            match m {
                Msg::Builds => self.show_build(),
                Msg::Ui(c @ UiCmd::PickBuild(_)) => self.on_ui(c),
                _ => {}
            }
        }
    }

    pub fn demo(&mut self, champ: &str, round: u32) -> Result<(), String> {
        let meta = self.data.meta()?;
        let cid = meta.find_champ(champ).ok_or_else(|| format!("unknown champion {champ}"))?;
        let detail = self.data.champ(cid)?;
        self.overlay.send(OverlayCmd::Activity(Activity::Mayhem));
        self.on_my_champ(cid, false, None);
        let mut ranked: Vec<(u32, f64)> =
            meta.champs.iter().filter_map(|(id, c)| Some((id.parse().ok()?, champion_rating(c, &self.cfg).delta))).collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        let pick = |i: usize| ranked.get(i % ranked.len().max(1)).map(|r| r.0).unwrap_or(cid);
        {
            let mut s = self.shared.write().unwrap();
            s.demo = true;
            s.client = Client::Connected;
            s.mayhem = Some(true);
            s.phase = "ChampSelect".into();
            s.last_champ = Some(cid);
            s.champ_select = Some(ChampSelectState {
                my_champ: cid,
                bench: vec![pick(3), pick(40), pick(120)],
                teammates: vec![pick(10), pick(70), pick(100), pick(150)],
                rerolls: Some(2),
                bench_enabled: true,
                trades: vec![
                    Trade { id: 1, champ: pick(70), state: "RECEIVED".into() },
                    Trade { id: 2, champ: pick(100), state: "AVAILABLE".into() },
                ],
            });
            s.status = "Demo mode".into();
        }
        let items = self.data.items()?;
        let expected: Vec<u32> = detail.clusters.groups.first().map(|g| g.core.iter().map(|i| i.id).collect()).unwrap_or_default();
        let build = build_profile(&items, &expected);
        {
            let mut c = self.scan.lock().unwrap();
            c.set_mode(ScanMode::Fast);
            c.max_round = 4;
            c.journal.picks = round.saturating_sub(1);
            c.build = build.clone();
        }
        self.shared.write().unwrap().game = Some(GameState {
            champ: Some(cid),
            level: 11,
            round,
            next_up: format!("Augment {round} is next"),
            dead: true,
            build: build.labels(&meta),
            build_expected: true,
            playing: self.scan.lock().unwrap().playing.clone(),
            ..Default::default()
        });
        self.overlay.send(OverlayCmd::PanelVisible(Some(true)));
        let theirs = [5, 30, 60, 90, 130].map(pick);
        self.set_matchup(&[cid, pick(10), pick(70), pick(100), pick(150)], &theirs, Some(true), false);
        let row = |(i, champ): (usize, u32)| crate::board::Row {
            champ,
            me: champ == cid,
            level: 11 - i as u32 / 2,
            gold: 9200 - 1100 * i as u32,
            dead: (theirs.contains(&champ) && i > 2).then_some(14 + 6 * i as u32),
            score: [9 - i as u32, 3 + i as u32, 6 + 2 * i as u32],
        };
        let ours = self.matchup.as_ref().map(|m| m.ours.clone()).unwrap_or_default();
        self.shared.write().unwrap().board = Some(crate::board::Board {
            rows: [ours.into_iter().enumerate().map(row).collect(), theirs.into_iter().enumerate().map(row).collect()],
            inhibitors: vec![(false, 131)],
            call: Some(crate::board::Call { push: true, down: 2, back: 32, target: Some("inhibitor turret".into()) }),
        });
        {
            // demo relics: one up, one about to spawn, two counting down
            let mut r = self.relics.lock().unwrap();
            r.start(105.0, 150.0);
            r.game_time = 600.0;
            r.at = Some(clock::now());
            r.ready_at = [600.0 + 47.0, 590.0, 600.0 + 8.0, 600.0 + 83.0];
            r.my_side_blue = Some(true);
        }
        repaint();
        Ok(())
    }
}

/// What the in-game panel says about a champion.
pub fn panel(
    cfg: &Config,
    meta: &Meta,
    detail: &ChampDetail,
    ratings: &HashMap<u32, AugRating>,
    kit: bool,
    playing: Option<&Playing>,
    cid: u32,
) -> PanelContent {
    let info = meta.champs.get(&cid.to_string()).cloned().unwrap_or_default();
    let cols = RARITIES
        .iter()
        .map(|(key, title, rgb)| {
            let mut list: Vec<(u32, Rating)> =
                known_cards(meta, detail, ratings, key, kit).into_iter().filter_map(|id| Some((id, ratings.get(&id)?.overall))).collect();
            list.sort_by(|a, b| b.1.delta.total_cmp(&a.1.delta).then(a.0.cmp(&b.0)));
            let name = |id: u32| meta.augs.get(&id.to_string()).map(|a| a.name_en.clone()).unwrap_or_default();
            PanelCol {
                title: title.to_string(),
                color: *rgb,
                rows: list.iter().take(cfg.panel_rows).map(|(id, r)| (r.tier, name(*id), r.wr)).collect(),
                avoid: list.iter().rev().take(3).map(|(id, r)| (r.tier, name(*id))).collect(),
            }
        })
        .collect();
    let builds = detail
        .clusters
        .groups
        .iter()
        .take(2)
        .map(|g| {
            let core: Vec<String> = g.core.iter().map(|i| meta.item_name(i.id)).collect();
            let next: Vec<String> = g.options.iter().take(2).map(|i| meta.item_name(i.id)).collect();
            (g.name_en.clone(), format!("{}  →  {}", core.join(" + "), next.join(" / ")))
        })
        .collect();
    let rating = champion_rating(&info, cfg);
    PanelContent {
        lead: None,
        mood: rating.mood(),
        title: info.name_en.clone(),
        subtitle: format!(
            "Mayhem {} · {} · {:.1}% WR · {:.0}k games{}",
            meta.patch_prefix,
            rating.tier().map_or("too few games for a tier".into(), |t| format!("{} tier", t.label())),
            info.wr * 100.0,
            info.g / 1000.0,
            playing.map(|p| format!(" · augments for {}", p.name)).unwrap_or_default()
        ),
        cols,
        builds,
        footer: format!("{} hide · {} open Mayhaps · data: arammeta.com", cfg.panel_hotkey, cfg.companion_hotkey),
    }
}

/// The cards of a rarity to list for a champion: with results for each build there's enough on
/// every card, else only the ones seen often.
pub fn known_cards(meta: &Meta, detail: &ChampDetail, ratings: &HashMap<u32, AugRating>, rarity: &str, kit: bool) -> Vec<u32> {
    if !kit {
        return detail.top.get(rarity).into_iter().flatten().map(|a| a.id).collect();
    }
    let fits = |id: &u32| !crate::draft::bonus(*id) && meta.augs.get(&id.to_string()).is_some_and(|a| a.rarity == rarity);
    ratings.iter().filter(|(id, r)| !r.global && fits(id)).map(|(id, _)| *id).collect()
}

fn import_item_sets(lcu: &Lcu, new_sets: &[Value], cid: u32, replace_tools: bool) -> bool {
    let Some(me) = lcu.get("/lol-summoner/v1/current-summoner") else {
        return false;
    };
    let Some(sid) = me["summonerId"].as_u64().filter(|id| *id > 0) else {
        return false;
    };
    let path = format!("/lol-item-sets/v1/item-sets/{sid}/sets");
    // A failed read must never turn into an overwrite of the entire collection.
    let Some(mut current) = lcu.get(&path) else { return false };
    let Some(existing) = current["itemSets"].as_array() else { return false };
    current["itemSets"] = json!(merge_item_sets(existing, new_sets, cid, replace_tools));
    current["timestamp"] =
        json!(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0));
    lcu.send("PUT", &path, Some(&current))
}

#[test]
fn pause_survives_reconnect_and_manual_sleep_requires_resume() {
    let mut engine = Engine::new(
        Config::default(),
        Data::new("", 1.),
        Default::default(),
        Default::default(),
        Default::default(),
        crate::overlay::test_handle(),
    );
    engine.phase = "InProgress".into();
    engine.on_ui(UiCmd::Sleep { until_next: true });
    engine.on_phase("Reconnect".into());
    assert_eq!(engine.paused, Some(true));
    engine.on_phase("Lobby".into());
    engine.on_phase("ChampSelect".into());
    assert_eq!(engine.paused, None);
    engine.on_ui(UiCmd::Sleep { until_next: false });
    engine.on_phase("Lobby".into());
    engine.on_phase("ChampSelect".into());
    assert_eq!(engine.paused, Some(false));
    engine.on_ui(UiCmd::Resume);
    assert_eq!(engine.paused, None);
}
