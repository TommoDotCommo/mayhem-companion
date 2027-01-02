//! Every page of the window, drawn in memory with made-up data at several sizes and looked over
//! (`look`), then a clicker with fixed dice that presses whatever it finds. No window opens, and
//! nothing outside a temporary folder is read or changed.
//!
//! `MAYHEM_PICTURES=<folder>` also saves every page as a picture, and what the clicker found
//! wrong. `MAYHEM_ONLY=<text>` keeps to pages with that in their name.
use super::*;
use crate::setup::{Found, WindowMode};
use crate::advisor::Offer;
use crate::board::{Board, Call, Row};
use crate::config::{data_dir, OTHER_DIR};
use crate::draft::{Call as Word, Dice, Verdict};
use crate::squad::{Mate, Squad};
use made_up::{account, BROKEN, FIRST, ODD, USUAL};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

mod look;
mod made_up;
mod shots;

const ANNIE: u32 = 1;
/// The smallest the window can be, how it opens, and maximised on a big screen; then two with larger text.
const SIZES: [(f32, f32, f32); 7] =
    [(980., 620., 1.), (1280., 820., 1.), (2560., 1392., 1.), (980., 620., 1.5), (1536., 816., 1.25), (980., 3600., 1.), (1280., 3600., 1.)]; // the tall ones show whole pages at once

/// Between two frames, in seconds: a few of them are enough for anything that moves to arrive.
const STEP: f64 = 0.15;

pub(super) fn home() -> &'static PathBuf {
    static HOME: OnceLock<PathBuf> = OnceLock::new();
    HOME.get_or_init(|| {
        const NAME: &str = "mayhem-window-test-";
        let dir = std::env::temp_dir().join(format!("{NAME}{}", std::process::id()));
        // nothing runs after the last test, so each run clears up after the ones before it
        for old in std::fs::read_dir(std::env::temp_dir()).unwrap().flatten() {
            let done = old.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|t| t.as_secs() > 3_600));
            if old.path() == dir || done && old.file_name().to_string_lossy().starts_with(NAME) {
                let _ = std::fs::remove_dir_all(old.path());
            }
        }
        made_up::write(&dir);
        OTHER_DIR.set(dir.clone()).expect("nothing else moves the data folder");
        dir
    })
}

fn pictures() -> Option<PathBuf> {
    std::env::var_os("MAYHEM_PICTURES").map(PathBuf::from)
}
fn wanted(name: &str) -> bool {
    std::env::var("MAYHEM_ONLY").map_or(true, |only| name.contains(&only))
}

struct Window {
    ctx: egui::Context,
    app: App,
    size: egui::Vec2,
    scale: f32,
    time: f64,
    events: Vec<egui::Event>,
    out: egui::FullOutput,
    canvas: Option<paint::Canvas>,
}

impl Window {
    /// `who` is the League account, `loaded` whether the statistics are there.
    fn new(who: char, loaded: bool, (w, h, scale): (f32, f32, f32)) -> Window {
        // moved first, then looked up
        let home = home();
        assert_eq!(&data_dir(), home);
        let cfg = Config::default();
        let data = if loaded { Data::new("http://127.0.0.1:9", 1e6) } else { Data::cached_in(home.join("nothing"), "http://127.0.0.1:9", 1.) };
        if loaded {
            data.meta().unwrap();
            data.items().unwrap();
            data.balance().unwrap();
        }
        let shared = SharedRef::default();
        shared.write().unwrap().history_account = account(who);
        let ctx = egui::Context::default();
        setup(&ctx);
        let mut app = App::new(cfg, data, shared, std::sync::mpsc::channel().0);
        app.practice.dice = Some(Dice(7));
        app.mark.line = Some(0);
        Window { ctx, app, size: vec2(w, h), scale, time: 0., events: vec![], out: Default::default(), canvas: pictures().map(|_| Default::default()) }
    }

    /// How big the window is in what everything in it is measured in.
    fn room(&self) -> egui::Vec2 {
        self.size / self.ctx.zoom_factor()
    }

