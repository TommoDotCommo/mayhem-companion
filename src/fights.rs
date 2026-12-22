//! What happened in each fight, from the game's own event list. Every player is kept as a champion
//! and a side only; names never reach disk. This describes a match, it doesn't say what caused what.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Kills closer together than this belong to one fight.
const GAP: f32 = 12.;
/// Structures that fall this soon after a fight count towards it.
const AFTER: f32 = 25.;
/// How much of your health before a death is kept.
const TRAIL: f32 = 12.;
/// Details are only trusted when we saw the kill about when it happened.
const FRESH: f32 = 5.;

/// Index 0 is your side, 1 the enemy's.
pub type Sides<T> = [T; 2];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Player {
    pub champion: String,
    pub ours: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kill {
    pub t: f32,
    /// None for turrets and minions.
    pub killer: Option<usize>,
    pub victim: usize,
    pub helpers: Vec<usize>,
    /// Missing when the app wasn't watching.
    #[serde(default)]
    pub seen: Option<Seen>,
}
/// Just before a kill.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    pub alive: Sides<u8>,
    /// Totals for each side.
    pub levels: Sides<u32>,
    pub items: Sides<u32>,
    /// Only when you are the one who died.
    #[serde(default)]
    pub mine: Option<Mine>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mine {
    pub gold: u32,
    /// Game time and health percent, oldest first.
    pub health: Vec<(f32, u8)>,
    /// When you were back.
    pub back: f32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fallen {
    pub t: f32,
    /// It was your side's.
    pub ours: bool,
    pub inhibitor: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Log {
    pub start: f64,
    pub me: Option<usize>,
    pub players: Vec<Player>,
    pub kills: Vec<Kill>,
    pub fallen: Vec<Fallen>,
    pub end: f32,
    /// Events handled so far.
    pub events: usize,
    #[serde(skip)]
    before: Option<Seen>,
    #[serde(skip)]
    health: Vec<(f32, u8)>,
}

fn bare(name: &str) -> &str {
    name.split_once('#').map_or(name, |s| s.0)
}
fn names(p: &Value) -> impl Iterator<Item = &str> {
    ["riotIdGameName", "riotId", "summonerName"].into_iter().filter_map(|k| p[k].as_str()).map(bare).filter(|s| !s.is_empty())
}
/// The player an event names, unless two share the name.
fn whose(players: &[Value], name: &str) -> Option<usize> {
    let name = bare(name);
    let mut found = players.iter().enumerate().filter(|(_, p)| names(p).any(|n| n == name)).map(|p| p.0);
    found.next().filter(|_| found.next().is_none())
}
/// "Turret_T1_C_05_A", "Barracks_TChaos_L1_P1"
pub(crate) fn structure_side(name: &str) -> Option<&'static str> {
    let side = name.split_once("_T")?.1;
    if side.starts_with('1') || side.starts_with("Order") {
        Some("ORDER")
    } else if side.starts_with('2') || side.starts_with("Chaos") {
        Some("CHAOS")
    } else {
        None
    }
}

impl Log {
    pub fn new(start: f64) -> Self {
        Self { start, ..Default::default() }
    }

    /// Take in one reading of the live game. True when there is something new to save.
    pub fn observe(&mut self, v: &Value) -> bool {
        let none = vec![];
        let players = v["allPlayers"].as_array().unwrap_or(&none);
        let now = v["gameData"]["gameTime"].as_f64().unwrap_or(0.) as f32;
        let active = &v["activePlayer"];
        let full = active["riotId"].as_str().or(active["summonerName"].as_str()).unwrap_or("");
        let me = players
            .iter()
            .position(|p| !full.is_empty() && (p["riotId"].as_str() == Some(full) || p["summonerName"].as_str() == Some(full)))
            .or_else(|| whose(players, full));
        let Some(team) = me.and_then(|i| players[i]["team"].as_str()) else { return false };
        if self.players.is_empty() {
            self.players = players
                .iter()
                .map(|p| Player {
                    champion: p["rawChampionName"].as_str().and_then(|r| r.rsplit('_').next()).unwrap_or_default().into(),
                    ours: p["team"] == team,
                })
                .collect();
        }
        if self.players.len() != players.len() {
            return false;
        }
        self.me = me;
        self.end = self.end.max(now);
        let dead = |i: usize| players[i]["isDead"].as_bool().unwrap_or(false);
        let my_dead = me.is_some_and(dead);
        let mut changed = false;

        let events = v["events"]["Events"].as_array().unwrap_or(&none);
        let mut before = self.before.clone();
        for e in events.iter().skip(self.events) {
            let t = e["EventTime"].as_f64().unwrap_or(0.) as f32;
            let killer = e["KillerName"].as_str().and_then(|n| whose(players, n));
            match e["EventName"].as_str().unwrap_or_default() {
                "ChampionKill" => {
                    let Some(victim) = e["VictimName"].as_str().and_then(|n| whose(players, n)) else { continue };
                    let mut helpers: Vec<_> =
                        e["Assisters"].as_array().into_iter().flatten().filter_map(|n| whose(players, n.as_str()?)).collect();
                    helpers.retain(|h| Some(*h) != killer);
                    let mut seen = before.clone().filter(|_| (now - t).abs() < FRESH);
                    if let (Some(seen), true) = (&mut seen, me == Some(victim)) {
                        let wait = players[victim]["respawnTimer"].as_f64().unwrap_or(0.) as f32;
                        seen.mine = Some(Mine {
                            gold: active["currentGold"].as_f64().unwrap_or(0.).max(0.) as u32,
                            health: self.health.iter().filter(|h| h.0 <= t && t - h.0 <= TRAIL).copied().collect(),
                            back: now + wait,
                        });
                        self.health.clear();
                    }
                    if let Some(b) = &mut before {
                        let side = usize::from(!self.players[victim].ours);
                        b.alive[side] = b.alive[side].saturating_sub(1);
                    }
                    self.kills.push(Kill { t, killer, victim, helpers, seen });
                    changed = true;
                }
                kind @ ("TurretKilled" | "InhibKilled") => {
                    let owner = e[kind].as_str().and_then(structure_side).map(|s| s == team);
                    let Some(ours) = owner.or(killer.map(|k| !self.players[k].ours)) else { continue };
                    self.fallen.push(Fallen { t, ours, inhibitor: kind == "InhibKilled" });
                    changed = true;
                }
                _ => {}
            }
        }
        self.events = self.events.max(events.len());

        // the timer moves with revives and late levels: correct it from what we see
        if let Some(kill) = self.kills.iter_mut().rev().find(|k| Some(k.victim) == me) {
            let t = kill.t;
            if let Some(mine) = kill.seen.as_mut().and_then(|s| s.mine.as_mut()) {
                if !my_dead && mine.back > now && now - t > 2. {
                    mine.back = now;
                    changed = true;
                } else if my_dead && mine.back < now {
                    mine.back = now;
                }
            }
        }

        let mut state = Seen::default();
        for (i, p) in players.iter().enumerate() {
            let side = usize::from(!self.players[i].ours);
            state.alive[side] += u8::from(!dead(i));
            state.levels[side] += p["level"].as_u64().unwrap_or(0) as u32;
            let worth = |i: &Value| i["price"].as_u64().unwrap_or(0) * i["count"].as_u64().unwrap_or(1);
            state.items[side] += p["items"].as_array().into_iter().flatten().map(worth).sum::<u64>() as u32;
        }
        self.before = Some(state);
        let stats = &active["championStats"];
        if let (false, Some(hp), Some(max)) = (my_dead, stats["currentHealth"].as_f64(), stats["maxHealth"].as_f64().filter(|m| *m > 0.)) {
            self.health.retain(|h| now - h.0 <= TRAIL + FRESH && h.0 <= now);
            self.health.push((now, (hp / max * 100.).round().clamp(0., 100.) as u8));
        }
        changed
    }

    pub fn file(dir: &Path, account: &str, game: u64) -> PathBuf {
        dir.join(account).join(format!("{game}.fights.json"))
    }
    pub fn load(path: &Path) -> Option<Self> {
        let log: Self = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        let n = log.players.len();
        let known = |k: &Kill| k.victim < n && k.killer.is_none_or(|i| i < n) && k.helpers.iter().all(|i| *i < n);
        (log.me.is_none_or(|i| i < n) && log.kills.iter().all(known)).then_some(log)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec(self)?)?;
        std::fs::rename(tmp, path)
    }

    fn ours(&self, i: usize) -> bool {
        self.players[i].ours
    }

    pub fn fights(&self) -> Vec<Fight> {
        let mut out: Vec<Fight> = vec![];
        let mut last = f32::MIN;
        for k in &self.kills {
            if k.t - last > GAP {
                out.push(Fight { start: k.t, alive: k.seen.as_ref().map(|s| s.alive), ..Default::default() });
            }
            last = k.t;
            let f = out.last_mut().unwrap();
            f.end = k.t;
            f.score[usize::from(self.ours(k.victim))] += 1;
            if self.me == Some(k.victim) {
                f.died.get_or_insert(f.score[1]);
            }
            f.my_kills += u32::from(k.killer.is_some() && k.killer == self.me);
            f.my_assists += u32::from(self.me.is_some_and(|me| k.helpers.contains(&me)));
        }
        for i in 0..out.len() {
            let until = out.get(i + 1).map_or(f32::MAX, |n| n.start).min(out[i].end + AFTER);
            out[i].fallen = self.fallen_between(out[i].start, until);
        }
        out
    }

    fn fallen_between(&self, from: f32, to: f32) -> Sides<Losses> {
        let mut out = Sides::<Losses>::default();
        for s in self.fallen.iter().filter(|s| s.t >= from && s.t < to) {
            let side = &mut out[usize::from(!s.ours)];
            *(if s.inhibitor { &mut side.inhibitors } else { &mut side.turrets }) += 1;
        }
        out
    }

    /// Your deaths in order.
    pub fn deaths(&self) -> Vec<Death> {
        let fights = self.fights();
        let mut out = vec![];
        for (i, k) in self.kills.iter().enumerate().filter(|(_, k)| Some(k.victim) == self.me) {
            let first = fights.iter().find(|f| f.start <= k.t && k.t <= f.end).is_some_and(|f| f.died == Some(1) && f.score[1] > 1);
            let seen = k.seen.as_ref();
            let mine = seen.and_then(|s| s.mine.as_ref());
            let after = mine.map(|m| {
                let mut a = After { fallen: self.fallen_between(k.t, m.back), secs: m.back - k.t, ..Default::default() };
                for later in self.kills[i + 1..].iter().filter(|l| l.t <= m.back) {
                    a.killed[usize::from(!self.ours(later.victim))] += 1;
                }
                a
            });
            out.push(Death {
                t: k.t,
                killer: k.killer,
                helpers: k.helpers.len(),
                first,
                alive: seen.map(|s| s.alive),
                gold: mine.map(|m| m.gold),
                fell: mine.and_then(|m| fell(&m.health, k.t)),
                levels: seen.map(|s| self.gap(s.levels)),
                items: seen.map(|s| self.gap(s.items)),
                after,
            });
        }
        out
    }

    /// How far ahead the enemy was, for each player.
    fn gap(&self, totals: Sides<u32>) -> f32 {
        let ours = self.players.iter().filter(|p| p.ours).count().max(1) as f32;
        let theirs = (self.players.len() as f32 - ours).max(1.);
        totals[1] as f32 / theirs - totals[0] as f32 / ours
    }
}

/// The last time you were healthy: seconds before death and health then.
fn fell(health: &[(f32, u8)], t: f32) -> Option<(f32, u8)> {
    health.iter().rev().find(|h| h.1 >= 70).map(|h| (t - h.0, h.1))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Losses {
    pub turrets: u32,
    pub inhibitors: u32,
}
impl Losses {
    fn worth(self) -> i32 {
        self.turrets as i32 * 2 + self.inhibitors as i32 * 3
    }
    fn text(self) -> Option<String> {
        let one = |n: u32, one: &str, many: &str| match n {
            0 => None,
            1 => Some(one.to_string()),
            n => Some(format!("{n} {many}")),
        };
        let parts: Vec<_> =
            [one(self.turrets, "a turret", "turrets"), one(self.inhibitors, "an inhibitor", "inhibitors")].into_iter().flatten().collect();
        (!parts.is_empty()).then(|| parts.join(" and "))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fight {
    pub start: f32,
    pub end: f32,
    /// Kills by each side.
    pub score: Sides<u32>,
    pub alive: Option<Sides<u8>>,
    /// Your place among your side's deaths.
    pub died: Option<u32>,
    pub my_kills: u32,
    pub my_assists: u32,
    /// What each side lost during and right after.
    pub fallen: Sides<Losses>,
}
impl Fight {
    pub fn notes(&self) -> Vec<String> {
        let mut out = vec![];
        if let Some([a, b]) = self.alive.filter(|a| a[0] != a[1]) {
            out.push(format!("Started {a} against {b}"));
        }
        let mut part = vec![];
        for (n, one, many) in [(self.my_kills, "kill", "kills"), (self.my_assists, "assist", "assists")] {
            if n > 0 {
                part.push(format!("{n} {}", if n == 1 { one } else { many }));
            }
        }
        if !part.is_empty() {
            out.push(format!("You got {}", part.join(" and ")));
        }
        match self.died {
            Some(1) if self.score[1] > 1 => out.push("You died first on your team".into()),
            Some(_) => out.push("You died".into()),
            None if part.is_empty() => out.push("You had no kills or assists".into()),
            None => {}
        }
        if let Some(s) = self.fallen[1].text() {
            out.push(format!("Your team took {s}"));
        }
        if let Some(s) = self.fallen[0].text() {
            out.push(format!("Your team lost {s}"));
        }
        out
    }
}

/// While you were dead.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct After {
    /// Champions each side lost.
    pub killed: Sides<u32>,
    pub fallen: Sides<Losses>,
    pub secs: f32,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Death {
    pub t: f32,
    pub killer: Option<usize>,
    pub helpers: usize,
    /// First of several on your team in that fight.
    pub first: bool,
    pub alive: Option<Sides<u8>>,
    pub gold: Option<u32>,
    pub fell: Option<(f32, u8)>,
    /// The enemy's lead for each player.
    pub levels: Option<f32>,
    pub items: Option<f32>,
    pub after: Option<After>,
}
impl Death {
    /// What your team lost while you were down, less what it gained.
    pub fn cost(&self) -> i32 {
        self.after.as_ref().map_or(0, |a| {
            a.killed[0] as i32 - a.killed[1] as i32 + a.fallen[0].worth() - a.fallen[1].worth()
        })
    }
    pub fn outnumbered(&self) -> bool {
        self.alive.is_some_and(|a| a[0] < a[1])
    }
    /// Gone from healthy within three seconds.
    pub fn sudden(&self) -> bool {
        self.fell.is_some_and(|f| f.0 <= 3.)
    }
    pub fn title(&self, killer: Option<String>) -> String {
        let who = killer.unwrap_or_else(|| "a turret or minions".into());
        match self.helpers {
            0 => format!("Killed by {who}"),
            1 => format!("Killed by {who} and 1 other"),
            n => format!("Killed by {who} and {n} others"),
        }
    }
    pub fn notes(&self) -> Vec<String> {
        let mut out = vec![];
        if let Some([a, b]) = self.alive.filter(|_| self.outnumbered()) {
            out.push(format!("Your team had {a} alive against {b}"));
        }
        if self.first {
            out.push("First on your team to die in this fight".into());
        }
        if let Some((secs, pct)) = self.fell.filter(|_| self.sudden()) {
            let secs = secs.ceil().max(1.) as u32;
            out.push(format!("From {pct}% health in about {secs} second{}", if secs == 1 { "" } else { "s" }));
        }
        if let Some(gold) = self.gold.filter(|g| *g >= 1000) {
            out.push(format!("{} gold unspent", crate::facts::thousands(gold as u64)));
        }
        if let Some(items) = self.items.filter(|g| *g >= 700.) {
            out.push(format!("Enemies had about {} more gold in items each", crate::facts::thousands((items / 100.).round() as u64 * 100)));
        }
        if let Some(levels) = self.levels.filter(|l| *l >= 1.) {
            out.push(format!("Enemies were {levels:.1} levels ahead on average"));
        }
        out
    }
    /// What followed before you were back.
    pub fn aftermath(&self) -> Option<String> {
        let a = self.after.as_ref()?;
        let side = |champions: u32, s: Losses| {
            let c = match champions {
                0 => None,
                1 => Some("1 champion".to_string()),
                n => Some(format!("{n} champions")),
            };
            let parts: Vec<_> = [c, s.text()].into_iter().flatten().collect();
            (!parts.is_empty()).then(|| parts.join(" and "))
        };
        let killed = side(a.killed[1], Losses::default()).map(|c| format!("killed {c}"));
        let took = a.fallen[1].text().map(|s| format!("took {s}"));
        let did: Vec<_> = [side(a.killed[0], a.fallen[0]).map(|l| format!("lost {l}")), killed, took].into_iter().flatten().collect();
        let what = match &did[..] {
            [] => "nothing else happened".into(),
            [one] => format!("your team {one}"),
            [a, b] => format!("your team {a}{} {b}", if a.starts_with("lost") { " but" } else { " and" }),
            all => format!("your team {}", all.join(", ")),
        };
        Some(format!("In the {:.0} seconds you were dead, {what}", a.secs))
    }
}

/// How you die across several matches.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Habits {
    pub games: usize,
    /// Deaths we saw happen.
    pub deaths: usize,
    pub first: usize,
    pub outnumbered: usize,
    pub sudden: usize,
    pub gold: u32,
    /// Won and decided fights of three or more kills, when you died first and otherwise.
    pub died_first: (usize, usize),
    pub other: (usize, usize),
}
pub fn habits<'a>(logs: impl Iterator<Item = &'a Log>) -> Habits {
    let mut h = Habits::default();
    let mut gold = 0u64;
    for log in logs {
        h.games += 1;
        for d in log.deaths().iter().filter(|d| d.after.is_some()) {
            h.deaths += 1;
            h.first += usize::from(d.first);
            h.outnumbered += usize::from(d.outnumbered());
            h.sudden += usize::from(d.sudden());
            gold += d.gold.unwrap_or(0) as u64;
        }
        for f in log.fights().iter().filter(|f| f.score[0] + f.score[1] >= 3 && f.score[0] != f.score[1]) {
            let count = if f.died == Some(1) { &mut h.died_first } else { &mut h.other };
            count.0 += usize::from(f.score[0] > f.score[1]);
            count.1 += 1;
        }
    }
    h.gold = (gold / h.deaths.max(1) as u64) as u32;
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Two against two: you (Ann, Order) and Bea against Cid and Dot.
    fn poll(t: f64, hp: f64, dead: &[&str], events: &[Value]) -> Value {
        let player = |name: &str, champion: &str, team: &str, level: u32, price: u32| {
            json!({"riotId": format!("{name}#EUW"), "riotIdGameName": name, "rawChampionName": format!("game_character_displayname_{champion}"),
                "team": team, "level": level, "isDead": dead.contains(&name), "respawnTimer": if dead.contains(&name) { 20. } else { 0. },
                "items": [{"itemID": 1, "count": 1, "price": price}]})
        };
        json!({
            "activePlayer": {"riotId": "Ann#EUW", "currentGold": 1450.7, "championStats": {"currentHealth": hp, "maxHealth": 2000.}},
            "allPlayers": [player("Ann", "Annie", "ORDER", 8, 3000), player("Bea", "Jinx", "ORDER", 8, 3000),
                player("Cid", "Zed", "CHAOS", 9, 4000), player("Dot", "Lux", "CHAOS", 10, 4000)],
            "gameData": {"gameTime": t}, "events": {"Events": events},
        })
    }
    fn kill(t: f64, killer: &str, victim: &str, helpers: &[&str]) -> Value {
        json!({"EventName": "ChampionKill", "EventTime": t, "KillerName": killer, "VictimName": victim, "Assisters": helpers})
    }
    fn played() -> Log {
        let mut log = Log::default();
        let mut events = vec![json!({"EventName": "GameStart", "EventTime": 0.})];
        assert!(!log.observe(&poll(98., 1900., &[], &events)));
        assert!(!log.observe(&poll(99., 1800., &[], &events)));
        events.push(kill(99.8, "Cid", "Ann", &["Dot"]));
        assert!(log.observe(&poll(100., 0., &["Ann"], &events)));
        assert!(!log.observe(&poll(101., 0., &["Ann"], &events)), "nothing new");
        events.push(kill(104., "Dot", "Bea", &["Cid"]));
        events.push(json!({"EventName": "TurretKilled", "EventTime": 110., "TurretKilled": "Turret_T1_C_05_A", "KillerName": "Minion_T200L0S1N1"}));
        assert!(log.observe(&poll(110.5, 0., &["Ann", "Bea"], &events)));
        assert!(log.observe(&poll(118., 2000., &[], &events)), "back early");
        events.push(kill(200., "Ann", "Dot", &["Bea"]));
        events.push(json!({"EventName": "InhibKilled", "EventTime": 215., "InhibKilled": "Barracks_TChaos_L1_P1", "KillerName": "Ann"}));
        assert!(log.observe(&poll(215.5, 1500., &["Dot"], &events)));
        log
    }

    #[test]
    fn fights_and_deaths_come_out_of_the_event_list() {
        let log = played();
        let fights = log.fights();
        assert_eq!(fights.len(), 2);
        assert_eq!((fights[0].score, fights[0].died, fights[0].alive), ([0, 2], Some(1), Some([2, 2])));
        assert_eq!(fights[0].fallen, [Losses { turrets: 1, inhibitors: 0 }, Losses::default()]);
        assert_eq!((fights[1].my_kills, fights[1].score), (1, [1, 0]));
        assert_eq!(fights[1].notes(), ["You got 1 kill", "Your team took an inhibitor"]);
        let deaths = log.deaths();
        let [d] = &deaths[..] else { panic!("{deaths:?}") };
        assert_eq!((d.killer, d.helpers, d.first, d.gold), (Some(2), 1, true, Some(1450)));
        assert_eq!(d.cost(), 3);
        assert_eq!(d.title(Some("Zed".into())), "Killed by Zed and 1 other");
        assert_eq!(
            d.notes(),
            [
                "First on your team to die in this fight",
                "From 90% health in about 1 second",
                "1,450 gold unspent",
                "Enemies had about 1,000 more gold in items each",
                "Enemies were 1.5 levels ahead on average"
            ]
        );
        // the respawn timer said 120, but you were seen alive at 118
        assert_eq!(d.aftermath().unwrap(), "In the 18 seconds you were dead, your team lost 1 champion and a turret");
        let h = habits([&log].into_iter());
        assert_eq!((h.deaths, h.first, h.sudden, h.gold, h.died_first), (1, 1, 1, 1450, (0, 0)), "two kills aren't a big fight");
    }

    #[test]
    fn a_restart_keeps_what_was_seen_and_old_events_have_no_details() {
        let log = played();
        let path = std::env::temp_dir().join(format!("fights-{}.json", std::process::id()));
        log.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!["Ann#", "\"Ann\"", "Bea", "Cid", "Dot"].iter().any(|n| text.contains(n)), "no names on disk");
        let mut back = Log::load(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(back.kills, log.kills);
        let events: Vec<_> = [vec![Value::Null; back.events], vec![kill(230., "Bea", "Cid", &[])]].concat();
        assert!(back.observe(&poll(230.2, 1500., &["Cid"], &events)));
        assert_eq!(back.kills.len(), log.kills.len() + 1);

        let mut late = Log::default();
        assert!(late.observe(&poll(300., 1500., &[], &[kill(50., "Cid", "Ann", &[])])));
        assert_eq!((late.kills[0].seen.clone(), late.deaths()[0].aftermath()), (None, None));
    }

    #[test]
    fn shared_names_and_unknown_structures_are_left_out() {
        let mut v = poll(100., 1000., &[], &[kill(99., "Cid", "Bea", &[]), json!({"EventName": "TurretKilled", "TurretKilled": "Odd", "KillerName": "Minion"})]);
        v["allPlayers"][3]["riotIdGameName"] = "Bea".into();
        v["allPlayers"][3]["riotId"] = "Bea#NA".into();
        let mut log = Log::default();
        assert!(!log.observe(&v));
        assert_eq!((log.kills.len(), log.fallen.len(), log.events), (0, 0, 2));
        assert!(!Log::default().observe(&Value::Null));
    }
}
