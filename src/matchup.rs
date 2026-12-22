//! Both teams, before the fighting starts: the chance the draft gives you and what to expect.
//!
//! The chance comes from arammeta's team model, a logistic regression on both teams' champions,
//! damage and roles. On 46,158 matches it hadn't seen it was off by 0.26 points on average. It
//! knows nothing about the players.
use crate::model::Meta;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashMap;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct DraftModel {
    kind: String,
    /// The blue side's head start, in log odds.
    intercept: f64,
    coef: Vec<f64>,
    feature_names: Vec<String>,
    profiles: HashMap<String, Profile>,
    meta: Labels,
    #[serde(skip)]
    weights: HashMap<String, f64>,
}
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Profile {
    scores: HashMap<String, f64>,
    roles: HashMap<String, f64>,
    physical_dpm: f64,
    magic_dpm: f64,
    true_dpm: f64,
}
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Labels {
    core_columns: Vec<String>,
    lack_thresholds: HashMap<String, f64>,
    ad_bins: Vec<String>,
    front_groups: Vec<String>,
    wave_groups: Vec<String>,
    engage_groups: Vec<String>,
    poke_groups: Vec<String>,
}

/// A model in a shape we don't know costs us the chance, not the rest of the statistics.
pub fn lenient<'de, D: Deserializer<'de>>(d: D) -> Result<DraftModel, D::Error> {
    let mut m: DraftModel = serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default();
    if m.coef.len() == m.feature_names.len() && m.coef.iter().all(|c| c.is_finite()) {
        m.weights = std::mem::take(&mut m.feature_names).into_iter().zip(std::mem::take(&mut m.coef)).collect();
    }
    Ok(m)
}

const FRONT: &str = "frontline_score";
/// What two teams are compared on.
const TRAITS: [(&str, &str); 6] = [
    ("damage_score", "Damage"),
    (FRONT, "Frontline"),
    ("cc_score", "Crowd control"),
    ("engage_score", "Engage"),
    ("poke_score", "Poke"),
    ("sustain_score", "Healing"),
];

impl DraftModel {
    fn team(&self, ids: &[u32]) -> Option<Vec<&Profile>> {
        ids.iter().map(|id| self.profiles.get(&id.to_string())).collect()
    }

    /// One team's log odds.
    fn strength(&self, ids: &[u32]) -> Option<f64> {
        let team = self.team(ids)?;
        let sum = |f: &dyn Fn(&Profile) -> f64| team.iter().map(|p| f(p)).sum::<f64>();
        let score = |k: &str| sum(&|p| p.scores.get(k).copied().unwrap_or(0.));
        let lacks = |k: &str| self.meta.lack_thresholds.get(k).is_some_and(|t| score(k) < *t);
        let (physical, magic, pure) = (sum(&|p| p.physical_dpm), sum(&|p| p.magic_dpm), sum(&|p| p.true_dpm));
        let share = physical / (physical + magic).max(1e-9);
        let fronts = team.iter().filter(|p| p.scores.get(FRONT).is_some_and(|v| *v >= 2.)).count();
        let count = |n: usize| n as f64;

        let mut total = 0.;
        let mut add = |name: &str, value: f64| total += self.weights.get(name).copied().unwrap_or(0.) * value;
        for id in ids {
            self.weights.get(&format!("champion:{id}"))?;
            add(&format!("champion:{id}"), 1.);
        }
        add("ad_share", share);
        add("ad_ap_balance", 1. - (share - magic / (physical + magic).max(1e-9)).abs());
        add("true_share", pure / (physical + magic + pure).max(1e-9));
        add("front_count", count(fronts));
        add("front_sum", score(FRONT));
        add("core_lacks_count", count(self.meta.core_columns.iter().filter(|k| lacks(k)).count()));
        add("all_lacks_count", count(self.meta.lack_thresholds.keys().filter(|k| lacks(k)).count()));
        for k in self.meta.lack_thresholds.keys() {
            add(&format!("sum_{k}"), score(k));
            add(&format!("lack_{k}"), lacks(k) as u8 as f64);
        }
        let bin = self.meta.ad_bins.get([0.35, 0.45, 0.55, 0.65].iter().filter(|b| share >= **b).count())?;
        let front = self.meta.front_groups.get(fronts.min(2))?;
        let state = |groups: &[String], k: &str| groups.get(usize::from(!lacks(k))).cloned();
        add(&format!("ad_front:{front}:{bin}"), 1.);
        let (wave, engage) = (state(&self.meta.wave_groups, "wave_clear_score")?, state(&self.meta.engage_groups, "engage_score")?);
        add(&format!("wave_engage:{wave}:{engage}"), 1.);
        add(&format!("poke_front:{front}:{}", state(&self.meta.poke_groups, "poke_score")?), 1.);
        for role in ["Assassin", "Fighter", "Mage", "Marksman", "Support", "Tank"] {
            let n = sum(&|p| p.roles.get(role).copied().unwrap_or(0.));
            let role = role.to_lowercase();
            add(&format!("role_{role}"), n);
            add(&format!("role_ad:{bin}:{role}"), n);
        }
        Some(total)
    }