    fn frame(&mut self) {
        self.time += STEP;
        let viewport = egui::ViewportInfo { native_pixels_per_point: Some(self.scale), focused: Some(true), ..Default::default() };
        let input = egui::RawInput {
            viewports: std::iter::once((egui::ViewportId::ROOT, viewport)).collect(),
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), self.room())),
            time: Some(self.time),
            events: std::mem::take(&mut self.events),
            focused: true,
            ..Default::default()
        };
        self.out = self.ctx.run(input, |ctx| self.app.draw(ctx));
        if let Some(c) = &mut self.canvas {
            c.update(&self.out.textures_delta);
        }
    }

    /// Until everything is loaded and in its place.
    fn settle(&mut self) {
        let mut calm = 0;
        for _ in 0..2_000 {
            self.frame();
            let making = matches!(self.app.shell.shared, Some(share::Shared::Making { .. }));
            if self.app.data.busy() || self.app.images.busy() || making {
                calm = 0;
                std::thread::sleep(Duration::from_millis(1));
            } else {
                calm += 1;
            }
            if calm > 3 {
                return;
            }
        }
        panic!("still loading");
    }

    fn problems(&self) -> Vec<String> {
        look::problems(&self.ctx, &self.out.shapes)
    }

    fn picture(&self, path: &std::path::Path) {
        let scale = self.scale * self.ctx.zoom_factor();
        let shapes = self.ctx.tessellate(self.out.shapes.clone(), scale);
        self.canvas.as_ref().unwrap().draw(&shapes, self.room(), scale).save(path).unwrap();
    }

    /// What can be clicked, front to back.
    fn targets(&self) -> Vec<Rect> {
        let screen = Rect::from_min_size(pos2(0., 0.), self.room());
        self.ctx.viewport(|v| {
            let all = v.this_pass.widgets.layers().flat_map(|(_, w)| w);
            all.filter(|w| w.enabled && w.sense.click).map(|w| w.interact_rect.intersect(screen)).filter(|r| r.width() > 2. && r.height() > 2.).collect()
        })
    }

    fn click(&mut self, at: egui::Pos2) {
        self.events.push(egui::Event::PointerMoved(at));
        self.frame();
        for pressed in [true, false] {
            self.events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            self.frame();
        }
    }

    fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        for pressed in [true, false] {
            self.events.push(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
            self.frame();
        }
    }
}

type Set = fn(&mut App);
struct Scene {
    name: &'static str,
    who: char,
    loaded: bool,
    set: Set,
}

fn champ_select(app: &mut App) {
    let mut s = app.shared.write().unwrap();
    (s.client, s.mayhem, s.phase) = (Client::Connected, Some(true), "ChampSelect".into());
    let trade = |id, champ, state: &str| Trade { id, champ, state: state.into() };
    s.champ_select = Some(ChampSelectState {
        my_champ: ANNIE,
        bench: vec![2008, 2080, 2093, 2117, 2064, 2002, 2003, 2004, 2005, 2006],
        teammates: vec![32, 222, 99, 40],
        bench_enabled: true,
        rerolls: Some(1),
        trades: vec![trade(1, 32, "RECEIVED"), trade(2, 222, "AVAILABLE"), trade(3, 99, "SENT")],
    });
    s.mastery = [(ANNIE, 12), (32, 3), (2008, 31)].into();
    s.import = Some(Import { champ: ANNIE, first: 0, ok: true });
}

fn in_game(app: &mut App) {
    let badge = |id: u32, name: &str, rank, call, why: &str, sure| Badge {
        note: String::new(),
        aug_id: id,
        name: name.into(),
        x: 0.,
        y: 0.,
        w: 0.,
        h: 0.,
        tier: Tier::A,
        wr: 0.538,
        delta: 0.03,
        round: Some(3),
        global: false,
        rank,
        kinds: vec!["AP".into(), "Cooldown".into()],
        verdict: Some(Verdict { call, why: why.into(), sure }),
        build: "bruiser".into(),
    };
    let row = |champ, me, level, gold, dead, score| Row { champ, me, level, gold, dead, score };
    let ours = vec![
        row(ANNIE, true, 18, 18_450, None, [17, 13, 32]),
        row(32, false, 11, 7_100, None, [2, 5, 16]),
        row(222, false, 10, 9_925, None, [11, 4, 6]),
        row(2_080, false, 10, 6_300, Some(4), [3, 7, 9]),
        row(2_093, false, 10, 5_400, None, [0, 4, 18]),
    ];
    let theirs = vec![
        row(86, false, 11, 7_900, None, [5, 4, 7]),
        row(51, false, 11, 10_350, Some(21), [12, 5, 4]),
        row(44, false, 10, 5_200, Some(14), [1, 6, 11]),
        row(145, false, 10, 6_800, Some(27), [4, 5, 6]),
        row(2_008, false, 9, 0, None, [0, 0, 0]),
    ];
    let meta = app.data.meta().unwrap();
    let kit = app.data.builds(ANNIE).unwrap();
    let mut s = app.shared.write().unwrap();
    (s.client, s.mayhem, s.phase, s.last_champ) = (Client::Connected, Some(true), "InProgress".into(), Some(ANNIE));
    let advice = [("Next buy", "Zhonya's Hourglass \u{b7} 3,250 gold, buy now"), ("Popular but below average", "Luden's Echo, Zhonya's Hourglass, Rabadon's Deathcap"), ("Possible \u{b7} +12.4 pts", "Soul Siphon + Jeweled Gauntlet"), ("Skills", "Q \u{2192} W \u{2192} E \u{b7} Lv 11 option R"), ("Skills that win more", "W \u{2192} Q \u{2192} E, +2.6 pts, played by 18%, maybe due to the build")];
    s.game = Some(GameState {
        champ: Some(ANNIE),
        level: 11,
        round: 3,
        next_up: "Augment 3 is next".into(),
        build: vec!["AP".into()],
        build_expected: true,
        builds: vec![(86, vec![3157, 3020, 6655]), (51, vec![])],
        advice: advice.map(|(a, b)| (a.into(), b.into())).into(),
        playing: Some(kit.playing(Some((1, 0.9)), crate::builds::Why::Imported, &[3157], None)),
        ..Default::default()
    });
    s.cards = vec![
        badge(1027, "Earthwake", Some((19, 71)), Word::Skip, "3.1 pts behind", 3),
        badge(1048, "Jeweled Gauntlet", Some((29, 71)), Word::Reroll, "Free \u{b7} 60% to beat the best", 2),
        badge(4_020, "Upgrade Sword of Blossoming Dawn", Some((2, 71)), Word::Take, "3.1 pts ahead", 3),
    ];
    for (i, b) in s.cards.iter_mut().enumerate() {
        (b.x, b.w) = (550. + 490. * i as f32, 300.); // where they'd be on a 1440p screen
    }
    s.matchup = Some(crate::matchup::build(&meta, &[ANNIE, 32, 222, 2_080, 2_093], &[86, 51, 44, 145, 2_008], Some(true)));
    let call = Call { push: true, down: 3, back: 14, target: Some("inhibitor turret".into()) };
    s.board = Some(Board { rows: [ours, theirs], inhibitors: vec![(false, 151), (true, 17)], call: Some(call) });
    s.squad = Squad {
        on: true,
        online: true,
        mates: vec![
            Mate { champ: 32, round: 3, offer: vec![(4_020, 2, 71), (4_022, 40, 71), (4_021, 12, 71)], picked: vec![1047] },
            Mate { champ: 222, round: 3, offer: vec![], picked: vec![1077, 1048] },
            Mate { champ: 2_080, round: 1, ..Default::default() },
        ],
    };
    let offer = |round, ids: [u32; 3], picked| Offer { round, choices: ids.map(|id| (id, "A 12/71".to_string())).into(), picked, ..Default::default() };
    s.scan_health = ScanHealth { start: 1., summary: "Windows OCR \u{b7} 2560\u{d7}1440 \u{b7} 3 cards \u{b7} 8 ms".into(), offers: vec![offer(1, [1027, 1048, 4_020], Some(1048)), offer(2, [1029, 1036, 3086], None)], ..Default::default() };
}

