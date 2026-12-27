use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A replay works in a folder of its own, away from the real settings and history.
pub static OTHER_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Where everything we write lives: config, cache, logs, learned card layout.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = OTHER_DIR.get() {
        return dir.clone();
    }
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("AramOverlay")
}

/// Win-rate gain over the baseline needed for each tier; anything below `d` is F.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Cutoffs {
    #[serde(rename = "S+")]
    pub s_plus: f64,
    #[serde(rename = "S")]
    pub s: f64,
    #[serde(rename = "A")]
    pub a: f64,
    #[serde(rename = "B")]
    pub b: f64,
    #[serde(rename = "C")]
    pub c: f64,
    #[serde(rename = "D")]
    pub d: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub league_dir: String,
    pub data_url: String,
    pub cache_hours: f64,
    pub panel_hotkey: String,
    pub companion_hotkey: String,
    pub quit_hotkey: String,
    /// Saves a diagnostic screenshot of this moment (in game), whether or not automatic ones are on.
    pub capture_hotkey: String,
    pub import_item_set: bool,
    pub combined_item_sets: bool,
    /// Gold you spawn with, for the item sets' "Start" row (ARAM gives 1400).
    pub starting_gold: f64,
    pub replace_tool_builds: bool,
    pub auto_update_app: bool,
    pub auto_update_data: bool,
    pub set_summoner_spells: bool,
    pub open_companion_in_champ_select: bool,
    /// Dots on your pick and bench in champ select: the one-per-champion challenges done on each.
    pub show_champion_challenges: bool,
    pub close_companion_in_game: bool,
    pub mayhem_queue_ids: Vec<i64>,
    /// Augment tiers: gain over the champion's average (after smoothing).
    pub tier_cutoffs: Cutoffs,
    /// Champion tiers: gain over 50%.
    pub champion_tier_cutoffs: Cutoffs,
    pub smoothing_games: f64,
    pub champion_smoothing_games: f64,
    pub scan_cards: bool,
    /// Keep a screenshot and the scanner's notes each time augment badges appear (see `diagnostics`).
    pub save_diagnostics: bool,
    /// Record each Mayhem match (what the app saw and decided) so it can be replayed.
    pub record_games: bool,
    /// Swap offers and picks with friends in the same League party (see `squad`).
    pub share_with_party: bool,
    /// Empty: the app's own relay.
    pub party_server: String,
    pub ocr_language: String,
    /// Language of the cards, as League names it ("de_de"). Empty: whatever the client is set to.
    pub card_language: String,
    pub scan_interval_fast_ms: u64,
    pub scan_interval_slow_ms: u64,
    pub augment_levels: Vec<u32>,
    pub badge_scale: f32,
    pub panel_scale: f32,
    pub hide_from_capture: bool,
    /// Negative x = distance from the right edge of the game window.
    pub panel_x: i32,
    pub panel_y: i32,
    /// Before 0.15: builds saved from matches, now kept with the presets.
    #[serde(skip_serializing)]
    pub saved_builds: Vec<(u32, Vec<u32>)>,
    pub augment_goal: Vec<u32>,
    /// Before 0.9: whether your own record counted towards the bench.
    #[serde(skip_serializing)]
    pub personal_bench: bool,
    /// Balanced, Challenges or Fun.
    pub bench_mode: String,
    /// Champion strength, team fit, your own record.
    pub bench_weights: [f64; 3],
    pub favorites: Vec<u32>,
    pub plans: Vec<Plan>,
    pub min_sample: u32,
    pub badge_mode: String,
    /// Lead each badge with what to do: take, reroll, close call or skip.
    pub badge_verdict: bool,
    /// The creature beside it, which shows how good the card is.
    pub badge_face: bool,
    /// Open the F8 panel on death and close it on respawn.
    pub panel_on_death: bool,
    pub rescan_hotkey: String,
    pub performance: String,
    pub battery_saver: bool,
    pub idle_updates: bool,
    pub trim_on_idle: bool,
    pub dashboard: bool,
    pub overlay_monitor: String,
    pub companion_monitor: String,
    pub augment_stars: std::collections::HashMap<u32, u8>,
    pub aramkit: bool,
    pub panel_rows: usize,
    /// Heal relic timers (Howling Abyss, shown on the minimap): first spawns and respawn.
    pub relic_timers: bool,
    pub relic_first_outer: f64,
    pub relic_first_inner: f64,
    pub relic_respawn: f64,
    /// Seconds between pickup and the heal beam landing: the 90 s respawn counts from there.
    pub relic_beam_delay: f64,
    /// Hotkeys to mark a relic taken, in scoreboard order: blue inner, blue outer,
    /// red outer, red inner. Press again within 3 s to undo.
    pub relic_hotkeys: Vec<String>,
    /// Hold this to show the scoreboard: the relic timers on it are read to sync the bar.
    pub scoreboard_key: String,
    /// Minimap map area [x, y, size] in screen pixels, if auto-detection gets it wrong.
    pub relic_minimap: Option<[f32; 3]>,
    /// The strip at the top of the game: when to push or back off, and inhibitors on their way back.
    pub hud_calls: bool,
    pub hud_inhibitors: bool,
    /// Its centre, as a share of the game window, and its size.
    pub hud_x: f32,
    pub hud_y: f32,
    pub hud_scale: f32,
    /// Your chances and what to expect, on the loading screen.
    pub matchup_card: bool,
    pub voice: bool,
    pub voice_topics: crate::callouts::Topics,
    /// Empty: the Windows default.
    pub voice_name: String,
    pub voice_volume: u32,
    /// -10 to 10.
    pub voice_speed: i32,
    /// Serve the page streamers add to OBS.
    pub stream: bool,
    pub stream_port: u16,
    /// Splash art behind the pages of the window.
    pub champion_art: bool,
    /// The champion list as a table instead of tiles.
    pub champion_table: bool,
    /// Home starts with what to check before the first match, until somebody is done with it.
    pub first_steps: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            league_dir: r"C:\Riot Games\League of Legends".into(),
            data_url: "https://arammeta.com/api".into(),
            cache_hours: 12.0,
            panel_hotkey: "F8".into(),
            companion_hotkey: "F7".into(),
            quit_hotkey: "ctrl+shift+F8".into(),
            capture_hotkey: "F9".into(),
            import_item_set: true,
            combined_item_sets: false,
            starting_gold: 1400.0,
            replace_tool_builds: true,
            auto_update_app: true,
            auto_update_data: true,
            set_summoner_spells: true,
            open_companion_in_champ_select: true,
            show_champion_challenges: true,
            close_companion_in_game: true,
            mayhem_queue_ids: vec![2400],
            tier_cutoffs: Cutoffs { s_plus: 0.035, s: 0.02, a: 0.008, b: -0.01, c: -0.025, d: -0.04 },
            champion_tier_cutoffs: Cutoffs { s_plus: 0.05, s: 0.03, a: 0.012, b: -0.01, c: -0.025, d: -0.04 },
            smoothing_games: 300.0,
            champion_smoothing_games: 2000.0,
            scan_cards: true,
            save_diagnostics: false,
            record_games: false,
            share_with_party: false,
            party_server: String::new(),
            ocr_language: "en-US".into(),
            card_language: String::new(),
            scan_interval_fast_ms: 300,
            scan_interval_slow_ms: 2500,
            augment_levels: vec![3, 7, 11, 15],
            badge_scale: 1.0,
            panel_scale: 1.0,
            hide_from_capture: true,
            panel_x: -24,
            panel_y: 140,
            saved_builds: vec![],
            augment_goal: vec![],
            personal_bench: true,
            bench_mode: "Balanced".into(),
            bench_weights: [1.; 3],
            favorites: vec![],
            plans: vec![],
            min_sample: 0,
            badge_mode: "Standard".into(),
            badge_verdict: true,
            badge_face: true,
            panel_on_death: true,
            rescan_hotkey: "F10".into(),
            performance: "Balanced".into(),
            battery_saver: false,
            idle_updates: true,
            trim_on_idle: false,
            dashboard: false,
            overlay_monitor: String::new(),
            companion_monitor: String::new(),
            augment_stars: Default::default(),
            aramkit: true,
            panel_rows: 8,
            relic_timers: true,
            relic_first_outer: 105.0,
            relic_first_inner: 150.0,
            relic_respawn: 90.0,
            relic_beam_delay: 2.5,
            relic_hotkeys: vec!["alt+1".into(), "alt+2".into(), "alt+3".into(), "alt+4".into()],
            scoreboard_key: "tab".into(),
            relic_minimap: None,
            hud_calls: true,
            hud_inhibitors: true,
            hud_x: 0.5,
            hud_y: 0.045, // under the bar League sometimes draws at the top
            hud_scale: 1.0,
            matchup_card: true,
            voice: false,
            voice_topics: Default::default(),
            voice_name: String::new(),
            voice_volume: 80,
            voice_speed: 1,
            stream: false,
            stream_port: 4717,
            champion_art: true,
            champion_table: false,
            first_steps: false,
        }
    }
}

