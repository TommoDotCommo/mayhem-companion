//! Match observations and build heuristics. Never modify empirical ratings.
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Offer {
    pub round: u32,
    pub choices: Vec<(u32, String)>,
    pub picked: Option<u32>,
    pub rerolled: Vec<u32>,
    #[serde(default)]
    pub recorded: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Journal {
    pub start: f64,
    pub picks: u32,
    #[serde(default)]
    pub offers: Vec<Offer>,
    #[serde(default)]
    pub core: Vec<u32>,
    #[serde(default)]
    pub inventory: Vec<(u32, Vec<u32>)>,
    #[serde(default)]
    pub goal: Vec<u32>,
}

impl Journal {
    /// Samples are observed inventories, not an exact transaction log.
    pub fn observe_inventory(&mut self, seconds: u32, items: &[u32]) -> bool {
        let mut snapshot = items.to_vec();
        snapshot.sort_unstable();
        if let Some((time, previous)) = self.inventory.last() {
            if seconds < *time || &snapshot == previous { return false; }
        } else if snapshot.is_empty() { return false; }
        self.inventory.push((seconds, snapshot));
        true
    }

    pub fn picked(&self) -> impl Iterator<Item = u32> + '_ {
        self.offers.iter().filter_map(|o| o.picked)
    }
    pub fn close(&mut self, offer: Offer) {
        if offer.choices.is_empty() || offer.choices.iter().any(|(id, _)| shard(*id).is_some()) {
            return;
        }
        self.picks += 1;
        self.offers.push(offer);
    }
    pub fn reopen(&mut self) -> Option<Offer> {
        let mut offer = self.offers.pop()?;
        self.picks = self.picks.saturating_sub(1);
        offer.picked = None;
        Some(offer)
    }
}

// Reserved only within the scanner. Never sent to the game or looked up as augments.
pub const SHARD_BASE: u32 = 0xf0000000;
pub const SHARDS: &[(&str, &str)] = &[
    ("Attack Damage", "ad"),
    ("Ability Haste", "cd"),
    ("Ability Power", "ap"),
    ("Armor", "tank"),
    ("Attack Speed", "ad"),
    ("Critical", "crit"),
    ("Health", "tank"),
    ("Swiftness", ""),
    ("Might", ""),
    ("Unbreakable", "tank"),
    ("Lethality", "ad"),
    ("Magic Penetration", "ap"),
    ("Magic Resist", "tank"),
    ("Critical Strike", "crit"),
    ("Critical Damage", "crit"),
    ("Health and Size", "tank"),
    ("Armor Penetration", "ad"),
    ("Heal & Shield Power", "support"),
    ("Move Speed", ""),
    ("Omnivamp", ""),
    ("Tenacity", "tank"),
    ("Magic Resistance", "tank"),
    ("Critical Strike Chance", "crit"),
    ("Movement Speed", ""),
];
pub fn shard(id: u32) -> Option<(&'static str, &'static str)> {
    SHARDS.get(id.checked_sub(SHARD_BASE)? as usize).copied()
}

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Opposition {
    pub physical: Option<u32>,
    pub armor: usize,
    pub resist: usize,
    pub sustain: usize,
}
pub fn opposition(meta: &Meta, dd: &HashMap<String, DdItem>, enemies: &[(u32, Vec<u32>)]) -> Opposition {
    let mut out = Opposition::default();
    let (mut phys, mut magic) = (0., 0.);
    for (cid, items) in enemies {
        if let Some(c) = meta.champs.get(&cid.to_string()) {
            let stat = |s: &str| c.comp.get(s).copied().unwrap_or_default();
            phys += stat("phys");
            magic += stat("magic");
            if stat("sustain") >= 2.5 {
                out.sustain += 1;
            }
        }
        let has = |k: &str| {
            items
                .iter()
                .filter_map(|id| dd.get(&id.to_string()))
                .any(|it| it.stats.get(k).copied().unwrap_or_default() >= 25.)
        };
        if has("FlatArmorMod") {
            out.armor += 1;
        }
        if has("FlatSpellBlockMod") {
            out.resist += 1;
        }
    }
    if phys + magic > 0. {
        out.physical = Some((phys * 100. / (phys + magic)).round() as u32);
    }
    out
}