fn loading_screen(app: &mut App) {
    in_game(app);
    let mut s = app.shared.write().unwrap();
    (s.board, s.game, s.squad) = (None, None, Default::default());
    s.cards.clear();
    s.scan_health.offers.clear();
}

fn settings(app: &mut App, page: usize) {
    (app.tab, app.settings_page) = (Tab::Settings, page);
}
fn lab(app: &mut App, place: usize) {
    app.tab = Tab::Lab;
    app.lab.show(place);
}
fn planned(app: &mut App) {
    app.lab.plan = crate::config::Plan {
        name: "One shot, then run away before anybody notices".into(),
        champion: ANNIE,
        role: "Mage".into(),
        items: vec![6655, 3020, 4645, 3089, 3157],
        augments: vec![1048, 1077, 4_020, 1047],
    };
}
fn history(app: &mut App, page: usize) {
    app.load_history(true);
    app.tab = Tab::History;
    app.results.show(page);
}
fn search(app: &mut App, text: &str) {
    let mut finder = shell::Finder::default();
    finder.query = text.into();
    app.shell.finder = Some(finder);
}

fn first_steps(app: &mut App, window: Option<WindowMode>, good: bool) {
    app.cfg.first_steps = true;
    checked(app, window, good);
}
fn checked(app: &mut App, window: Option<WindowMode>, good: bool) {
    let reads = if good { Ok("English".into()) } else { Err("Windows can't read Korean yet, so cards aren't recognised. In Windows, open Settings, Time and language, Language and region, and add Korean. Then start a new match.".into()) };
    app.checks.set(Found { league: good.then(|| r"C:\Riot Games\League of Legends".into()), window, reads: Some(reads) });
}