    /// Your team's chance to win going by the ten champions. Only for full teams of known ones.
    pub fn chance(&self, ours: &[u32], theirs: &[u32], blue: Option<bool>) -> Option<f64> {
        if self.kind != "composition_lr" || ours.len() != 5 || theirs.len() != 5 {
            return None;
        }
        let side = match blue {
            Some(true) => self.intercept,
            Some(false) => -self.intercept,
            None => 0.,
        };
        let odds = self.strength(ours)? - self.strength(theirs)? + side;
        Some(1. / (1. + (-odds).exp())).filter(|p| p.is_finite())
    }

    /// How much of something a team has next to five random champions: 0 is usual, 1 is a lot.
    fn standing(&self, ids: &[u32], key: &str) -> Option<f32> {
        let all: Vec<f64> = self.profiles.values().filter_map(|p| p.scores.get(key).copied()).collect();
        let n = all.len() as f64;
        let mean = all.iter().sum::<f64>() / n;
        let spread = (all.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt();
        let team = self.team(ids).filter(|t| !t.is_empty())?;
        let own = team.iter().filter_map(|p| p.scores.get(key)).sum::<f64>();
        let size = team.len() as f64;
        Some(((own - mean * size) / (spread * size.sqrt())) as f32).filter(|v| v.is_finite())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Matchup {
    pub ours: Vec<u32>,
    pub theirs: Vec<u32>,
    pub chance: Option<f64>,
    /// Physical share of each side's physical and magic damage, in percent.
    pub physical: [Option<u32>; 2],
    /// What each side has: name, yours, theirs. 0 is usual, 1 is a lot.
    pub traits: Vec<(String, f32, f32)>,
    /// What to expect, most useful first.
    pub tips: Vec<String>,
}

pub fn build(meta: &Meta, ours: &[u32], theirs: &[u32], blue: Option<bool>) -> Matchup {
    let m = &meta.draft_model;
    let mix = |ids: &[u32]| {
        let team = m.team(ids)?;
        let (p, a) = team.iter().fold((0., 0.), |t, c| (t.0 + c.physical_dpm, t.1 + c.magic_dpm));
        (p + a > 0.).then(|| (p / (p + a) * 100.).round() as u32)
    };
    let traits: Vec<_> =
        TRAITS.iter().filter_map(|(k, name)| Some((name.to_string(), m.standing(ours, k)?, m.standing(theirs, k)?))).collect();
    let mut out = Matchup {
        ours: ours.into(),
        theirs: theirs.into(),
        chance: m.chance(ours, theirs, blue),
        physical: [mix(ours), mix(theirs)],
        traits,
        tips: vec![],
    };
    out.tips = tips(meta, &out);
    out
}

fn tips(meta: &Meta, m: &Matchup) -> Vec<String> {
    let mut out = vec![];
    let of = |name: &str| m.traits.iter().find(|t| t.0 == name).map_or((0., 0.), |t| (t.1, t.2));
    let most = |key: &str, least: f64| {
        let score = |id: &u32| meta.draft_model.profiles.get(&id.to_string()).and_then(|p| p.scores.get(key)).copied().unwrap_or(0.);
        m.theirs.iter().filter(|id| score(id) >= least).max_by(|a, b| score(a).total_cmp(&score(b))).map(|id| meta.champ_name(*id))
    };
    match m.physical[1] {
        Some(p) if p >= 62 => out.push(format!("{p}% of their damage is physical. Armor covers most of it.")),
        Some(p) if p <= 38 => out.push(format!("{}% of their damage is magic. Magic resist covers most of it.", 100 - p)),
        _ => {}
    }
    if of("Healing").1 >= 0.9 {
        let who = most("sustain_score", 1.5).map(|n| format!(", {n} most of all")).unwrap_or_default();
        out.push(format!("They heal a lot{who}. Someone should buy Grievous Wounds."));
    }
    if of("Frontline").1 >= 0.9 {
        out.push("They have a big frontline. Penetration and damage based on health are worth more.".into());
    }
    if of("Crowd control").1 >= 1.1 {
        out.push("They have a lot of crowd control. Tenacity or a cleanse helps.".into());
    }
    let (poke, long) = of("Poke");
    if long - poke >= 1.4 {
        out.push("They win long poke wars. Start fights before you're worn down.".into());
    } else if poke - long >= 1.4 {
        out.push("You poke better than they do. Wear them down before you fight.".into());
    }
    if of("Frontline").0 <= -1. {
        out.push("Your team has little frontline, so positioning matters more.".into());
    }
    out.truncate(3);
    out
}

/// The ten champions from the client's game session, yours first, with your side.
pub fn teams(session: &serde_json::Value, mine: u32) -> Option<(Vec<u32>, Vec<u32>, bool)> {
    let ids = |k: &str| -> Vec<u32> {
        let team = session["gameData"][k].as_array().into_iter().flatten();
        team.filter_map(|p| p["championId"].as_u64()).map(|c| c as u32).filter(|c| *c > 0).collect()
    };
    let (blue, red) = (ids("teamOne"), ids("teamTwo"));
    if blue.is_empty() || red.is_empty() || mine == 0 {
        return None;
    }
    // each champion is only in one team
    match (blue.contains(&mine), red.contains(&mine)) {
        (true, false) => Some((blue, red, true)),
        (false, true) => Some((red, blue, false)),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    /// Two kinds of champion: 1-5 physical and tanky, 6-10 magic with poke and healing.
    pub(crate) fn meta() -> Meta {
        let mut names = vec!["ad_share".to_string(), "front_count".into(), "all_lacks_count".into()];
        let mut coef = vec![0.4, 0.1, -0.2];
        names.push("ad_front:2+ front:>=65% AD".into());
        coef.push(0.3);
        let (mut profiles, mut champs) = (serde_json::Map::new(), serde_json::Map::new());
        for id in 1..=12u32 {
            names.push(format!("champion:{id}"));
            coef.push(0.01 * id as f64);
            let tank = id <= 5;
            let (front, poke, heal) = if tank { (2.5, 0., 0.) } else { (0., 2., 2.) };
            profiles.insert(id.to_string(), json!({"scores":{FRONT:front,"poke_score":poke,"sustain_score":heal,"wave_clear_score":1.,"engage_score":1.},
                "roles":{"Tank":tank as u8},"physical_dpm":if tank {900.} else {100.},"magic_dpm":if tank {100.} else {900.}}));
            champs.insert(id.to_string(), json!({"name_en":format!("C{id}")}));
        }
        serde_json::from_value(json!({"champs":champs,"draftModel":{"kind":"composition_lr","intercept":0.08,"coef":coef,"feature_names":names,"profiles":profiles,
            "meta":{"core_columns":["wave_clear_score"],"lack_thresholds":{FRONT:2.,"poke_score":2.,"wave_clear_score":3.,"engage_score":2.},
                "ad_bins":["<35% AD","35-45% AD","45-55% AD","55-65% AD",">=65% AD"],"front_groups":["0 front","1 front","2+ front"],
                "wave_groups":["wave lack","wave ok"],"engage_groups":["engage lack","engage ok"],"poke_groups":["poke lack","poke ok"]}}}))
        .unwrap()
    }

    #[test]
    fn chance_follows_the_formula_and_the_side() {
        let m = meta();
        let (tanks, mages) = ([1, 2, 3, 4, 5], [6, 7, 8, 9, 10]);
        // tanks: 0.15 for who they are, 0.4 * 0.9 AD, 5 fronts, one lack (poke), the front and damage pair
        let a = 0.15 + 0.4 * 0.9 + 0.5 - 0.2 + 0.3;
        let b = 0.40 + 0.4 * 0.1 - 0.2;
        let odds = |p: f64| (p / (1. - p)).ln();
        let got = m.draft_model.chance(&tanks, &mages, Some(true)).unwrap();
        assert!((odds(got) - (a - b + 0.08)).abs() < 1e-9);
        let back = m.draft_model.chance(&mages, &tanks, Some(false)).unwrap();
        assert!((got + back - 1.).abs() < 1e-9, "the two sides add up");
        assert!(m.draft_model.chance(&tanks[..4], &mages, None).is_none());
        assert!(m.draft_model.chance(&tanks, &[6, 7, 8, 9, 99], None).is_none(), "unknown champion");
        // a model we can't read leaves the rest alone
        let odd: Meta = serde_json::from_value(json!({"patch_prefix":"5","draftModel":{"kind":7}})).unwrap();
        assert!(odd.patch_prefix == "5" && odd.draft_model.chance(&tanks, &mages, None).is_none());
    }

    #[test]
    fn says_what_to_expect() {
        let m = build(&meta(), &[1, 2, 3, 4, 5], &[6, 7, 8, 9, 10], None);
        assert_eq!(m.physical, [Some(90), Some(10)]);
        assert!(m.tips[0].starts_with("90% of their damage is magic"), "{:?}", m.tips);
        assert!(m.tips[1].contains("heal a lot"));
        assert!(m.traits.iter().find(|t| t.0 == "Frontline").is_some_and(|t| t.1 > 0.9 && t.2 < -0.9));
        assert!(build(&Meta::default(), &[1], &[2], None).tips.is_empty());
    }

    #[test]
    fn finds_your_side_in_the_session() {
        let s = json!({"gameData":{"teamOne":[{"championId":1},{"championId":2}],"teamTwo":[{"championId":3},{"championId":4}]}});
        assert_eq!(teams(&s, 4), Some((vec![3, 4], vec![1, 2], false)));
        assert_eq!(teams(&s, 1).unwrap().2, true);
        assert!(teams(&s, 9).is_none() && teams(&json!({}), 1).is_none());
    }

    /// Against the published reference code, on the real download: `DRAFT_CASES=cases.json TIER_LIST=...`.
    #[test]
    fn matches_the_reference() {
        let (Ok(cases), Ok(list)) = (std::env::var("DRAFT_CASES"), std::env::var("TIER_LIST")) else { return };
        let meta: Meta = serde_json::from_slice(&std::fs::read(list).unwrap()).unwrap();
        let cases: Vec<(Vec<u32>, f64)> = serde_json::from_slice(&std::fs::read(cases).unwrap()).unwrap();
        assert!(!cases.is_empty());
        for (ids, p) in cases {
            let got = meta.draft_model.chance(&ids[..5], &ids[5..], Some(true)).unwrap();
            assert!((got - p).abs() < 1e-9, "{got} {p}");
        }
    }
}