impl Config {
    pub fn save(&self) -> Result<(), String> {
        std::fs::create_dir_all(data_dir()).map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let tmp = data_dir().join(format!("config-{}.tmp", std::process::id()));
        std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(tmp, data_dir().join("config.json")).map_err(|e| e.to_string())
    }

    /// Keep a build under a name that isn't taken yet, and return the name.
    pub fn keep(&mut self, mut plan: Plan) -> String {
        let base: String = plan.name.chars().take(44).collect();
        plan.name = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base} {n}") }).find(|n| self.plans.iter().all(|p| p.name != *n)).unwrap();
        self.plans.push(plan);
        self.plans.last().unwrap().name.clone()
    }

    /// Carry over what older versions kept in another shape.
    fn upgraded(mut self) -> Config {
        for (champion, mut items) in std::mem::take(&mut self.saved_builds) {
            items.truncate(6);
            if !self.plans.iter().any(|p| p.champion == champion && p.items == items) {
                self.keep(Plan { name: "Saved build".into(), champion, items, ..Default::default() });
            }
        }
        // these three were Balanced with some of the sliders at zero
        let weights = match self.bench_mode.as_str() {
            "Meta" => Some([1., 0., 0.]),
            "Personal" => Some([0., 0., 1.]),
            "Team" => Some([1., 1., 0.]),
            _ if !self.personal_bench => Some([1., 1., 0.]),
            _ => None,
        };
        self.bench_weights = weights.unwrap_or(self.bench_weights);
        if !["Challenges", "Fun"].contains(&self.bench_mode.as_str()) {
            self.bench_mode = "Balanced".into();
        }
        self
    }

    /// League isn't on the C: drive for everybody.
    fn settled(mut self) -> Config {
        if !crate::setup::is_league(&self.league_dir) {
            if let Some(dir) = crate::setup::find_league() {
                self.league_dir = dir;
            }
        }
        self
    }

    /// Load `config.json` from the data dir, creating it with defaults on first run.
    pub fn load() -> Config {
        let path = data_dir().join("config.json");
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Config>(&text) {
                Ok(cfg) => cfg.upgraded().settled(),
                Err(e) => {
                    log::error!("config.json is invalid ({e}); using defaults");
                    Config::default().settled()
                }
            },
            Err(_) => {
                let cfg = Config::default().settled();
                let _ = std::fs::create_dir_all(data_dir());
                let _ = std::fs::write(&path, serde_json::to_string_pretty(&cfg).unwrap_or_default());
                cfg
            }
        }
    }
}

