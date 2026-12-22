//! Who is ahead right now, from one reading of the live game: items, deaths, inhibitors, and
//! whether this is a moment to push or to back off.
use crate::fights::{structure_side, Fallen, Sides};
use crate::model::{DdItem, Meta};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// An inhibitor is back this long after it falls, and is announced this long before.
const INHIBITOR: f32 = 300.;
const SOON: f32 = 15.;
/// A lead shorter than this is over before you can use it.
const WORTH: f32 = 6.;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub champ: u32,
    pub me: bool,
    pub level: u32,
    /// What their items cost.
    pub gold: u32,
    /// Seconds until they're back; None while alive.
    pub dead: Option<u32>,
    pub score: [u32; 3],
}

/// Index 0 is your side, 1 the enemy's.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub rows: Sides<Vec<Row>>,
    /// Inhibitors that are down: yours or theirs, and seconds until each is back.
    pub inhibitors: Vec<(bool, u32)>,
    pub call: Option<Call>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Call {
    pub push: bool,
    /// How many are dead on the side that's behind, and seconds until the first is back.
    pub down: u32,
    pub back: u32,
    /// The next structure in the way.
    pub target: Option<String>,
}
impl Call {
    pub fn word(&self) -> &'static str {
        if self.push { "Push" } else { "Back off" }
    }
    pub fn why(&self) -> String {
        let Call { down, back, .. } = self;
        match (self.push, *down) {
            (true, 5) => format!("All 5 enemies down, first back in {back} s"),
            (true, n) => format!("{n} enemies down, first back in {back} s"),
            (false, 4) => format!("You're the last one alive, help in {back} s"),
            (false, n) => format!("{n} of your team down, first back in {back} s"),
        }
    }
}

impl Board {
    pub fn gold(&self) -> Sides<u32> {
        [0, 1].map(|s| self.rows[s].iter().map(|r| r.gold).sum())
    }
    /// How far ahead your side's items are.
    pub fn lead(&self) -> i32 {
        let [a, b] = self.gold();
        a as i32 - b as i32
    }
    /// The enemy with the most in items, if they stand out from the rest of their team.
    pub fn strongest(&self) -> Option<&Row> {
        let enemies = &self.rows[1];
        let top = enemies.iter().max_by_key(|r| (r.gold, r.level))?;
        let rest = enemies.iter().map(|r| r.gold).sum::<u32>() - top.gold;
        let usual = rest as f32 / (enemies.len() as f32 - 1.).max(1.);
        (top.gold >= 2500 && top.gold as f32 >= usual * 1.2).then_some(top)
    }
    pub fn line(&self, meta: &Meta) -> Option<String> {
        let [a, b] = self.gold();
        if a.max(b) < 3000 {
            return None; // everyone has about the same starting items
        }
        let lead = self.lead();
        let by = crate::facts::thousands((lead.unsigned_abs() as u64 + 50) / 100 * 100);
        let mut line = match lead {
            l if l.unsigned_abs() < 500 => "About even".to_string(),
            l if l > 0 => format!("You're {by} gold ahead"),
            _ => format!("They're {by} gold ahead"),
        };
        if let Some(r) = self.strongest() {
            line += &format!(" · strongest enemy {} ({})", meta.champ_name(r.champ), crate::facts::thousands(r.gold as u64));
        }
        Some(line)
    }
}

pub fn read(v: &Value, me: Option<usize>, meta: &Meta, items: &HashMap<String, DdItem>, fallen: &[Fallen]) -> Option<Board> {
    let events: &[Value] = v["events"]["Events"].as_array().map_or(&[], |e| e);
    if events.iter().any(|e| e["EventName"] == "GameEnd") {
        return None; // the live data goes on while the result is shown
    }
    let players = v["allPlayers"].as_array()?;
    let team = players.get(me?)?["team"].as_str()?;
    let num = |v: &Value| v.as_u64().unwrap_or(0) as u32;
    let mut out = Board::default();
    for (i, p) in players.iter().enumerate() {
        let worth = |item: &Value| {
            let price = items.get(&num(&item["itemID"]).to_string()).map(|d| d.gold.total).filter(|g| *g > 0.);
            price.or(item["price"].as_f64()).unwrap_or(0.) as u32 * num(&item["count"]).max(1)
        };
        let row = Row {
            champ: p["rawChampionName"].as_str().and_then(|s| meta.find_champ(s.rsplit('_').next()?)).unwrap_or(0),
            me: Some(i) == me,
            level: num(&p["level"]),
            gold: p["items"].as_array().into_iter().flatten().map(worth).sum(),
            dead: p["isDead"].as_bool().unwrap_or(false).then(|| p["respawnTimer"].as_f64().unwrap_or(0.).max(0.).ceil() as u32),
            score: ["kills", "deaths", "assists"].map(|k| num(&p["scores"][k])),
        };
        out.rows[usize::from(p["team"] != team)].push(row);
    }
    let now = v["gameData"]["gameTime"].as_f64().unwrap_or(0.) as f32;
    out.inhibitors = inhibitors(events, team, now);
    out.call = call(&out, fallen);
    Some(out)
}

