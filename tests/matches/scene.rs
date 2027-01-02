//! Writes a made-up match as a recording: what the client and the game would have said, and the
//! parts of the screen the app looks at.
use crate::stats;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use mayhem_companion::tape::{Entry, Header, Rect, Writer};
use serde_json::{json, Value};
use std::path::Path;

/// Any fixed moment will do: replays run on the recording's own clock.
const BEGAN: f64 = 1_766_000_000.;
const TAB: u32 = 9;
const CLICK: u32 = 1;
const CARD_X: [f64; 3] = [752., 1280., 1806.];
const CARD_Y: f64 = 593.;
/// Where the four relics are on the map, in scoreboard order.
const RELICS: [(f64, f64); 4] = [(0.3748, 0.6895), (0.4627, 0.5925), (0.5912, 0.4659), (0.6941, 0.3818)];
const FIRST_UP: [f64; 4] = [150., 105., 105., 150.];
const RESPAWN: f64 = 90.;

type Rgb = [u8; 3];
const DARK: Rgb = [6, 22, 24];
const LIGHT: Rgb = [240, 230, 210];
const GOLD: Rgb = [150, 120, 70];
const GROUND: Rgb = [70, 80, 90];
const GREEN: Rgb = [70, 230, 90];

enum Item {
    Entry(Entry),
    Draw(Rect, Vec<u8>),
}