/// Share codes contain only this structure, never settings or account data.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub name: String,
    pub champion: u32,
    #[serde(default)]
    pub role: String,
    pub items: Vec<u32>,
    pub augments: Vec<u32>,
}
impl Plan {
    pub fn code(&self) -> String {
        use base64::Engine;
        format!("MAY1-{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(serde_json::to_vec(self).unwrap()))
    }
    pub fn decode(input: &str, meta: &crate::model::Meta) -> Result<Self, String> {
        use base64::Engine;
        let encoded = input.trim().strip_prefix("MAY1-").filter(|s| s.len() <= 2048).ok_or("Expected a MAY1 share code")?;
        let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(encoded).map_err(|_| "Invalid share code")?;
        let plan: Self = serde_json::from_slice(&raw).map_err(|_| "Invalid build data")?;
        if !["", "Mage", "Tank", "Fighter", "Assassin", "Marksman", "Support"].contains(&plan.role.as_str())
            || plan.name.chars().count() > 48
            || plan.name.chars().any(char::is_control)
            || plan.items.len() > 6
            || plan.augments.len() > 4
            || (plan.champion != 0 && !meta.champs.contains_key(&plan.champion.to_string()))
            || plan.augments.iter().enumerate().any(|(i, id)| plan.augments[..i].contains(id) || !meta.augs.contains_key(&id.to_string()))
            || plan.items.iter().any(|id| !meta.item_lut.contains_key(&id.to_string()))
        {
            return Err("Unsupported champion, item, augment or plan size for this patch".into());
        }
        Ok(plan)
    }
}

#[test]
fn settings_from_older_versions_carry_over() {
    let old = r#"{"saved_builds": [[1, [10, 11]], [1, [10, 11]], [2, [1, 2, 3, 4, 5, 6, 7]]], "bench_mode": "Team", "bench_weights": [2, 2, 2], "badge_lines": [true, false, true, true, true, true],
        "plans": [{"name": "Saved build", "champion": 3, "items": [], "augments": [9]}]}"#;
    let new = serde_json::from_str::<Config>(old).unwrap().upgraded();
    let plans: Vec<_> = new.plans.iter().map(|p| (p.name.as_str(), p.champion, p.items.len())).collect();
    assert_eq!(plans, [("Saved build", 3, 0), ("Saved build 2", 1, 2), ("Saved build 3", 2, 6)]);
    assert_eq!((new.bench_mode.as_str(), new.bench_weights), ("Balanced", [1., 1., 0.]));
    // saving and loading again changes nothing more
    let text = serde_json::to_string(&new).unwrap();
    let again = serde_json::from_str::<Config>(&text).unwrap().upgraded();
    assert_eq!(serde_json::to_string(&again).unwrap(), text);
    let before = serde_json::from_str::<Config>(r#"{"personal_bench": false, "bench_mode": "Fun"}"#).unwrap().upgraded();
    assert_eq!(before.bench_mode, "Fun");
}