/// Inhibitors that are down now. Once one has come back, the real time it took is used for the rest.
fn inhibitors(events: &[Value], team: &str, now: f32) -> Vec<(bool, u32)> {
    let mut takes = INHIBITOR;
    let mut down: Vec<(bool, f32, Option<f32>)> = vec![]; // whose, when it fell, announced return
    for e in events {
        let t = e["EventTime"].as_f64().unwrap_or(0.) as f32;
        let kind = e["EventName"].as_str().unwrap_or_default();
        let Some(ours) = e[kind].as_str().and_then(structure_side).map(|s| s == team) else { continue };
        let known = down.iter().position(|d| d.0 == ours);
        match (kind, known) {
            ("InhibKilled", None) => down.push((ours, t, None)),
            ("InhibRespawningSoon", Some(i)) => down[i].2 = Some(t + SOON),
            ("InhibRespawned", Some(i)) => takes = t - down.remove(i).1,
            _ => {}
        }
    }
    let left = |(ours, t, soon): (bool, f32, Option<f32>)| (ours, (soon.unwrap_or(t + takes) - now).ceil());
    // one that should have been back a while ago: we missed its return
    down.into_iter().map(left).filter(|d| d.1 > -20.).map(|(ours, s)| (ours, s.max(0.) as u32)).collect()
}

/// Two or more ahead on the map, for long enough to do something with it.
fn call(b: &Board, fallen: &[Fallen]) -> Option<Call> {
    let dead = |s: usize| b.rows[s].iter().filter_map(|r| r.dead).collect::<Vec<_>>();
    let (ours, theirs) = (dead(0), dead(1));
    let alive = |s: usize, d: &[u32]| b.rows[s].len() - d.len();
    let (a, e) = (alive(0, &ours), alive(1, &theirs));
    if b.rows.iter().any(|r| r.len() < 2) || b.rows[0].iter().any(|r| r.me && r.dead.is_some()) {
        return None;
    }
    let push = a >= e + 2;
    if !push && e < a + 2 {
        return None;
    }
    let behind = if push { &theirs } else { &ours };
    let back = *behind.iter().min()?;
    if (back as f32) < WORTH {
        return None;
    }
    let down_now = b.inhibitors.iter().any(|i| !i.0);
    let target = push.then(|| next_target(fallen.iter().filter(|f| !f.ours && !f.inhibitor).count(), down_now));
    Some(Call { push, down: behind.len() as u32, back, target })
}

