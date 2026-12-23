//! Match observations and build heuristics. Never modify empirical ratings.
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Offer {
    /// 1-4, or 0 for a bonus screen that doesn't use up a round.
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
    /// The app wasn't there from the start, so it can't know how many cards came before.
    #[serde(default)]
    pub late: bool,
    #[serde(default)]
    pub offers: Vec<Offer>,
    #[serde(default)]
    pub core: Vec<u32>,
    #[serde(default)]
    pub inventory: Vec<(u32, Vec<u32>)>,
    #[serde(default)]
    pub goal: Vec<u32>,
    /// What the draft gave you, before the match.
    #[serde(default)]
    pub chance: Option<f64>,
}

impl Journal {
    /// Samples are observed inventories, not an exact transaction log.
    pub fn observe_inventory(&mut self, seconds: u32, items: &[u32]) -> bool {
        let mut snapshot = items.to_vec();
        snapshot.sort_unstable();
        if let Some((time, previous)) = self.inventory.last() {
            if seconds < *time || &snapshot == previous {
                return false;
            }
        } else if snapshot.is_empty() {
            return false;
        }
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
        match offer.round {
            0 => {}
            n if self.late && self.picks == 0 => self.picks = n,
            _ => self.picks += 1,
        }
        self.offers.push(offer);
    }
    pub fn reopen(&mut self) -> Option<Offer> {
        let mut offer = self.offers.pop()?;
        let first = self.late && !self.offers.iter().any(|o| o.round > 0);
        self.picks = if first { 0 } else { self.picks.saturating_sub(u32::from(offer.round > 0)) };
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
            items.iter().filter_map(|id| dd.get(&id.to_string())).any(|it| it.stats.get(k).copied().unwrap_or_default() >= 25.)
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
fn supplies(source: &AugInfo, target: &AugInfo) -> Option<&'static str> {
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
}

/// Describe the connected component containing the candidate, including indirect links.
/// Only the explicit catalogue contributes to collection milestones.
pub fn interactions(meta: &Meta, champion: u32, picks: &[u32], candidate: u32, owned: &[u32]) -> Vec<String> {
    let Some(a) = meta.augs.get(&candidate.to_string()) else { return vec![] };
    let mut notes = vec![];
    for item in requirements(&a.name_en) {
        let have = owned.iter().any(|id| norm(&meta.item_name(*id)) == norm(item));
        notes.push(format!("{} {item}", if have { "Owned" } else { "Needs" }));
    }
    let desc = a.desc_en.to_lowercase();
    if desc.contains("immobiliz") || matches!(a.name_en.as_str(), "Cruelty" | "Courage of the Colossus" | "Slap Around") {
        let trigger = match meta.champ_name(champion) {
            "Nautilus" => "Passive root",
            "Annie" => "Passive stun",
            "Ashe" => "R stun",
            "Leona" => "Q stun",
            "Lux" => "Q root",
            "Malphite" => "R knock-up",
            "Janna" => "Q knock-up",
            _ => "Needs hard CC",
        };
        notes.push(format!("Trigger? {trigger}"));
    }
    let catalog = crate::combos::catalog(meta);
    let mut linked = vec![candidate];
    let mut shared = 0;
    let mut i = 0;
    while i < linked.len() {
        let from = linked[i];
        let source = &meta.augs[&from.to_string()];
        for &id in picks {
            if linked.contains(&id) {
                continue;
            }
            let Some(other) = meta.augs.get(&id.to_string()) else { continue };
            let known = catalog.iter().find(|&&(x, y, _)| (x, y) == (from, id) || (x, y) == (id, from));
            let kind = known.map(|t| t.2).or_else(|| supplies(source, other)).or_else(|| supplies(other, source));
            if let Some(kind) = kind {
                linked.push(id);
                if i == 0 {
                    let label = if known.is_some() { "Pair with" } else { "Pair?" };
                    notes.push(format!("{label} {}", other.name_en));
                    notes.push(format!("Pair / {kind}"));
                }
            } else if i == 0
                && a.cats
                    .iter()
                    .any(|c| matches!(c.as_str(), "ap" | "ad" | "crit" | "support" | "tank" | "cd") && other.cats.contains(c))
            {
                shared += 1;
            }
        }
        i += 1;
    }
    if linked.len() > 2 {
        notes.insert(0, format!("Chain of {} cards", linked.len()));
    }
    if linked.len() == 1 && shared > 0 {
        notes.push(format!("Shared tags ×{shared}"));
    }
    notes
}

pub struct PathFit<'a> {
    pub group: &'a Cluster,
    pub core: Vec<u32>,
    pub matches: usize,
    pub links: Vec<String>,
    pub cost: Option<u32>,
    pub changes: Vec<String>,
    score: usize,
}