/// The match itself: who plays, who dies and what falls. Times are in game seconds.
#[derive(Clone)]
pub struct Game {
    pub id: u64,
    pub queue: i64,
    /// You're the first of `ours`.
    pub ours: [u32; 5],
    pub theirs: [u32; 5],
    pub red: bool,
    /// Who (0-4 yours, 5-9 theirs), when, and for how long.
    pub deaths: Vec<(usize, f64, f64)>,
    /// Turrets and inhibitors: when, whose, and which.
    pub fallen: Vec<(f64, bool, &'static str)>,
    /// What you buy and when, instead of what everyone buys.
    pub buys: Vec<(f64, u32)>,
    /// When the game has nothing to say, though it runs on.
    pub gaps: Vec<(f64, f64)>,
    pub from: f64,
    pub to: f64,
    pub result: Option<(f64, &'static str)>,
}

impl Default for Game {
    fn default() -> Self {
        Game {
            id: 77,
            queue: 2400,
            ours: [stats::ANNIE, 32, 222, 99, 40],
            theirs: [stats::GAREN, 51, 44, 145, stats::WUKONG],
            red: false,
            deaths: vec![],
            fallen: vec![],
            buys: vec![],
            gaps: vec![],
            from: 0.,
            to: 300.,
            result: None,
        }
    }
}

impl Game {
    fn session(&self) -> Value {
        let team = |ids: &[u32; 5]| ids.iter().map(|c| json!({"championId": c})).collect::<Vec<_>>();
        let (one, two) = if self.red { (&self.theirs, &self.ours) } else { (&self.ours, &self.theirs) };
        json!({"gameData": {"gameId": self.id, "queue": {"id": self.queue}, "teamOne": team(one), "teamTwo": team(two)},
            "mode": (self.queue == -1 || self.queue == 2400).then_some("KIWI")})
    }

    fn live(&self, t: f64) -> Value {
        let level = 3 + (t / 60.) as u32;
        let team = |ours: bool| if ours != self.red { "ORDER" } else { "CHAOS" };
        let player = |i: usize| {
            let champion = if i < 5 { self.ours[i] } else { self.theirs[i - 5] };
            let back = self.deaths.iter().filter(|d| d.0 == i && t >= d.1).map(|d| d.1 + d.2 - t).find(|left| *left > 0.);
            let owned = ((t / 150.) as usize + usize::from(i == 6)).min(stats::BUILD.len());
            let mut items = stats::BUILD[..owned].to_vec();
            if i == 0 && !self.buys.is_empty() {
                items = self.buys.iter().filter(|b| b.0 <= t).map(|b| b.1).collect();
            }
            let items: Vec<_> = items.iter().map(|id| json!({"itemID": id, "count": 1})).collect();
            json!({"riotId": format!("Player {}#0", i + 1), "riotIdGameName": format!("Player {}", i + 1), "summonerName": format!("Player {}#0", i + 1),
                "rawChampionName": format!("game_character_displayname_{}", stats::alias(champion)), "team": team(i < 5),
                "isDead": back.is_some(), "respawnTimer": back.unwrap_or(0.), "level": level, "items": items,
                "scores": {"kills": i, "deaths": 1, "assists": 2}})
        };
        let mut events = vec![(0., json!({"EventName": "GameStart"}))];
        for (i, at, _) in &self.deaths {
            events.push((*at, json!({"EventName": "ChampionKill", "VictimName": format!("Player {}", i + 1), "KillerName": format!("Player {}", (i + 5) % 10 + 1), "Assisters": []})));
        }
        for (at, ours, what) in &self.fallen {
            let side = if team(*ours) == "ORDER" { 1 } else { 2 };
            let name = if *what == "TurretKilled" { format!("Turret_T{side}_L_03_A") } else { format!("Barracks_T{side}_L1") };
            events.push((*at, json!({"EventName": what, *what: name})));
        }
        events.extend(self.result.map(|(at, r)| (at, json!({"EventName": "GameEnd", "Result": r}))));
        events.retain(|e| e.0 <= t);
        events.sort_by(|a, b| a.0.total_cmp(&b.0));
        let events: Vec<_> = events
            .into_iter()
            .map(|(at, mut e)| {
                e["EventTime"] = at.into();
                e
            })
            .collect();
        json!({"activePlayer": {"riotId": "Player 1#0", "level": level, "currentGold": (t * 9.) % 3500., "abilities": {}, "championStats": {"currentHealth": 100.}},
            "allPlayers": (0..10).map(player).collect::<Vec<_>>(), "events": {"Events": events}, "gameData": {"gameTime": t}})
    }
}

pub struct Scene {
    items: Vec<(f64, Item)>,
    size: (i32, i32),
    /// Seconds since the recording began at which the game's clock was at 0.
    zero: f64,
    pub settings: Value,
}

impl Scene {
    pub fn new(size: (i32, i32)) -> Self {
        Scene { items: vec![], size, zero: 0., settings: json!({"voice": true}) }
    }

    fn at(&mut self, t: f64, e: Entry) {
        self.items.push((t, Item::Entry(e)));
    }

    /// Something from the client or the desktop, in game seconds.
    pub fn on(&mut self, t: f64, e: Entry) {
        self.at(self.zero + t, e);
    }

    /// From champion select until the first sign of the game itself.
    pub fn start(&mut self, at: f64, game: &Game, locale: &str) {
        self.client(at, game, locale);
        self.at(at, Entry::Phase("ChampSelect".into()));
        let mate = |(cell, champion): (usize, &u32)| json!({"cellId": cell, "championId": champion, "spell1Id": 4, "spell2Id": 32});
        let team: Vec<_> = game.ours.iter().enumerate().map(mate).collect();
        self.at(at + 0.1, Entry::Session(Some(json!({"localPlayerCellId": 0, "myTeam": team, "benchChampions": []}))));
        self.at(at + 4., Entry::Phase("GameStart".into()));
        self.at(at + 6., Entry::Phase("InProgress".into()));
        self.window(at + 6.);
        // loading: first nothing, then everyone's champion with a clock that stands still
        let mut waiting = game.live(0.02);
        waiting["events"]["Events"] = json!([]);
        for t in 6..20 {
            self.at(at + t as f64, Entry::Live((t > 10).then(|| waiting.clone())));
        }
        self.play(at + 20., game);
    }

    /// What the client answers from here on.
    pub fn client(&mut self, at: f64, game: &Game, locale: &str) {
        let replies = [
            ("/riotclient/region-locale", json!({ "locale": locale })),
            ("/lol-gameflow/v1/session", game.session()),
            ("/lol-summoner/v1/current-summoner", json!({"puuid": "made up", "summonerId": 1})),
            ("/lol-item-sets/v1/item-sets/1/sets", json!({"itemSets": []})),
            ("/lol-summoner/v1/current-summoner/rerollPoints", json!({"numberOfRolls": 1})),
        ];
        self.at(at, Entry::Connected);
        for (path, body) in replies {
            self.at(at, Entry::Got(path.into(), Some(body)));
        }
        self.at(at, Entry::Got("/lol-champ-select/v1/session".into(), None));
    }

    /// The game window opens, in front.
    pub fn window(&mut self, at: f64) {
        self.at(at, Entry::View(Some([0, 0, self.size.0, self.size.1, 96])));
        self.at(at, Entry::Front(true));
    }

    /// The game's own live data, once a second.
    pub fn play(&mut self, at: f64, game: &Game) {
        self.zero = at - game.from;
        let mut t = game.from;
        while t <= game.to {
            let quiet = game.gaps.iter().any(|g| t >= g.0 && t < g.1);
            self.on(t, Entry::Live((!quiet).then(|| game.live(t))));
            t += 1.;
        }
    }

    /// The match is over for the client too.
    pub fn end(&mut self, t: f64) {
        self.on(t, Entry::Live(None));
        self.on(t, Entry::View(None));
        self.on(t + 1., Entry::Phase("EndOfGame".into()));
        let side = self.px(480.);
        self.fill(t, (self.size.0 - side, self.size.1 - side, side, side), [0; 3]); // the minimap
    }

    // -------------------------------------------------------------- the screen

    /// Pixels at 1440p to pixels on this screen.
    fn px(&self, v: f64) -> i32 {
        (v * self.size.1 as f64 / 1440.).round() as i32
    }

    fn fill(&mut self, t: f64, (x, y, w, h): Rect, c: Rgb) {
        // small enough to be kept exactly
        for ty in (0..h).step_by(256) {
            for tx in (0..w).step_by(256) {
                let (tw, th) = ((w - tx).min(256), (h - ty).min(256));
                let px = [c[2], c[1], c[0], 255].repeat((tw * th) as usize);
                self.items.push((self.zero + t, Item::Draw((x + tx, y + ty, tw, th), px)));
            }
        }
    }

    /// Text centred on a dark box. The font stands in for the game's, so it has nothing to do with the app's own.
    fn write(&mut self, t: f64, text: &str, (cx, cy): (i32, i32), (w, h): (i32, i32), height: f32) {
        let font = FontRef::try_from_slice(include_bytes!("ChakraPetch-Bold.ttf")).unwrap();
        let scaled = font.as_scaled(PxScale::from(height));
        let mut glyphs = vec![];
        let mut width = 0.;
        for c in text.chars() {
            let id = scaled.glyph_id(c);
            assert!(id.0 != 0, "no letter {c} in the font");
            glyphs.push((id, width));
            width += scaled.h_advance(id);
        }
        assert!(width < w as f32, "{text} doesn't fit");
        let mut px = [DARK[2], DARK[1], DARK[0], 255].repeat((w * h) as usize);
        let (left, base) = ((w as f32 - width) / 2., (h as f32 + scaled.ascent() + scaled.descent()) / 2.);
        for (id, x) in glyphs {
            let glyph = id.with_scale_and_position(height, ab_glyph::point(left + x, base));
            let Some(shape) = font.outline_glyph(glyph) else { continue };
            let corner = shape.px_bounds().min;
            shape.draw(|gx, gy, cover| {
                let (x, y) = (corner.x as i32 + gx as i32, corner.y as i32 + gy as i32);
                if (0..w).contains(&x) && (0..h).contains(&y) {
                    let i = ((y * w + x) * 4) as usize;
                    for (k, p) in px[i..i + 3].iter_mut().enumerate() {
                        let (from, to) = (DARK[2 - k] as f32, LIGHT[2 - k] as f32);
                        *p = (from + (to - from) * cover.min(1.)) as u8;
                    }
                }
            });
        }
        self.items.push((self.zero + t, Item::Draw((cx - w / 2, cy - h / 2, w, h), px)));
    }

    fn card(&mut self, t: f64, place: usize, title: &str) {
        let (at, size) = ((self.px(CARD_X[place]), self.px(CARD_Y)), (self.px(420.), self.px(60.)));
        self.write(t, title, at, size, self.px(30.) as f32);
    }

    /// Three cards come up.
    pub fn offer(&mut self, t: f64, titles: [&str; 3]) {
        for (place, title) in titles.iter().enumerate() {
            self.card(t, place, title);
        }
    }

    /// One of them is rerolled.
    pub fn reroll(&mut self, t: f64, place: usize, title: &str) {
        self.card(t, place, title);
    }

    /// One is clicked, and the cards go away.
    pub fn take(&mut self, t: f64, place: usize) {
        self.click(t, CARD_X[place], CARD_Y + 60.);
        self.clear_cards(t + 0.3);
    }

    /// A left click, at a place on a 1440p screen.
    pub fn click(&mut self, t: f64, x: f64, y: f64) {
        self.on(t, Entry::Cursor(self.px(x), self.px(y)));
        self.on(t, Entry::Key(CLICK, true));
        self.on(t + 0.1, Entry::Key(CLICK, false));
    }

    /// The cards go away on their own.
    pub fn clear_cards(&mut self, t: f64) {
        for x in CARD_X {
            let (w, h) = (self.px(420.), self.px(60.));
            self.fill(t, (self.px(x) - w / 2, self.px(CARD_Y) - h / 2, w, h), [0; 3]);
        }
    }

    /// The minimap, with relics that come and go. `taken`: which one, and when.
    pub fn minimap(&mut self, from: f64, to: f64, taken: &[(usize, f64)]) {
        let (s, side, bottom, frame) = (self.px(429.), self.px(20.), self.px(22.), self.px(22.));
        let (x, y) = (self.size.0 - side - s, self.size.1 - bottom - s);
        self.fill(from, (x, y, s, s), GROUND);
        self.fill(from, (x - frame, y - frame, self.size.0 - x + frame, 2), GOLD);
        self.fill(from, (x - frame, y - frame, 2, self.size.1 - y + frame), GOLD);
        for (i, (u, v)) in RELICS.iter().enumerate() {
            let at = (x + (u * s as f64) as i32, y + (v * s as f64) as i32);
            let mut up = FIRST_UP[i];
            for (_, gone) in taken.iter().filter(|r| r.0 == i).chain([&(i, f64::MAX)]) {
                if up < to {
                    self.plus(up.max(from), at, GREEN);
                }
                if *gone < to {
                    self.plus(*gone, at, GROUND);
                }
                up = gone + RESPAWN;
            }
        }
    }

    fn plus(&mut self, t: f64, (cx, cy): (i32, i32), c: Rgb) {
        let (long, thick) = (self.px(9.), self.px(2.));
        self.fill(t, (cx - long / 2, cy, long, thick), c);
        self.fill(t, (cx, cy - long / 2, thick, long), c);
    }

    /// The scoreboard is held open and shows how long each relic takes. `taken` as for `minimap`.
    pub fn scoreboard(&mut self, t: f64, seconds: u32, taken: &[(usize, f64)]) {
        self.on(t, Entry::Key(TAB, true));
        for k in 0..seconds {
            let now = t + k as f64;
            for i in 0..4 {
                let ready = taken.iter().filter(|r| r.0 == i && r.1 <= now).map(|r| r.1 + RESPAWN).fold(FIRST_UP[i], f64::max);
                let left = (ready - now).max(0.).ceil() as u32; // measured: the game rounds up
                let text = if left > 0 { format!("{}:{:02}", left / 60, left % 60) } else { String::new() };
                self.timer(now, i, &text);
            }
        }
        let end = t + seconds as f64;
        self.on(end, Entry::Key(TAB, false));
        for i in 0..4 {
            let ((cx, cy), size) = self.timer_place(i);
            self.fill(end, (cx - size.0 / 2, cy - size.1 / 2, size.0, size.1), [0; 3]);
        }
    }

    /// What it says for one relic, as the text reader sees it.
    pub fn timer(&mut self, t: f64, relic: usize, text: &str) {
        let (at, size) = self.timer_place(relic);
        self.write(t, text, at, size, self.px(21.) as f32);
    }

    /// Measured in real matches: 63 apart, around a point right of the middle.
    fn timer_place(&self, relic: usize) -> ((i32, i32), (i32, i32)) {
        ((self.size.0 / 2 + self.px(20. + 63. * (relic as f64 - 1.5)), self.px(18.)), (self.px(60.), self.px(34.)))
    }

    /// What another scene draws from `t` on, for a match that goes on in another resolution.
    pub fn add(&mut self, other: Scene, t: f64) {
        let from = other.zero + t;
        self.items.extend(other.items.into_iter().filter(|i| i.0 >= from && (matches!(i.1, Item::Draw(..) | Item::Entry(Entry::Cursor(..) | Entry::Key(..))))));
    }

    /// Write it all down in order, without what the app decided: that's what the replay is for.
    pub fn save(mut self, path: &Path) {
        self.items.sort_by(|a, b| a.0.total_cmp(&b.0));
        let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        let header = Header { version: "made up".into(), started: BEGAN, screen: self.size, flipped: false };
        let mut out = Writer::new(file, &header).unwrap();
        out.file(0, "config.json", self.settings.to_string().as_bytes(), false).unwrap();
        for (name, body) in stats::files() {
            out.file(0, &name, body.to_string().as_bytes(), false).unwrap();
        }
        for (t, item) in self.items {
            let ms = (t * 1000.).round() as u32;
            match item {
                Item::Entry(e) => out.entry(ms, &e).unwrap(),
                Item::Draw(rect, px) => out.picture(ms, rect, &px, 0).unwrap(),
            }
        }
    }
}