fn scenes() -> Vec<Scene> {
    let s = |name, who, set| Scene { name, who, loaded: true, set };
    let bare = |name, set| Scene { name, who: FIRST, loaded: false, set };
    vec![
        s("home", USUAL, |_| {}),
        s("home with nothing", 'e', |_| {}),
        s("first steps", 'e', |a| first_steps(a, Some(WindowMode::Borderless), true)),
        s("first steps, to fix", 'e', |a| first_steps(a, Some(WindowMode::Fullscreen), false)),
        s("first steps, before a match", USUAL, |a| first_steps(a, None, true)),
        s("first steps, checking", 'e', |a| a.cfg.first_steps = true),
        s("news", USUAL, |a| a.show_news()),
        s("news, a small update", USUAL, |a| a.updated_from("0.22.0")),
        s("home after one match", FIRST, |a| a.shared.write().unwrap().client = Client::Connected),
        s("home with odd matches", ODD, |a| {
            let mut s = a.shared.write().unwrap();
            (s.client, s.update_ready) = (Client::Connected, "v0.99.0".into());
        }),
        s("champion select", USUAL, champ_select),
        s("champion select, another build first", USUAL, |a| {
            champ_select(a);
            a.build_style = (ANNIE, 1);
        }),
        s("champion select, import failed", USUAL, |a| {
            champ_select(a);
            a.shared.write().unwrap().import.as_mut().unwrap().ok = false;
        }),
        s("champion select without a pick", 'e', |a| {
            champ_select(a);
            let mut s = a.shared.write().unwrap();
            let cs = s.champ_select.as_mut().unwrap();
            (cs.my_champ, cs.rerolls, cs.trades) = (0, None, vec![]);
            cs.bench.clear();
            cs.teammates.clear();
        }),
        s("loading screen", USUAL, loading_screen),
        s("in game", USUAL, in_game),
        s("in game without cards", 'e', |a| {
            in_game(a);
            let mut s = a.shared.write().unwrap();
            s.cards.clear();
            s.scan_health.offers.clear();
            s.game.as_mut().unwrap().playing = None; // results for each build turned off
            (s.squad, s.matchup) = (Default::default(), None);
            let b = s.board.as_mut().unwrap();
            (b.call, b.inhibitors) = (None, vec![]);
        }),
        s("in game, build not clear yet", USUAL, |a| {
            in_game(a);
            let kit = a.data.builds(ANNIE).unwrap();
            let mut s = a.shared.write().unwrap();
            s.game.as_mut().unwrap().playing = Some(kit.playing(Some((3, 0.5)), crate::builds::Why::Common, &[], None));
            let new = &mut s.cards[1]; // a card nobody has figures for yet
            (new.wr, new.delta, new.rank) = (f64::NAN, f64::NAN, None);
        }),
        s("champions", USUAL, |a| a.tab = Tab::Champions),
        s("champions, none found", USUAL, |a| (a.tab, a.search) = (Tab::Champions, "zzzz".into())),
        s("champion page", USUAL, |a| a.show_champion(ANNIE)),
        s("champion page, every card", USUAL, |a| {
            a.show_champion(2_080);
            (a.all_augs, a.round) = (true, Some(4));
        }),
        s("champion page, no builds", USUAL, |a| {
            a.cfg.aramkit = false;
            a.show_champion(ANNIE);
        }),
        s("champion page, few games", ODD, |a| a.show_champion(2_029)),
        s("augments", USUAL, |a| a.tab = Tab::Augments),
        s("augment", USUAL, |a| a.show_augment(4_020)),
        s("augments, none starred", USUAL, |a| (a.tab, a.starred) = (Tab::Augments, true)),
        s("matches", USUAL, |a| history(a, 0)),
        s("matches, none", 'e', |a| history(a, 0)),
        s("matches, unreadable", BROKEN, |a| history(a, 0)),
        s("matches, first", FIRST, |a| history(a, 0)),
        s("matches, unknown champion", ODD, |a| history(a, 0)),
        s("matches, remake", ODD, |a| {
            history(a, 0);
            a.report_id = Some(9_999);
        }),
        s("matches, very long", ODD, |a| {
            history(a, 0);
            a.report_id = Some(9_998);
        }),
        s("matches, no date", ODD, |a| {
            history(a, 0);
            a.report_id = Some(9_997);
        }),
        s("matches, eleven cards", ODD, |a| {
            history(a, 0);
            a.report_id = Some(9_996);
        }),
        s("matches, one of everything", ODD, |a| {
            history(a, 0);
            a.report_id = Some(9_995);
        }),
        s("insights", USUAL, |a| history(a, 1)),
        s("insights, first", FIRST, |a| history(a, 1)),
        s("insights, odd", ODD, |a| history(a, 1)),
        s("practice", USUAL, |a| lab(a, lab::PRACTICE)),
        s("practice, no matches", 'e', |a| lab(a, lab::PRACTICE)),
        s("practice, made up", FIRST, |a| {
            a.load_history(true);
            lab(a, lab::PRACTICE);
            a.history_records[0].offers.clear();
        }),
        s("practice, some answers", USUAL, |a| {
            lab(a, lab::PRACTICE);
            a.practice.answered(&[(1048, true), (4_020, false), (1077, true), (1047, true), (1029, true)]);
        }),
        s("champions, one hardly played", USUAL, |a| (a.tab, a.search, a.sort) = (Tab::Champions, "fi".into(), ChampSort::Name)),
        s("champions, by tier with one hardly played", USUAL, |a| (a.tab, a.search) = (Tab::Champions, "fi".into())),
        s("champions table", USUAL, |a| (a.tab, a.cfg.champion_table) = (Tab::Champions, true)),
        s("goals", USUAL, |a| a.tab = Tab::Challenges),
        s("goals, none", FIRST, |a| a.tab = Tab::Challenges),
        s("goals, all done", ODD, |a| a.tab = Tab::Challenges),
        s("patch", USUAL, |a| a.tab = Tab::Changes),
        s("patch, augments", USUAL, |a| (a.tab, a.change_group) = (Tab::Changes, 1)),
        s("patch, items", USUAL, |a| (a.tab, a.change_group) = (Tab::Changes, 2)),
        s("planner, empty", USUAL, |a| lab(a, lab::PLANNER)),
        s("planner", USUAL, |a| {
            planned(a);
            lab(a, lab::PLANNER);
        }),
        s("planner, one augment", USUAL, |a| {
            planned(a);
            a.lab.plan.augments.truncate(1);
            lab(a, lab::ODDS);
        }),
        s("presets, none", USUAL, |a| lab(a, lab::PRESETS)),
        s("presets", USUAL, |a| {
            planned(a);
            let anyone = crate::config::Plan { champion: 0, role: "Mage".into(), ..a.lab.plan.clone() };
            a.cfg.plans = vec![a.lab.plan.clone(), anyone, crate::config::Plan { name: "Items".into(), augments: vec![], ..a.lab.plan.clone() }];
            lab(a, lab::PRESETS);
        }),
        s("champion page, presets", USUAL, |a| {
            planned(a);
            a.cfg.plans = vec![a.lab.plan.clone(); 2];
            a.show_champion(ANNIE);
        }),
        s("odds", USUAL, |a| {
            planned(a);
            lab(a, lab::ODDS);
        }),
        s("collection", USUAL, |a| lab(a, lab::COLLECTION)),
        s("collection, odd", ODD, |a| lab(a, lab::COLLECTION)),
        s("collection, none", 'e', |a| lab(a, lab::COLLECTION)),
        s("collection, this session", USUAL, |a| {
            a.lab.period = 1;
            lab(a, lab::COLLECTION);
        }),
        s("settings 0", USUAL, |a| settings(a, 0)),
        s("settings 1", USUAL, |a| settings(a, 1)),
        s("settings 2", USUAL, |a| settings(a, 2)),
        s("settings 3", USUAL, |a| {
            a.cfg.voice = true;
            settings(a, 3);
        }),
        s("settings 4", USUAL, |a| {
            a.cfg.stream = true;
            a.shared.write().unwrap().stream = Ok("http://127.0.0.1:4717/".into());
            settings(a, 4);
        }),
        s("settings 5", USUAL, |a| settings(a, 5)),
        s("settings 6", USUAL, |a| settings(a, 6)),
        s("settings 7", USUAL, |a| {
            a.shared.write().unwrap().update_status = "Couldn't check for updates: https://api.github.com/repos/TommoDotCommo/mayhem-companion/releases/latest: status code 503".into();
            settings(a, 7);
        }),
        s("settings 8", USUAL, |a| {
            checked(a, Some(WindowMode::Borderless), true);
            a.shared.write().unwrap().scan_health.missing = "Cards are read with English text recognition, which misses some titles. In Windows, open Settings, Time and language, Language and region, and add German for better results.".into();
            settings(a, 8);
        }),
        s("settings 9", USUAL, |a| settings(a, 9)),
        s("settings, searched", USUAL, |a| {
            settings(a, 9);
            a.settings_query = "relic".into();
        }),
        s("settings, not found", USUAL, |a| {
            settings(a, 9);
            a.settings_query = "zzzz".into();
        }),
        s("settings, one picked out", USUAL, |a| a.open_hit(shell::Hit::Setting(settings::FIND.iter().position(|f| f.0 == "Inhibitor timers").unwrap()))),
        s("search", USUAL, |a| search(a, "")),
        s("search, found", USUAL, |a| search(a, "an")),
        s("search, nothing found", USUAL, |a| search(a, "a name that no champion, augment or page has ever had, or will")),
        s("shared", USUAL, |a| a.share(Default::default())),
        s("message", USUAL, |a| a.notify("Saved 25 screenshots and the log to C:\\Users\\somebody\\AppData\\Local\\AramOverlay\\mayhem-diagnostics.zip")),
        bare("no statistics", |_| {}),
        bare("no statistics, matches", |a| history(a, 0)),
        bare("no statistics, goals", |a| a.tab = Tab::Challenges),
        bare("no statistics, settings", |a| settings(a, 0)),
    ]
}