impl PathFit<'_> {
    pub fn summary(&self) -> String {
        let cost = self.cost.map(|n| format!("~{n}g left")).unwrap_or_else(|| "price unknown".into());
        format!("{}/{} core owned · {cost}", self.matches, self.core.len())
    }
}

/// Compare cluster cores against a snapshot. No change to imported shop pages.
pub fn paths<'a>(
    detail: &'a ChampDetail,
    meta: &Meta,
    dd: &HashMap<String, DdItem>,
    items: &[u32],
    picks: &[u32],
) -> Vec<PathFit<'a>> {
    let mut paths = vec![];
    for g in &detail.clusters.groups {
        let core: Vec<_> = g.core.iter().map(|i| i.id).collect();
        if core.is_empty() {
            continue;
        }
        let matches = core.iter().filter(|id| items.contains(id)).count();
        let mut score = 12 * matches;
        score += 2 * items.iter().filter(|id| !core.contains(id) && g.options.iter().any(|i| i.id == **id)).count();
        let mut links = vec![];
        for aug in picks.iter().filter_map(|id| meta.augs.get(&id.to_string())) {
            let linked = requirements(&aug.name_en).iter().any(|n| core.iter().any(|id| norm(&meta.item_name(*id)) == norm(n)));
            if linked {
                score += 3;
                links.push(aug.name_en.clone());
            }
        }
        let cost = core_remaining(dd, &core, items, 0.);
        let mut changes = vec![];
        if core.iter().chain(items).all(|id| dd.contains_key(&id.to_string())) {
            for (key, label, scale) in [
                ("FlatMagicDamageMod", "AP", 1.),
                ("FlatPhysicalDamageMod", "AD", 1.),
                ("FlatHPPoolMod", "HP", 1.),
                ("FlatArmorMod", "armor", 1.),
                ("FlatSpellBlockMod", "MR", 1.),
                ("FlatCritChanceMod", "% crit", 100.),
                ("PercentAttackSpeedMod", "% AS", 100.),
            ] {
                let sum = |ids: &[u32]| ids.iter().filter_map(|id| dd[&id.to_string()].stats.get(key)).sum::<f64>();
                let delta = ((sum(&core) - sum(items)) * scale).round();
                if delta != 0. {
                    changes.push(format!("{delta:+.0} {label}"));
                }
            }
        }
        paths.push(PathFit { group: g, core, matches, links, cost, changes, score });
    }
    paths.sort_by_key(|p| std::cmp::Reverse(p.score));
    paths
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
            let wr = row.split_once("row-stat stat-win\"><strong>").and_then(|(_, s)| s.split_once('%')?.0.parse::<f64>().ok());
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
    core_remaining(dd, &[id], owned, gold)
}

/// The dearest missing component of `id` that `gold` pays for right now.
pub fn affordable_part(dd: &HashMap<String, DdItem>, id: u32, owned: &[u32], gold: f64) -> Option<u32> {
    fn walk(dd: &HashMap<String, DdItem>, id: u32, owned: &mut Vec<u32>, gold: f64, depth: u8, best: &mut Option<(u32, u32)>) {
        let Some(item) = dd.get(&id.to_string()).filter(|_| depth < 5) else { return };
        for part in item.from.iter().filter_map(|p| p.parse().ok()) {
            if let Some(i) = owned.iter().position(|v| *v == part) {
                owned.swap_remove(i);
            } else if let Some(cost) = remaining(dd, part, owned, 0.).filter(|c| *c as f64 <= gold) {
                if best.is_none_or(|b| cost > b.0) {
                    *best = Some((cost, part));
                }
            } else {
                walk(dd, part, owned, gold, depth + 1, best);
            }
        }
    }
    let mut best = None;
    walk(dd, id, &mut owned.to_vec(), gold, 0, &mut best);
    best.map(|b| b.1)
}