pub fn shard_fit(id: u32, build: &BuildProfile, enemy: &Opposition) -> (Tier, String) {
    let Some((name, cat)) = shard(id) else { return (Tier::B, String::new()) };
    let defense = match name {
        "Armor" => enemy.physical,
        "Magic Resist" | "Magic Resistance" => enemy.physical.map(|p| 100 - p),
        _ => None,
    };
    if let Some(p) = defense {
        let kind = if name == "Armor" { "physical" } else { "magic" };
        return (
            if p >= 60 {
                Tier::A
            } else if p <= 35 {
                Tier::C
            } else {
                Tier::B
            },
            format!("~{p}% {kind} mix"),
        );
    }
    if build.cats.contains(cat) {
        return (Tier::A, format!("{} build", cat.to_uppercase()));
    }
    if cat.is_empty() || cat == "tank" || cat == "cd" || build.cats.is_empty() {
        return (Tier::B, "General utility".into());
    }
    (Tier::C, format!("{} stat", cat.to_uppercase()))
}

pub fn requirements(name: &str) -> Vec<&str> {
    match name {
        "Steel Your Heart" => vec!["Heartsteel"],
        "Wooglet's Witchcap" => vec!["Rabadon's Deathcap", "Zhonya's Hourglass"],
        "Upgrade Zhonya's" => vec!["Zhonya's Hourglass"],
        "Upgrade Collector" => vec!["The Collector"],
        "Upgrade Immolate" | "Upgrade Sheen" => vec![],
        _ => name.strip_prefix("Upgrade ").into_iter().collect(),
    }
}
pub fn links(meta: &Meta, journal: &Journal, aug: &AugInfo, owned: &[u32]) -> Vec<String> {
    let mut notes = vec![];
    for item in requirements(&aug.name_en) {
        let have = owned.iter().any(|id| norm(&meta.item_name(*id)) == norm(item));
        notes.push(format!("{} {item}", if have { "Owned" } else { "Needs" }));
    }
    for other in journal.picked().filter_map(|id| meta.augs.get(&id.to_string())) {
        // Look for an effect that supplies a trigger consumed by the other augment.
        let supplies = |source: &AugInfo, target: &AugInfo| {
            let s = source.desc_en.to_lowercase();
            let t = target.desc_en.to_lowercase();
            if (s.contains("apply on-hit effects") || s.contains("applies on-hit effects"))
                && (t.starts_with("on-hit ") || t.contains("damage on-hit") || t.contains("burn on-hit"))
            {
                Some("On-hit")
            } else if (s.contains("crit chance") || s.contains("critical strike chance"))
                && (t.contains("by critical strikes")
                    || t.contains("on critical strikes")
                    || t.contains("critically strike")
                    || t.contains("your crit chance"))
            {
                Some("Crit")
            } else {
                None
            }
        };
        if let Some(kind) = supplies(aug, other).or_else(|| supplies(other, aug)) {
            notes.push(format!("{kind} + {}", other.name_en));
            return notes;
        }
    }
    let n = journal
        .picked()
        .filter_map(|id| meta.augs.get(&id.to_string()))
        .filter(|other| {
            aug.cats.iter().any(|c| {
                matches!(c.as_str(), "ap" | "ad" | "crit" | "support" | "tank" | "cd") && other.cats.contains(c)
            })
        })
        .count();
    if n > 0 {
        notes.push(format!("Shared tags ×{n}"));
    }
    notes
}