#[test]
fn every_page_looks_right() {
    home();
    let mut wrong = vec![];
    for (i, size) in SIZES.into_iter().enumerate() {
        let skip = std::env::var("MAYHEM_SIZE").is_ok_and(|n| n != i.to_string());
        for s in scenes().into_iter().filter(|s| !skip && wanted(s.name)) {
            let mut w = Window::new(s.who, s.loaded, size);
            (s.set)(&mut w.app);
            w.settle();
            if let Some(dir) = pictures() {
                w.picture(&dir.join(format!("{i} {}.png", s.name)));
            }
            let empty = !written(&w).iter().any(|(_, y)| *y > shell::BAR);
            let problems = w.problems().into_iter().chain(empty.then(|| "nothing on the page".into()));
            wrong.extend(problems.map(|p| format!("{} at {}x{}: {p}", s.name, size.0, size.1)));
        }
    }
    assert!(wrong.is_empty(), "{} problems\n{}", wrong.len(), wrong.join("\n"));
}

/// With names of every length, and with nothing to say.
#[test]
fn pictures_to_share_look_right() {
    let mut wrong = vec![];
    for who in [USUAL, ODD, 'e'] {
        let mut w = Window::new(who, true, SIZES[1]);
        w.app.tab = Tab::History;
        w.settle();
        let (meta, games) = (w.app.data.meta().unwrap(), &w.app.history_records);
        let more = vec![("119 of 239".into(), "augments played".into()), ("14 of 41".into(), "pairs completed".into()), ("12".into(), "sets completed".into())];
        let all = share::Card::of_all("My collection", games, &meta, more);
        let each = games.iter().take(8).map(|g| (format!("match {}", g.game_id), share::Card::of_match(g, Some(&meta), true)));
        for (name, card) in each.chain([("collection".into(), all)]) {
            let (ctx, canvas, shapes) = card.laid_out(1.);
            wrong.extend(look::problems(&ctx, &shapes).into_iter().map(|p| format!("{who} {name}: {p}")));
            if let Some(dir) = pictures() {
                canvas.draw(&ctx.tessellate(shapes, 1.), share::SIZE, 1.).save(dir.join(format!("share {who} {name}.png"))).unwrap();
            }
        }
    }
    assert!(wrong.is_empty(), "{} problems\n{}", wrong.len(), wrong.join("\n"));
}