fn core_remaining(dd: &HashMap<String, DdItem>, core: &[u32], owned: &[u32], gold: f64) -> Option<u32> {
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
    let mut inventory = owned.to_vec();
    let mut total = 0.;
    for &id in core {
        let price = dd.get(&id.to_string())?.gold.total;
        if price <= 0. {
            return None;
        }
        total += (price - credit(dd, id, &mut inventory, 0)).max(0.);
    }
    Some((total - gold).max(0.).ceil() as u32)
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
        j.close(Offer { round: 1, choices: vec![(2, "S".into())], picked: Some(2), ..Default::default() });
        assert_eq!((j.picks, j.picked().next()), (1, Some(2)));
        // a bonus screen is remembered but doesn't use up a round
        j.close(Offer { choices: vec![(3170, "A".into())], picked: Some(3170), ..Default::default() });
        assert_eq!((j.picks, j.offers.len()), (1, 2));
        j.reopen();
        assert_eq!((j.picks, j.offers.len()), (1, 1));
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
        let meta: Meta = serde_json::from_value(json!({"champs":{"1":{"comp":{"magic":80,"phys":20,"sustain":3}}}})).unwrap();
        let dd = serde_json::from_value(json!({"5":{"stats":{"FlatSpellBlockMod":50}}})).unwrap();
        let enemy = opposition(&meta, &dd, &[(1, vec![5, 5]), (1, vec![5])]);
        assert_eq!(enemy.resist, 2);
        let mut b = BuildProfile::default();
        b.cats.insert("ap");
        let grade = |name| shard_fit(SHARD_BASE + SHARDS.iter().position(|(n, _)| *n == name).unwrap() as u32, &b, &enemy).0;
        assert!(grade("Magic Resist") < grade("Armor"));
        assert!(grade("Ability Power") < grade("Attack Damage"));
        assert!(situational(&b, &enemy, &[], &meta).iter().any(|s| s.contains("Void Staff")));
    }
    #[test]
    fn route_accounts_for_picks_but_respects_existing_core() {
        let meta: Meta = serde_json::from_value(json!({"augs":{"1":{"cats":["ap"]},"2":{"name_en":"Upgrade Luden"}},"itemLut":{"2":{"e":"Luden"}}})).unwrap();
        let detail: ChampDetail = serde_json::from_value(
            json!({"itemClusters":{"groups":[{"name_en":"AD","core":[{"id":1}]},{"name_en":"AP","core":[{"id":2}]}]}}),
        )
        .unwrap();
        let dd = serde_json::from_value(json!({"2":{"gold":{"total":2800},"stats":{"FlatMagicDamageMod":90}}})).unwrap();
        let mut j = Journal::default();
        let selected = |items: &[u32], j: &Journal| {
            paths(&detail, &meta, &dd, items, &j.picked().collect::<Vec<_>>())[0].group.name_en.clone()
        };
        assert_eq!(selected(&[], &j), "AD");
        j.close(Offer { choices: vec![(1, "A".into())], picked: Some(1), ..Default::default() });
        assert_eq!(selected(&[], &j), "AD"); // sharing a category proves nothing
        j.close(Offer { choices: vec![(2, "B".into())], picked: Some(2), ..Default::default() });
        assert_eq!(selected(&[], &j), "AP"); // needing one of its items does
        assert_eq!(selected(&[1], &j), "AD");
        assert_eq!(requirements("Urf's Champion").len(), 0);
        assert_eq!(requirements("Wooglet's Witchcap").len(), 2);
    }
    #[test]
    fn chains_connect_indirect_cards_and_ignore_duplicates() {
        let mut m = Meta::default();
        for (id, name) in [(1, "Recursion"), (2, "With Haste"), (3, "Eureka"), (4, "Infinite Recursion"), (5, "Cruelty")] {
            m.augs.entry(id.to_string()).or_default().name_en = name.into();
        }
        m.champs.entry("22".into()).or_default().name_en = "Ashe".into();
        assert_eq!(interactions(&m, 22, &[2, 3, 4, 4], 1, &[])[0], "Chain of 4 cards");
        assert!(interactions(&m, 22, &[3, 4], 1, &[]).is_empty());
        assert!(interactions(&m, 22, &[], 5, &[])[0].contains("R stun"));
    }
    #[test]
    fn recipe_credit_is_not_double_counted() {
        let dd=serde_json::from_value(json!({"1":{"gold":{"total":300}},"2":{"gold":{"total":900},"from":["1","1"]},"3":{"gold":{"total":2000},"from":["2","1"]}})).unwrap();
        assert_eq!(core_remaining(&dd, &[2, 3], &[1], 100.), Some(2500));
        assert_eq!(remaining(&dd, 3, &[1], 100.), Some(1600));
        assert_eq!(remaining(&dd, 3, &[2, 1], 100.), Some(700));
        assert_eq!(remaining(&dd, 3, &[2, 1], 810.), Some(0));
        assert_eq!(affordable_part(&dd, 3, &[], 1000.), Some(2));
        assert_eq!(affordable_part(&dd, 3, &[], 500.), Some(1));
        assert_eq!(affordable_part(&dd, 3, &[2], 500.), Some(1));
        assert_eq!(affordable_part(&dd, 3, &[2, 1], 700.), None);
        assert_eq!(affordable_part(&dd, 3, &[], 100.), None);
    }
}

#[test]
fn inventory_tracks_changes_and_ignores_slot_order_and_rewinds() {
    let mut j: Journal = serde_json::from_str(r#"{"start":1,"picks":0}"#).unwrap();
    assert!(!j.observe_inventory(1, &[]));
    assert!(j.observe_inventory(3, &[4, 2, 2]));
    assert!(!j.observe_inventory(5, &[2, 4, 2]));
    assert!(!j.observe_inventory(2, &[2]));
    assert!(j.observe_inventory(7, &[4, 2]));
    assert_eq!(j.inventory.len(), 2);
}