pub fn route<'a>(
    detail: &'a ChampDetail,
    meta: &Meta,
    dd: &HashMap<String, DdItem>,
    items: &[u32],
    journal: &Journal,
) -> Option<&'a Cluster> {
    let score = |g: &Cluster| {
        let core: Vec<_> = g.core.iter().map(|i| i.id).collect();
        let profile = build_profile(dd, &core);
        let mut points = 0;
        for id in items {
            if core.contains(id) {
                points += 12
            } else if g.options.iter().any(|i| i.id == *id) {
                points += 2
            }
        }
        for aug in journal.picked().filter_map(|id| meta.augs.get(&id.to_string())) {
            if matches!(augment_fit(&aug.cats, &profile), Some((Fit::Fits, _))) {
                points += 1
            }
            if requirements(&aug.name_en).iter().any(|n| core.iter().any(|id| meta.item_name(*id) == *n)) {
                points += 3
            }
        }
        points
    };
    detail.clusters.groups.iter().rev().max_by_key(|g| score(g))
}

pub fn situational(build: &BuildProfile, enemy: &Opposition, items: &[u32], meta: &Meta) -> Vec<String> {
    let mut options = vec![];
    let ap = build.cats.contains("ap");
    let ad = build.cats.contains("ad");
    let mut add = |name: &str, why: &str| {
        if !items.iter().any(|id| meta.item_name(*id) == name) {
            options.push(format!("{name} ({why})"))
        }
    };
    if enemy.armor >= 2 && ad {
        add("Lord Dominik's Regards", "armor")
    }
    if enemy.resist >= 2 && ap {
        add("Void Staff", "MR")
    }
    if enemy.sustain >= 1 && (ap || ad) {
        add(if ap { "Morellonomicon" } else { "Mortal Reminder" }, "sustain")
    }
    if enemy.physical.is_some_and(|p| p >= 65) && ap {
        add("Zhonya's Hourglass", "physical")
    }
    if enemy.physical.is_some_and(|p| p <= 35) && ad {
        add("Maw of Malmortius", "magic")
    }
    options
}

#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Reference {
    pub order: String,
    pub win_rates: HashMap<u32, f64>,
}
impl Reference {
    pub fn parse(html: &str, patch: &str) -> Option<Self> {
        if patch.is_empty() || !html.contains(&format!("Game version: v{patch}\"")) {
            return None;
        }
        let mut result = Self::default();
        if let Some((_, tail)) = html.split_once("summary-skill-order\" aria-label=\"") {
            let order = tail.split('"').next()?.replace("&gt;", "");
            if order.len() == 3 && ['Q', 'W', 'E'].iter().all(|c| order.contains(*c)) {
                result.order = order;
            }
        }
        for row in html.split("augment-detail-row-link").skip(1) {
            let Some((row, _)) = row.split_once("</a>") else { continue };
            let id = row.split_once("/assets/augment/").and_then(|(_, s)| s.split('-').next()?.parse().ok());
            let wr = row
                .split_once("row-stat stat-win\"><strong>")
                .and_then(|(_, s)| s.split_once('%')?.0.parse::<f64>().ok());
            if let (Some(id), Some(wr)) = (id, wr) {
                if (0.0..=100.0).contains(&wr) {
                    result.win_rates.insert(id, wr / 100.);
                }
            }
        }
        (!result.order.is_empty() || !result.win_rates.is_empty()).then_some(result)
    }
    pub fn skill_line(&self, level: u32, abilities: &serde_json::Value) -> Option<String> {
        if self.order.is_empty() {
            return None;
        }
        let order = self.order.chars().map(|c| c.to_string()).collect::<Vec<_>>();
        let mut line = order.join(" → ");
        let ranks: Option<Vec<_>> = order.iter().map(|k| abilities[k]["abilityLevel"].as_u64()).collect();
        if let (Some(ranks), Some(r)) = (ranks, abilities["R"]["abilityLevel"].as_u64()) {
            let spent = ranks.iter().sum::<u64>() + r;
            let next = (spent + 1).max(level as u64);
            if next <= 18 && ranks.iter().all(|n| (1..=5).contains(n)) && r <= 3 {
                let ult = [6, 11, 16].into_iter().filter(|l| *l <= next).count() as u64;
                let key = if r < ult {
                    Some("R")
                } else {
                    order.iter().zip(ranks).find(|(_, n)| *n < 5 && *n < next.div_ceil(2)).map(|(k, _)| k.as_str())
                };
                if let Some(k) = key {
                    line += &format!("  ·  Lv {next} option {k}")
                }
            }
        }
        Some(line)
    }
}