/// Bigger only where there's room, so a page never gets less than it has in the smallest window.
#[test]
fn everything_is_bigger_when_there_is_room() {
    home();
    for (size, bigger) in [((980., 620., 1.), 1.), ((1280., 820., 1.), 1.2), ((1280., 660., 1.), 1.05), ((2560., 1392., 1.), 1.2)] {
        let mut w = Window::new(USUAL, true, size);
        w.settle();
        assert_eq!(w.ctx.zoom_factor(), bigger, "{size:?}");
        assert!(w.room().x >= SMALLEST.x && w.room().y >= SMALLEST.y);
        // and back again
        w.size = SMALLEST;
        w.settle();
        assert_eq!(w.ctx.zoom_factor(), 1.);
    }
}

/// What was copied since then would be lost.
#[test]
fn a_picture_nobody_waits_for_is_not_copied() {
    home();
    let mut w = Window::new(USUAL, true, SIZES[1]);
    let mut share = |closed: bool| {
        w.app.share(Default::default());
        let Some(share::Shared::Making { made, _wanted }) = w.app.shell.shared.take() else { panic!() };
        let _still = (!closed).then_some(_wanted);
        made.recv().unwrap().is_ok()
    };
    assert_eq!((share(false), share(true)), (true, false));
}

/// Everything written in the window, and how far down.
fn written(w: &Window) -> Vec<(String, f32)> {
    fn add(s: &egui::Shape, out: &mut Vec<(String, f32)>) {
        match s {
            egui::Shape::Vec(all) => all.iter().for_each(|s| add(s, out)),
            egui::Shape::Text(t) => out.push((t.galley.text().into(), t.pos.y)),
            _ => {}
        }
    }
    let mut out = vec![];
    w.out.shapes.iter().for_each(|s| add(&s.shape, &mut out));
    out
}
fn words(w: &Window) -> Vec<String> {
    written(w).into_iter().map(|t| t.0).collect()
}

/// All of it is drawn again for the smallest thing that moves, so that's only done when there's something new.
#[test]
fn a_page_is_drawn_no_more_often_than_it_changes() {
    home();
    for s in scenes().into_iter().filter(|s| ["champions", "champion page", "in game", "home", "matches", "settings 9", "no statistics"].contains(&s.name)) {
        let mut w = Window::new(s.who, s.loaded, SIZES[1]);
        w.ctx.style_mut(|s| s.animation_time = 0.08); // whatever Windows is set to
        (s.set)(&mut w.app);
        w.settle();
        (0..30).for_each(|_| w.frame());
        let (from, mut frames) = (w.time, 0);
        while w.time < from + 3. {
            let wait = w.out.viewport_output[&egui::ViewportId::ROOT].repaint_delay.as_secs_f64();
            w.time += wait.clamp(1. / 60., 10.) - STEP; // which a frame adds
            w.frame();
            frames += 1;
        }
        println!("{}: {frames}", s.name);
        assert!(frames as f64 <= 3. * crate::art::RATE + 2., "{}: {frames} times in 3 seconds", s.name);
    }
}