/// In order from the middle: outer turret, inhibitor turret, inhibitor, two Nexus turrets, Nexus.
fn next_target(turrets: usize, inhibitor_down: bool) -> String {
    match turrets {
        0 => "outer turret",
        1 => "inhibitor turret",
        _ if !inhibitor_down => "inhibitor",
        2 | 3 => "Nexus turrets",
        _ => "Nexus",
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn game(dead: &[(usize, f64)], events: Value) -> Value {
        let players: Vec<_> = (0..10)
            .map(|i| {
                let d = dead.iter().find(|d| d.0 == i);
                json!({"team":if i < 5 {"ORDER"} else {"CHAOS"},"rawChampionName":format!("game_character_displayname_C{}", i + 1),"level":10 + i,
                    "isDead":d.is_some(),"respawnTimer":d.map_or(0., |d| d.1),"scores":{"kills":i,"deaths":1,"assists":2},
                    "items":[{"itemID":1,"count":1,"price":1},{"itemID":2,"count":if i == 9 {3} else {1},"price":700}]})
            })
            .collect();
        json!({"allPlayers":players,"gameData":{"gameTime":600.0},"events":{"Events":events}})
    }
    fn look(dead: &[(usize, f64)], events: Value, fallen: &[Fallen]) -> Board {
        let items = serde_json::from_value(json!({"1":{"name":"A","gold":{"total":3000}}})).unwrap();
        read(&game(dead, events), Some(0), &crate::matchup::tests::meta(), &items, fallen).unwrap()
    }

    #[test]
    fn adds_up_items_and_finds_the_strongest_enemy() {
        let b = look(&[], json!([]), &[]);
        assert_eq!(b.gold(), [18500, 19900]); // full price for known items, the game's own for the rest
        assert_eq!(b.rows[0][0], Row { champ: 1, me: true, level: 10, gold: 3700, dead: None, score: [0, 1, 2] });
        let meta = crate::matchup::tests::meta();
        assert_eq!(b.line(&meta).unwrap(), "They're 1,400 gold ahead · strongest enemy C10 (5,100)");
        assert!(b.call.is_none());
    }

    #[test]
    fn calls_a_push_only_with_two_more_alive_and_time_to_use_it() {
        let c = look(&[(5, 20.), (6, 14.2), (7, 30.)], json!([]), &[]).call.unwrap();
        assert_eq!((c.push, c.down, c.back, c.target.as_deref()), (true, 3, 15, Some("outer turret")));
        assert_eq!(c.why(), "3 enemies down, first back in 15 s");
        assert!(look(&[(5, 20.), (6, 14.), (1, 9.)], json!([]), &[]).call.is_none(), "4 against 3");
        assert!(look(&[(5, 20.), (6, 3.)], json!([]), &[]).call.is_none(), "over too soon");
        let c = look(&[(1, 20.), (2, 14.)], json!([]), &[]).call.unwrap();
        assert!(!c.push && c.target.is_none());
        assert_eq!(look(&[(1, 20.), (2, 14.), (3, 9.), (4, 12.)], json!([]), &[]).call.unwrap().why(), "You're the last one alive, help in 9 s");
        assert!(look(&[(0, 20.), (1, 14.)], json!([]), &[]).call.is_none(), "no advice while you're dead");
    }

    #[test]
    fn nothing_is_said_once_the_match_is_over() {
        let v = game(&[(5, 20.), (6, 14.)], json!([{"EventName":"GameEnd","Result":"Win","EventTime":600.0}]));
        assert!(read(&v, Some(0), &Meta::default(), &HashMap::new(), &[]).is_none());
    }

    #[test]
    fn names_the_next_structure() {
        let lost = |n: usize| vec![Fallen { t: 1., ours: false, inhibitor: false }; n];
        let two = [(5, 20.), (6, 20.)];
        let target = |n, events| look(&two, events, &lost(n)).call.unwrap().target.unwrap();
        assert_eq!(target(1, json!([])), "inhibitor turret");
        assert_eq!(target(2, json!([])), "inhibitor");
        let down = json!([{"EventName":"InhibKilled","InhibKilled":"Barracks_T2_L1_P1","EventTime":590.0}]);
        assert_eq!(target(2, down.clone()), "Nexus turrets");
        assert_eq!(target(4, down), "Nexus");
    }

    #[test]
    fn times_inhibitors_and_learns_how_long_they_take() {
        let e = |kind: &str, side: &str, t: f64| json!({"EventName":kind, kind:format!("Barracks_{side}_L1_P1"),"EventTime":t});
        let at = |events: Vec<Value>| look(&[], json!(events), &[]).inhibitors;
        assert_eq!(at(vec![e("InhibKilled", "TChaos", 400.)]), [(false, 100)]);
        assert_eq!(at(vec![e("InhibKilled", "TChaos", 290.), e("InhibRespawningSoon", "TChaos", 590.)]), [(false, 5)], "the game's own word wins");
        assert_eq!(at(vec![e("InhibKilled", "TChaos", 100.), e("InhibRespawned", "TChaos", 340.), e("InhibKilled", "TOrder", 500.)]), [(true, 140)]);
        assert_eq!(at(vec![e("InhibKilled", "TOrder", 100.)]), [], "long over");
    }
}