/// Conservative inner card rectangle excludes the reroll button below the body.
pub fn on_card(x: f32, y: f32, cx: f32, title: f32, height: f32) -> bool {
    (x - cx).abs() < height * 7. && (title - height * 11. ..=title + height * 9.).contains(&y)
}

/// Known English shard values. Unknown values (including patch changes) abstain.
/// The same stat can appear in multiple rarities.
pub fn shard_rarity(id: u32, value: f32) -> Option<&'static str> {
    let (name, _) = shard(id)?;
    let (silver, gold, prismatic) = match name {
        "Attack Damage" | "Ability Haste" | "Attack Speed" => (11., 35., 0.),
        "Ability Power" => (15., 50., 0.),
        "Armor" => (12., 45., 0.),
        "Magic Resist" | "Magic Resistance" => (14., 45., 0.),
        "Critical" | "Critical Strike" | "Critical Strike Chance" => (8., 25., 0.),
        "Health" => (110., 375., 0.),
        "Lethality" => (8., 20., 0.),
        "Magic Penetration" => (8., 18., 17.5),
        "Swiftness" => (10., 25., 0.),
        "Might" => (8., 25., 0.),
        "Unbreakable" => (10., 30., 0.),
        "Armor Penetration" => (0., 0., 17.5),
        "Critical Damage" | "Heal & Shield Power" => (0., 0., 25.),
        "Health and Size" | "Move Speed" | "Movement Speed" => (0., 0., 15.),
        "Omnivamp" => (0., 0., 20.),
        "Tenacity" => (0., 0., 30.),
        _ => return None,
    };
    if value <= 0. {
        None
    } else if value == silver {
        Some("Silver")
    } else if value == gold {
        Some("Gold")
    } else if value == prismatic {
        Some("Prismatic")
    } else {
        None
    }
}