/// The sticker under the name goes through its lines by itself, or when it's clicked.
#[test]
fn the_sticker_says_something_else_now_and_then() {
    use crate::face::{LINES, TAGLINE};
    home();
    let says = |w: &Window| words(w).into_iter().filter(|t| LINES.contains(&t.as_str())).collect::<Vec<_>>();
    let mut w = Window::new('e', true, SIZES[1]);
    w.ctx.style_mut(|s| s.animation_time = 0.08); // whatever Windows is set to
    w.app.mark.line = None;
    w.settle();
    assert_eq!(says(&w), [TAGLINE], "what it is comes first");
    let wait = |w: &mut Window| (0..90).for_each(|_| w.frame());
    wait(&mut w);
    assert_eq!(says(&w), [LINES[1]]);
    // not while the pointer is on it, and a click is quicker
    let name = w.targets().into_iter().find(|r| r.width().min(r.height()) > 100.).expect("the name");
    w.click(name.center());
    assert_eq!(says(&w), [LINES[2]]);
    wait(&mut w);
    assert_eq!(says(&w), [LINES[2]]);
    // after the last one it starts over
    w.app.mark.line = Some(LINES.len() - 1);
    w.click(name.center());
    assert_eq!(says(&w), [TAGLINE]);
    // it takes a few clicks in a row, and then it's had enough
    let says_so = |w: &Window| words(w).into_iter().find(|t| crate::face::POKED.iter().any(|p| p.0 == t));
    for (i, (line, _)) in crate::face::POKED.into_iter().enumerate() {
        (0..if i == 0 { 3 } else { 1 }).for_each(|_| w.click(name.center()));
        assert_eq!(says_so(&w).as_deref(), Some(line));
    }
    (0..5).for_each(|_| w.frame());
    assert!(w.app.mark.mood > 0.99, "{}", w.app.mark.mood);
    wait(&mut w);
    assert_eq!((says_so(&w), says(&w).len()), (None, 1));
    assert!(w.app.mark.mood < 0.6, "{}", w.app.mark.mood);
    w.app.mark.line = Some(0);
    // and with animations turned off, only when it's clicked
    w.events.push(egui::Event::PointerMoved(pos2(5., 5.)));
    w.ctx.style_mut(|s| s.animation_time = 0.);
    wait(&mut w);
    assert_eq!(says(&w), [TAGLINE]);
    w.click(name.center());
    assert_eq!(says(&w), [LINES[1]]);
}

/// Each line of it fits under the name, beside your last match and before there are any.
#[test]
fn everything_the_sticker_says_fits() {
    use crate::face::LINES;
    fn sticker(s: &egui::Shape) -> Option<(Rect, Rect)> {
        let egui::Shape::Vec(all) = s else { return None };
        match &all[..] {
            [egui::Shape::Path(edge), egui::Shape::Text(t)] if LINES.contains(&t.galley.text()) => Some((Rect::from_points(&edge.points), t.visual_bounding_rect())),
            _ => all.iter().find_map(sticker),
        }
    }
    home();
    for who in ['e', USUAL] {
        for size in &SIZES[..5] {
            let mut w = Window::new(who, true, *size);
            for (i, line) in LINES.iter().enumerate() {
                w.app.mark.line = Some(i);
                w.settle();
                let (around, says) = w.out.shapes.iter().find_map(|s| Some((s.clip_rect, sticker(&s.shape)?))).map(|(clip, (edge, text))| (clip.contains_rect(edge), edge.contains_rect(text))).expect("a sticker");
                assert!(around && says, "{line:?} at {size:?}: in the window {around}, on the sticker {says}");
                assert_eq!(w.problems(), Vec::<String>::new(), "{line:?} at {size:?}");
            }
        }
    }
}

/// The first steps go away for good, and the last match comes back.
#[test]
fn done_with_the_first_steps() {
    home();
    let mut w = Window::new(USUAL, true, SIZES[1]);
    first_steps(&mut w.app, Some(WindowMode::Borderless), true);
    w.settle();
    assert!(words(&w).iter().any(|t| t == "You're all set"));
    let (ctx, size) = (w.ctx.clone(), w.room());
    click_text(&ctx, size, "Done", |ctx| w.app.draw(ctx));
    w.settle();
    assert!(!w.app.cfg.first_steps && !Config::load().first_steps);
    assert!(words(&w).iter().any(|t| t == "Recent form") && !words(&w).iter().any(|t| t == "Window mode"));
}

/// Builds go to the shop by themselves, so there's only an import button when they didn't.
#[test]
fn builds_say_they_were_imported() {
    home();
    let mut w = Window::new(USUAL, true, SIZES[1]);
    champ_select(&mut w.app);
    let mut shows = |auto, import, style| {
        w.app.cfg.import_item_set = auto;
        w.app.build_style = (ANNIE, style);
        w.app.shared.write().unwrap().import = import;
        w.settle();
        let all = words(&w);
        ["Importing", "✓ Auto-imported", "✓ Imported", "First in shop", "Put first", "Import failed", "Try again", "Import to client"].into_iter().filter(|t| all.iter().any(|x| x == t)).collect::<Vec<_>>()
    };
    let sent = |ok| Some(Import { champ: ANNIE, first: 0, ok });
    assert_eq!(shows(true, None, 0), ["Importing"]);
    assert_eq!(shows(true, sent(true), 0), ["✓ Auto-imported", "First in shop"]);
    assert_eq!(shows(true, sent(true), 1), ["✓ Auto-imported", "Put first"]);
    assert_eq!(shows(true, sent(false), 0), ["Import failed", "Try again"]);
    assert_eq!(shows(false, None, 0), ["Import to client"]);
    assert_eq!(shows(false, sent(true), 0), ["✓ Imported", "First in shop"]);
    // what's known about another champion says nothing about this one
    assert_eq!(shows(true, Some(Import { champ: 32, first: 0, ok: true }), 0), ["Importing"]);
}

/// Practice is in the Lab, also for whoever comes from Home.
#[test]
fn home_leads_to_practice() {
    home();
    let mut w = Window::new(USUAL, true, SIZES[1]);
    w.settle();
    let (ctx, size) = (w.ctx.clone(), w.room());
    click_text(&ctx, size, "Practise picks", |ctx| w.app.draw(ctx));
    w.settle();
    assert!(w.app.tab == Tab::Lab && words(&w).iter().any(|t| t == "Your score"));
}

