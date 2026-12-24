//! Whole made-up matches, played through the real app with `--replay`. Everything it decides is
//! compared with `expected/<match>.txt`, and a few rules hold for every match.
//!
//! When a change in behaviour is intended, look over what the test prints and copy the new lists
//! from `target/<target>/<profile>/matches` to `tests/matches/expected`.
#![cfg(windows)]

mod scene;
mod stats;

use mayhem_companion::builds::{Builds, Source};
use mayhem_companion::tape::Entry;
use scene::{Game, Scene};
use serde_json::json;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const WQHD: (i32, i32) = (2560, 1440);
const FULL_HD: (i32, i32) = (1920, 1080);

/// One decision: seconds since the recording began, kind and text.
type Did = (u32, String, String);

/// Next to the tests: not a path from build time, which another PC doesn't have.
fn built() -> PathBuf {
    std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().into()
}

/// Play a scene through the app and return the lines it decided.
fn replay(name: &str, scene: Scene) -> Vec<String> {
    let dir = built().join("matches").join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let recording = dir.join("match.rec");
    scene.save(&recording);
    // the app unpacks into the temporary folder and leaves its log there
    let mut app = Command::new(built().join("mayhem-companion.exe"))
        .arg("--replay")
        .arg(&recording)
        .env("ARAM_DEBUG", "1")
        .env("TMP", &dir)
        .env("TEMP", &dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("mayhem-companion.exe is built along with the tests");
    let began = Instant::now();
    while app.try_wait().unwrap().is_none() {
        if began.elapsed() > Duration::from_secs(300) {
            let _ = app.kill();
            panic!("{name}: the replay got stuck");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let report = std::fs::read_to_string(recording.with_extension("txt")).unwrap_or_default();
    let homes = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path().join("overlay.log"));
    let log: String = homes.filter_map(|p| std::fs::read_to_string(p).ok()).collect();
    let errors: Vec<_> = log.lines().filter(|l| l.contains(" ERROR ")).collect();
    assert!(errors.is_empty(), "{name}: {errors:#?}");
    let Some((_, decided)) = report.split_once("Everything the replay decided:\n") else {
        panic!("{name}: the app stopped halfway\n{report}\n{log}");
    };
    let decided = decided.lines().filter(|l| !l.trim().is_empty()).map(|l| l.trim_end().to_string()).collect();
    let _ = std::fs::remove_dir_all(&dir);
    decided
}

fn parse(line: &str) -> Did {
    let (time, rest) = line.trim_start().split_once("  ").expect("time");
    let (minutes, seconds) = time.split_once(':').unwrap();
    let (kind, text) = rest.split_once(": ").expect("kind");
    (minutes.parse::<u32>().unwrap() * 60 + seconds.parse::<u32>().unwrap(), kind.into(), text.into())
}

/// `over`: when the match had ended, in seconds since the recording began.
fn check(name: &str, expected: &str, scene: Scene, over: &[(u32, u32)]) {
    let (checks, lines): (Vec<_>, Vec<_>) = replay(name, scene).into_iter().partition(|l| l.contains("  relic check: "));
    for l in &checks {
        let off = l.rsplit_once('(').and_then(|(_, n)| n.trim_end_matches(')').parse::<f64>().ok());
        assert!(off.is_some_and(|n| n.abs() < 1.5), "{name}: a relic timer is wrong: {l}");
    }
    let text = lines.join("\n") + "\n";
    std::fs::write(built().join("matches").join(format!("{name}.txt")), &text).unwrap();

    let all: Vec<Did> = lines.iter().map(|l| parse(l)).collect();
    let of = |kind: &'static str| all.iter().filter(move |d| d.1 == kind);
    for (from, to) in over {
        let late: Vec<_> = all.iter().filter(|d| d.0 > *from && d.0 < *to && d.1 != "cards" && d.2 != "over" && d.2 != "alive").collect();
        assert!(late.is_empty(), "{name}: after the match had ended: {late:#?}");
    }
    let said: Vec<_> = of("voice").collect();
    for (i, a) in said.iter().enumerate() {
        let again = said[i + 1..].iter().find(|b| b.2 == a.2 && b.0 < a.0 + 10);
        assert!(again.is_none(), "{name}: said twice: {a:?}, {again:?}");
    }
    let mut open = false;
    for d in &all {
        match d.1.as_str() {
            "cards" => open = d.2 != "none",
            "voice" if open => {
                let about_cards = ["Take ", "Keep ", "Reroll ", "Close call"].iter().any(|s| d.2.starts_with(s));
                assert!(about_cards, "{name}: said while cards were up: {d:?}");
            }
            _ => {}
        }
    }
    assert!(!open, "{name}: cards were still shown at the end");

    let expected = expected.replace('\r', "");
    if text != expected {
        let mut changes = String::new();
        let (old, new): (Vec<_>, Vec<_>) = (expected.lines().collect(), text.lines().collect());
        for l in old.iter().filter(|l| !new.contains(l)) {
            changes += &format!("- {l}\n");
        }
        for l in new.iter().filter(|l| !old.contains(l)) {
            changes += &format!("+ {l}\n");
        }
        panic!("{name}: the app decided something else than before\n{changes}\nAll of it:\n{text}");
    }
}

macro_rules! check {
    ($name:ident, $scene:expr, $over:expr) => {
        check(stringify!($name), include_str!(concat!("expected/", stringify!($name), ".txt")), $scene, $over)
    };
}

/// Everything that normally happens: four offers, relics, two leads, both inhibitors, a win.
#[test]
fn a_whole_match() {
    let game = Game {
        deaths: vec![
            (5, 300., 24.), (6, 302., 26.), (8, 303., 25.), // a push
            (1, 500., 30.), (2, 501., 31.), (3, 503., 32.), // time to back off
            (0, 615., 35.), (7, 640., 20.), (5, 760., 30.), (6, 761., 30.), (9, 763., 30.),
        ],
        fallen: vec![
            (200., false, "TurretKilled"), (325., false, "TurretKilled"), (330., false, "InhibKilled"), (520., true, "InhibKilled"),
            (615., false, "InhibRespawningSoon"), (630., false, "InhibRespawned"),
        ],
        to: 840.,
        result: Some((831., "Win")),
        ..Default::default()
    };
    let taken = [(1, 160.), (2, 171.), (0, 215.), (3, 220.), (1, 262.), (2, 400.), (1, 560.)];
    let mut s = Scene::new(WQHD);
    s.start(0., &game, "en_US");
    s.offer(8., ["Erosion", "Infernal Soul", "Homeguard"]);
    s.reroll(14., 0, "Typhoon");
    s.reroll(17., 1, "Ice Cold");
    s.take(24., 2);
    s.offer(245., ["It's Critical", "Quickstep", "BEES!!!"]);
    s.take(256., 0);
    s.offer(486., ["Goliath", "Omni Soul", "Tap Dancer"]);
    s.reroll(490., 2, "Earthwake");
    s.take(496., 1);
    s.offer(725., ["First-Aid Kit", "Don't Blink", "Light 'Em Up!"]);
    s.clear_cards(740.); // chosen with the keyboard: no click to see
    s.minimap(60., 840., &taken);
    s.scoreboard(180., 3, &taken[..2]);
    s.scoreboard(280., 3, &taken[..5]);
    s.timer(281., 1, "til"); // the reader can take "1:11" for this, and that relic isn't back
    s.end(842.);
    check!(a_whole_match, s, &[(852, 9999)]);
}

/// From the other side, on a smaller screen, and lost.
#[test]
fn red_side_defeat() {
    let game = Game {
        red: true,
        deaths: vec![(0, 200., 15.), (1, 201., 16.), (2, 204., 18.), (3, 205., 18.), (4, 380., 25.), (0, 381., 25.), (3, 383., 26.)],
        fallen: vec![(207., true, "TurretKilled"), (390., true, "TurretKilled"), (395., true, "InhibKilled")],
        to: 440.,
        result: Some((432., "Lose")),
        ..Default::default()
    };
    let taken = [(2, 130.), (3, 190.)];
    let mut s = Scene::new(FULL_HD);
    s.start(0., &game, "en_GB");
    s.offer(8., ["Eureka", "Mad Scientist", "Symphony of War"]);
    s.take(20., 1);
    s.offer(250., ["Shrink Ray", "Terror", "Soul Siphon"]);
    s.take(262., 2);
    s.minimap(60., 440., &taken);
    s.scoreboard(150., 3, &taken[..1]);
    s.end(441.);
    check!(red_side_defeat, s, &[(453, 9999)]);
}

/// Someone never loads in and everyone goes home after three minutes, with cards still open.
#[test]
fn a_remake() {
    let game = Game { to: 185., ..Default::default() };
    let mut s = Scene::new(WQHD);
    s.start(0., &game, "en_US");
    s.offer(8., ["Erosion", "Typhoon", "Homeguard"]);
    s.end(186.);
    check!(a_remake, s, &[(207, 9999)]);
}

/// A surrender, and straight into the next match with another champion.
#[test]
fn one_match_after_another() {
    let first = Game {
        deaths: vec![(5, 170., 40.), (6, 171., 40.), (7, 172., 40.)],
        fallen: vec![(150., false, "TurretKilled"), (160., false, "TurretKilled"), (165., false, "InhibKilled")],
        to: 184.,
        result: Some((180., "Win")),
        ..Default::default()
    };
    let second = Game { id: 78, ours: [22, 32, 222, 99, 40], deaths: vec![(8, 130., 20.), (9, 131., 20.)], to: 160., ..Default::default() };
    let mut s = Scene::new(WQHD);
    s.start(0., &first, "en_US");
    s.offer(8., ["Erosion", "Typhoon", "Homeguard"]);
    s.take(15., 1);
    s.minimap(20., 184., &[(1, 120.)]);
    s.end(185.);
    s.start(240., &second, "en_US");
    s.offer(8., ["Firebrand", "Recursion", "Ok Boomerang"]);
    s.take(15., 0);
    s.minimap(20., 160., &[]);
    s.end(161.);
    check!(one_match_after_another, s, &[(201, 240), (423, 9999)]);
}

/// The connection drops in the middle of a push with cards open, and comes back.
#[test]
fn a_reconnect() {
    let game = Game {
        deaths: vec![(5, 300., 24.), (6, 302., 26.), (8, 303., 60.), (9, 340., 25.), (7, 341., 25.)],
        gaps: vec![(306., 336.)],
        to: 400.,
        ..Default::default()
    };
    let taken = [(1, 280.)];
    let mut s = Scene::new(WQHD);
    s.start(0., &game, "en_US");
    s.minimap(60., 400., &taken);
    s.offer(301., ["Goliath", "Omni Soul", "Tap Dancer"]);
    s.on(306.5, Entry::View(None));
    s.clear_cards(307.);
    s.on(310., Entry::Phase("Reconnect".into()));
    s.window(334.);
    s.on(335., Entry::Phase("InProgress".into()));
    s.end(401.);
    check!(a_reconnect, s, &[(422, 9999)]);
}

/// The client crashes and restarts while the match goes on.
#[test]
fn the_client_restarts() {
    let game = Game { deaths: vec![(5, 200., 30.), (6, 202., 30.), (7, 300., 25.), (8, 301., 25.)], to: 360., ..Default::default() };
    let mut s = Scene::new(WQHD);
    s.start(0., &game, "en_US");
    s.minimap(60., 360., &[(1, 150.), (2, 290.)]);
    s.offer(8., ["Erosion", "Typhoon", "Homeguard"]);
    s.take(15., 1);
    s.on(210., Entry::Disconnected);
    s.client(20. + 250., &game, "en_US");
    s.on(250.5, Entry::Phase("InProgress".into()));
    s.offer(310., ["Goliath", "Omni Soul", "Tap Dancer"]);
    s.take(322., 0);
    s.end(361.);
    check!(the_client_restarts, s, &[(382, 9999)]);
}

/// The app is opened halfway through a custom game: no champion select, no loading screen.
#[test]
fn opened_halfway_through_a_custom_game() {
    let game = Game { queue: -1, from: 420., to: 560., deaths: vec![(0, 500., 20.)], ..Default::default() };
    let mut s = Scene::new(WQHD);
    s.client(0., &game, "en_US");
    s.on(0.1, Entry::Phase("InProgress".into()));
    s.window(0.2);
    s.play(1., &game);
    s.minimap(420., 560., &[(1, 470.)]);
    s.offer(480., ["Goliath", "Omni Soul", "Tap Dancer"]);
    s.take(488., 2);
    s.end(561.);
    check!(opened_halfway_through_a_custom_game, s, &[(143, 9999)]);
}

/// Clicks that come before the app has read the last reroll, and more clicks right after a pick.
#[test]
fn quick_clicks() {
    let game = Game { to: 760., ..Default::default() };
    let mut s = Scene::new(WQHD);
    s.start(0., &game, "en_US");
    // the last reroll, and at once the card next to it
    s.offer(8., ["Erosion", "Infernal Soul", "Homeguard"]);
    s.reroll(14., 0, "Typhoon");
    s.reroll(17.1, 2, "Ice Cold");
    s.take(17.15, 1);
    // the very card that was just rerolled
    s.offer(245., ["It's Critical", "Quickstep", "BEES!!!"]);
    s.reroll(256., 2, "Terror");
    s.take(256.05, 2);
    // and back to fighting before the cards are gone
    s.offer(486., ["Goliath", "Omni Soul", "Tap Dancer"]);
    s.take(496., 0);
    s.click(496.35, 1280., 1300.);
    // a click on one offer says nothing about the next
    s.offer(725., ["First-Aid Kit", "Don't Blink", "Light 'Em Up!"]);
    s.click(735., 752., 653.);
    s.offer(735.2, ["Dive Bomber", "Mountain Soul", "Ocean Soul"]);
    s.clear_cards(735.8);
    s.end(761.);
    check!(quick_clicks, s, &[(782, 9999)]);
}

/// Ordinary ARAM: the app has no business here, whatever is on screen.
#[test]
fn another_mode() {
    let game = Game { queue: 450, deaths: vec![(5, 100., 30.), (6, 101., 30.), (7, 102., 30.)], to: 150., ..Default::default() };
    let mut s = Scene::new(WQHD);
    s.start(0., &game, "en_US");
    s.offer(8., ["Erosion", "Typhoon", "Homeguard"]);
    s.take(20., 1);
    s.minimap(20., 150., &[]);
    s.end(151.);
    check!(another_mode, s, &[]);
}

/// Umlauts, hyphens and dots, read with English text recognition.
#[test]
fn german_cards() {
    let game = Game { to: 280., ..Default::default() };
    let mut s = Scene::new(WQHD);
    s.start(0., &game, "de_DE");
    s.offer(8., ["Höllendrachenseele", "Schattenläufer", "Erste-Hilfe-Kasten"]);
    s.take(20., 0);
    s.offer(245., ["Ätherische Waffe", "O.K.-Bumerang", "Es ist kritisch"]);
    s.take(256., 2);
    s.end(281.);
    check!(german_cards, s, &[(302, 9999)]);
}

/// Alt-tabbing away, and changing the resolution with cards open.
#[test]
fn the_window_changes() {
    let game = Game { to: 280., ..Default::default() };
    let mut s = Scene::new(WQHD);
    s.start(0., &game, "en_US");
    s.offer(8., ["Erosion", "Typhoon", "Homeguard"]);
    s.on(12., Entry::Front(false));
    s.on(18., Entry::Front(true));
    s.take(22., 1);
    s.on(240., Entry::View(Some([0, 0, 1920, 1080, 96])));
    s.end(281.);
    let mut small = Scene::new(FULL_HD);
    small.start(0., &game, "en_US");
    small.offer(245., ["Goliath", "Omni Soul", "Tap Dancer"]);
    small.take(258., 0);
    s.add(small, 240.);
    check!(the_window_changes, s, &[(302, 9999)]);
}

/// Cards follow the build: what most people play, then the items, then a choice made in the window.
#[test]
fn the_build_changes() {
    let ours = [stats::KAISA, 32, 222, 99, 40];
    let theirs = [stats::GAREN, 51, 44, 22, stats::WUKONG];
    let buys = vec![(90., 3134), (150., stats::CRIT[0]), (400., stats::CRIT[1])];
    let game = Game { ours, theirs, buys, to: 640., ..Default::default() };
    let pick = |key: &str| Entry::Ui(json!({ "PickBuild": key }));
    let same = ["It's Critical", "Quickstep", "BEES!!!"];
    let mut s = Scene::new(WQHD);
    s.start(0., &game, "en_US");
    s.offer(8., same);
    s.take(24., 0);
    s.offer(245., same); // rated again with an item bought, and once more with a choice made
    s.on(252., pick("ap"));
    s.take(262., 1);
    s.offer(486., ["Goliath", "Omni Soul", "Tap Dancer"]);
    s.on(490., pick(""));
    s.take(498., 2);
    s.end(641.);
    check!(the_build_changes, s, &[(662, 9999)]);
}

/// The card you have makes one of the next three much better and another one worse.
#[test]
fn a_pair_of_cards() {
    let ours = [stats::KAISA, 32, 222, 99, 40];
    let theirs = [stats::GAREN, 51, 44, 22, stats::WUKONG];
    let game = Game { ours, theirs, to: 520., ..Default::default() };
    let mut s = Scene::new(WQHD);
    s.start(0., &game, "en_US");
    s.offer(8., ["Erosion", "Typhoon", "Homeguard"]);
    s.take(24., 1);
    s.offer(245., ["Terror", "Firebrand", "Soul Siphon"]);
    s.take(262., 0);
    s.end(521.);
    check!(a_pair_of_cards, s, &[(542, 9999)]);
}