/// Discount each owned component at most once, including subcomponents.
pub fn remaining(dd: &HashMap<String, DdItem>, id: u32, owned: &[u32], gold: f64) -> Option<u32> {
    fn credit(dd: &HashMap<String, DdItem>, id: u32, owned: &mut Vec<u32>, depth: u8) -> f64 {
        let Some(item) = dd.get(&id.to_string()) else { return 0. };
        if let Some(i) = owned.iter().position(|v| *v == id) {
            owned.swap_remove(i);
            return item.gold.total;
        }
        if depth >= 5 {
            return 0.;
        }
        item.from.iter().filter_map(|part| part.parse().ok()).map(|p| credit(dd, p, owned, depth + 1)).sum()
    }
    let price = dd.get(&id.to_string())?.gold.total;
    (price > 0.).then(|| (price - credit(dd, id, &mut owned.to_vec(), 0) - gold).max(0.).ceil() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn reopen_rolls_back_and_shards_never_advance() {
        let mut j = Journal::default();
        j.close(Offer { choices: vec![(SHARD_BASE, "A".into())], ..Default::default() });
        assert_eq!(j.picks, 0);
        j.close(Offer { choices: vec![(2, "S".into())], picked: Some(2), ..Default::default() });
        assert_eq!(j.picked().next(), Some(2));
        let mut restored: Journal = serde_json::from_slice(&serde_json::to_vec(&j).unwrap()).unwrap();
        assert_eq!(restored.reopen().unwrap().picked, None);
        assert_eq!(restored, Journal::default());
        assert!(on_card(510., 410., 500., 400., 20.));
        assert!(!on_card(510., 700., 500., 400., 20.));
        assert!(!on_card(705., 410., 500., 400., 20.));
    }
    #[test]
    fn reference_requires_same_patch_and_valid_priority() {
        let page = r#"Game version: v16.24" summary-skill-order" aria-label="Q&gt;E&gt;W" augment-detail-row-link /assets/augment/1388-x.webp row-stat stat-win"><strong>54.5%</strong></a>"#;
        let r = Reference::parse(page, "16.24").unwrap();
        assert_eq!(r.order, "QEW");
        assert_eq!(r.win_rates[&1388], 0.545);
        assert!(Reference::parse(page, "16.2").is_none());
        assert!(Reference::parse("missing", "16.24").is_none());
        let mut abilities =
            json!({"Q":{"abilityLevel":3},"W":{"abilityLevel":1},"E":{"abilityLevel":1},"R":{"abilityLevel":0}});
        assert!(r.skill_line(5, &abilities).unwrap().ends_with("option R"));
        abilities["R"]["abilityLevel"] = json!(1);
        assert!(r.skill_line(6, &abilities).unwrap().ends_with("option Q"));
        assert_eq!(r.skill_line(6, &json!({})).unwrap(), "Q → E → W");
    }
    #[test]
    fn resistance_tie_break_and_build_fit() {
        let meta: Meta =
            serde_json::from_value(json!({"champs":{"1":{"comp":{"magic":80,"phys":20,"sustain":3}}}})).unwrap();
        let dd = serde_json::from_value(json!({"5":{"stats":{"FlatSpellBlockMod":50}}})).unwrap();
        let enemy = opposition(&meta, &dd, &[(1, vec![5, 5]), (1, vec![5])]);
        assert_eq!(enemy.resist, 2);
        let mut b = BuildProfile::default();
        b.cats.insert("ap");
        let grade =
            |name| shard_fit(SHARD_BASE + SHARDS.iter().position(|(n, _)| *n == name).unwrap() as u32, &b, &enemy).0;
        assert!(grade("Magic Resist") < grade("Armor"));
        assert!(grade("Ability Power") < grade("Attack Damage"));
        assert!(situational(&b, &enemy, &[], &meta).iter().any(|s| s.contains("Void Staff")));
    }
    #[test]
    fn route_accounts_for_picks_but_respects_existing_core() {
        let meta: Meta = serde_json::from_value(json!({"augs":{"1":{"cats":["ap"]}}})).unwrap();
        let detail: ChampDetail = serde_json::from_value(
            json!({"itemClusters":{"groups":[{"name_en":"AD","core":[{"id":1}]},{"name_en":"AP","core":[{"id":2}]}]}}),
        )
        .unwrap();
        let dd =
            serde_json::from_value(json!({"2":{"gold":{"total":2800},"stats":{"FlatMagicDamageMod":90}}})).unwrap();
        let mut j = Journal::default();
        let selected = |items: &[u32], j: &Journal| route(&detail, &meta, &dd, items, j).unwrap().name_en.clone();
        assert_eq!(selected(&[], &j), "AD");
        j.close(Offer { choices: vec![(1, "A".into())], picked: Some(1), ..Default::default() });
        assert_eq!(selected(&[], &j), "AP");
        assert_eq!(selected(&[1], &j), "AD");
        assert_eq!(requirements("Urf's Champion").len(), 0);
        assert_eq!(requirements("Wooglet's Witchcap").len(), 2);
    }
    #[test]
    fn recipe_credit_is_not_double_counted() {
        let dd=serde_json::from_value(json!({"1":{"gold":{"total":300}},"2":{"gold":{"total":900},"from":["1","1"]},"3":{"gold":{"total":2000},"from":["2","1"]}})).unwrap();
        assert_eq!(remaining(&dd, 3, &[1], 100.), Some(1600));
        assert_eq!(remaining(&dd, 3, &[2, 1], 100.), Some(700));
        assert_eq!(remaining(&dd, 3, &[2, 1], 810.), Some(0));
    }
}

#[test]
fn inventory_tracks_changes_and_ignores_slot_order_and_rewinds() {
    let mut j: Journal = serde_json::from_str(r#"{"start":1,"picks":0}"#).unwrap();
    assert!(!j.observe_inventory(1,&[]));
    assert!(j.observe_inventory(3,&[4,2,2]));
    assert!(!j.observe_inventory(5,&[2,4,2]));
    assert!(!j.observe_inventory(2,&[2]));
    assert!(j.observe_inventory(7,&[4,2]));
    assert_eq!(j.inventory.len(),2);
}