/// The window opens by itself in champion select, which is no time to read.
#[test]
fn news_waits_for_the_match() {
    home();
    let mut w = Window::new(USUAL, true, SIZES[1]);
    let shown = |w: &Window| words(w).iter().any(|t| t == "What's new");
    champ_select(&mut w.app);
    w.app.updated_from("0.14.0");
    w.settle();
    assert!(!shown(&w));
    *w.app.shared.write().unwrap() = Default::default();
    w.settle();
    assert!(shown(&w));
    w.key(egui::Key::Escape, Default::default());
    w.settle();
    assert!(!shown(&w));
}

/// Searching for a setting leads to a page that has it, by that name.
#[test]
fn every_setting_that_can_be_found_is_there() {
    home();
    let mut w = Window::new(USUAL, true, (1280., 3600., 1.));
    w.app.cfg.voice = true;
    for (i, (name, _, page)) in settings::FIND.iter().enumerate() {
        w.app.open_hit(shell::Hit::Setting(i));
        w.settle();
        assert_eq!(w.app.settings_page, *page);
        assert!(words(&w).iter().any(|t| t == name), "{name:?} isn't on page {page}");
    }
}

/// The last things done, printed when something breaks.
struct Trail(Vec<String>);
impl Drop for Trail {
    fn drop(&mut self) {
        if std::thread::panicking() {
            println!("before that: {}", self.0.join(", "));
        }
    }
}

fn wander(name: &str, seed: u64, steps: usize) -> Vec<String> {
    home();
    let s = scenes().into_iter().find(|s| s.name == name).expect("a scene");
    let mut w = Window::new(s.who, s.loaded, SIZES[seed as usize % 2]);
    (s.set)(&mut w.app);
    w.settle();
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15 ^ seed);
    let mut trail = Trail(vec![name.into()]);
    let mut wrong = vec![];
    for _ in 0..steps {
        let targets = w.targets();
        let did = match dice.below(100) {
            0..=74 if !targets.is_empty() => {
                let at = targets[dice.below(targets.len())].center();
                w.click(at);
                format!("click {:.0},{:.0}", at.x, at.y)
            }
            75..=84 => {
                let at = (w.room() * vec2(dice.next() as f32, dice.next() as f32)).to_pos2();
                let by = 400. - 1_000. * dice.next() as f32;
                w.events.push(egui::Event::PointerMoved(at));
                w.frame();
                w.events.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0., by), modifiers: Default::default() });
                format!("scroll {by:.0}")
            }
            85..=89 => {
                let text = ["a", "an", "zz", "\u{e9}", "MAY1-abc", "a b"][dice.below(6)];
                w.events.push(egui::Event::Text(text.into()));
                format!("type {text:?}")
            }
            90..=96 => {
                use egui::{Key::*, Modifiers as M};
                let (key, with) = [(Escape, M::NONE), (Enter, M::NONE), (ArrowDown, M::NONE), (ArrowUp, M::NONE), (K, M::CTRL), (ArrowLeft, M::ALT), (Slash, M::NONE), (Num1, M::NONE), (Tab, M::NONE)][dice.below(9)];
                w.key(key, with);
                format!("press {key:?}")
            }
            _ => {
                let size = SIZES[dice.below(3)];
                w.size = vec2(size.0, size.1);
                format!("resize to {}", size.0)
            }
        };
        trail.0.push(did);
        w.settle();
        for p in w.problems() {
            if !wrong.iter().any(|(old, _)| *old == p) {
                if let Some(dir) = pictures() {
                    w.picture(&dir.join(format!("found, {name} {}.png", wrong.len())));
                }
                wrong.push((p, format!("{:?}, after {}", w.app.tab, trail.0[trail.0.len().saturating_sub(4)..].join(", "))));
            }
        }
    }
    wrong.into_iter().map(|(p, at)| format!("{name}: {p} ({at})")).collect()
}

/// Press everything, from several places at once.
#[test]
fn nothing_breaks_when_everything_is_pressed() {
    home();
    let from = ["home", "champion select", "in game", "champion page", "augments", "matches", "matches, unknown champion", "insights", "goals", "goals, all done", "planner", "odds", "settings 9", "settings 8", "settings, searched", "practice", "patch", "no statistics", "presets", "collection", "first steps, to fix", "news", "practice, some answers"];
    let steps = std::env::var("MAYHEM_STEPS").ok().and_then(|n| n.parse().ok()).unwrap_or(150);
    let runs: Vec<_> = from.into_iter().enumerate().filter(|(_, name)| wanted(name)).map(|(i, name)| std::thread::spawn(move || wander(name, i as u64, steps))).collect();
    let wrong: Vec<_> = runs.into_iter().flat_map(|r| r.join().expect("the window broke")).collect();
    assert!(wrong.is_empty(), "{} problems\n{}", wrong.len(), wrong.join("\n"));
}
