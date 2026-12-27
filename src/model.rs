//! arammeta.com data models, tier maths, build detection and augment fit.

use crate::config::{Config, Cutoffs};
use crate::prior::{Own, OWN_GAMES, ROUND_GAMES};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

// ------------------------------------------------------------------ tiers

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Tier {
    SPlus,
    S,
    A,
    B,
    C,
    D,
    F,
}

impl Tier {
    pub const ALL: [Tier; 7] = [Tier::SPlus, Tier::S, Tier::A, Tier::B, Tier::C, Tier::D, Tier::F];

    /// From how it's written, maybe with more after it: "S+ 2/153".
    pub fn read(text: &str) -> Option<Tier> {
        let first = text.split(' ').next()?;
        Tier::ALL.into_iter().find(|t| t.label() == first)
    }

    pub fn from_delta(delta: f64, c: &Cutoffs) -> Tier {
        match delta {
            d if d >= c.s_plus => Tier::SPlus,
            d if d >= c.s => Tier::S,
            d if d >= c.a => Tier::A,
            d if d >= c.b => Tier::B,
            d if d >= c.c => Tier::C,
            d if d >= c.d => Tier::D,
            _ => Tier::F,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tier::SPlus => "S+",
            Tier::S => "S",
            Tier::A => "A",
            Tier::B => "B",
            Tier::C => "C",
            Tier::D => "D",
            Tier::F => "F",
        }
    }

    pub fn rgb(self) -> [u8; 3] {
        match self {
            Tier::SPlus => [0xff, 0x38, 0x86],
            Tier::S => [0xff, 0x6b, 0x3d],
            Tier::A => [0xf5, 0xc5, 0x18],
            Tier::B => [0x8e, 0xc4, 0x41],
            Tier::C => [0x3a, 0xa0, 0xff],
            Tier::D => [0x8a, 0x90, 0x9a],
            Tier::F => [0xe2, 0x47, 0x4f],
        }
    }

    /// What its letter turns into towards the top: S+ is on fire.
    pub fn top_rgb(self) -> [u8; 3] {
        if self == Tier::SPlus { [0xff, 0xc2, 0x2e] } else { self.rgb() }
    }

    /// The hard edge under its letter.
    pub fn edge_rgb(self) -> [u8; 3] {
        match self {
            Tier::SPlus => [0x86, 0x0b, 0x50],
            Tier::S => [0x96, 0x2a, 0x0a],
            Tier::A => [0x94, 0x62, 0x00],
            Tier::B => [0x44, 0x72, 0x14],
            Tier::C => [0x10, 0x52, 0xa3],
            Tier::D => [0x47, 0x4c, 0x56],
            Tier::F => [0x7a, 0x10, 0x1b],
        }
    }
}

// ------------------------------------------------------------------ arammeta models

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Meta {
    pub champs: HashMap<String, ChampInfo>,
    pub augs: HashMap<String, AugInfo>,
    #[serde(rename = "augCategories")]
    pub aug_categories: AugCategories,
    #[serde(rename = "itemLut")]
    pub item_lut: HashMap<String, ItemLut>,
    pub patch_prefix: String,
    pub ddv: String,
    pub min_games_per_pair: f64,
    pub recommendation_composition: CompositionRules,
    pub team_score: TeamScore,
    #[serde(rename = "draftModel", deserialize_with = "crate::matchup::lenient")]
    pub draft_model: crate::matchup::DraftModel,
    #[serde(rename = "patchChanges")]
    pub patch_changes: PatchChanges,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct PatchChanges {
    #[serde(rename = "currentGames")]
    pub current_games: f64,
    #[serde(rename = "currentPatch")]
    pub current_patch: String,
    #[serde(rename = "baselinePatch")]
    pub baseline_patch: String,
    #[serde(rename = "baselineGames")]
    pub baseline_games: f64,
    #[serde(rename = "heroRisers")]
    pub hero_risers: Vec<PatchChange>,
    #[serde(rename = "heroFallers")]
    pub hero_fallers: Vec<PatchChange>,
    #[serde(rename = "itemRisers")]
    pub item_risers: Vec<PatchChange>,
    #[serde(rename = "itemFallers")]
    pub item_fallers: Vec<PatchChange>,
    #[serde(rename = "augmentRisers")]
    pub augment_risers: Vec<PatchChange>,
    #[serde(rename = "augmentFallers")]
    pub augment_fallers: Vec<PatchChange>,
}

#[derive(Debug, Default, Deserialize, Clone)]
#[serde(default)]
pub struct PatchChange {
    pub id: u32,
    pub name_en: String,
    pub current_wr: f64,
    pub baseline_wr: f64,
    pub delta: f64,
    pub current_games: f64,
    pub baseline_games: f64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct CompositionRules {
    pub lack_thresholds: HashMap<String, f64>,
    /// Trained adjustments by team shape, e.g. "ad_front" -> "1 front|45-55% AD" -> +0.0156.
    pub tables: HashMap<String, HashMap<String, f64>>,
    pub table_weights: HashMap<String, f64>,
    pub clamp: f64,
}

/// Weights of arammeta's trained team model.
#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct TeamScore {
    pub pair_logit_weight: f64,
    pub composition_logit_weight: f64,
}

impl Default for TeamScore {
    fn default() -> Self {
        Self { pair_logit_weight: 6.0, composition_logit_weight: 0.75 }
    }
}

#[derive(Debug, Default, Deserialize, Clone)]
#[serde(default)]
pub struct ChampionPair {
    pub id: u32,
    pub g: f64,
    pub lift: f64,
}

#[derive(Debug, Default, Deserialize, Clone)]
#[serde(default)]
pub struct ChampInfo {
    pub name_en: String,
    pub alias: String,
    pub image: String,
    pub tags: Vec<String>,
    pub pairs: Vec<ChampionPair>,
    pub comp: HashMap<String, f64>,
    pub wr: f64,
    pub g: f64,
}

#[derive(Debug, Default, Deserialize, Clone)]
#[serde(default)]
pub struct AugInfo {
    pub name_en: String,
    pub icon: String,
    pub rarity: String,
    pub desc_en: String,
    pub cats: Vec<String>,
    /// The game's own card tags. Loosely typed: a change here mustn't cost us the whole list.
    #[serde(rename = "displayTags")]
    pub display_tags: serde_json::Value,
    pub wr: f64,
    pub g: f64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct AugCategories {
    pub order: Vec<String>,
    pub labels: HashMap<String, CatLabel>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct CatLabel {
    pub en: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ItemLut {
    pub e: String,
    pub p: f64,
}

#[derive(Debug, Default, Deserialize, Clone)]
#[serde(default)]
pub struct ChampDetail {
    pub top: HashMap<String, Vec<AugStat>>,
    pub bot: HashMap<String, Vec<AugStat>>,
    #[serde(rename = "poolAugments")]
    pub pool: Vec<AugStat>,
    pub items: Combos,
    #[serde(rename = "singleItems")]
    pub single_items: Combos,
    pub boots: Combos,
    pub spells: Combos,
    #[serde(rename = "itemClusters")]
    pub clusters: Clusters,
    /// What to expect of each augment before counting this champion's own games (see `prior`).
    #[serde(skip)]
    pub prior: HashMap<u32, (f64, [f64; 4])>,
}

#[derive(Debug, Default, Deserialize, Clone)]
#[serde(default)]
pub struct AugStat {
    pub id: u32,
    pub g: f64,
    pub wr: f64,
    pub lift: f64,
    pub slots: Vec<Option<Slot>>,
}

#[derive(Debug, Default, Deserialize, Clone, Copy)]
#[serde(default)]
pub struct Slot {
    pub g: f64,
    pub wr: f64,
    pub lift: f64,
    #[serde(rename = "rawWr")]
    pub raw_wr: Option<f64>,
}

#[derive(Debug, Default, Deserialize, Clone)]
#[serde(default)]
pub struct Combos {
    pub top: Vec<Combo>,
    pub bot: Vec<Combo>,
    /// Bought often, but winning less than the champion's average.
    #[serde(rename = "popularBad")]
    pub popular_bad: Vec<Combo>,
}

#[derive(Debug, Default, Deserialize, Clone)]
#[serde(default)]
pub struct Combo {
    pub name_en: String,
    pub g: f64,
    pub wr: f64,
    pub lift: f64,
    pub pick: f64,
    pub items: Vec<ItemRef>,
}

#[derive(Debug, Default, Deserialize, Clone)]
#[serde(default)]
pub struct ItemRef {
    pub id: u32,
    pub name_en: String,
    pub icon: String,
    pub g: f64,
    pub wr: f64,
    pub pick: f64,
}

#[derive(Debug, Default, Deserialize, Clone)]
#[serde(default)]
pub struct Clusters {
    pub groups: Vec<Cluster>,
}

#[derive(Debug, Default, Deserialize, Clone)]
#[serde(default)]
pub struct Cluster {
    pub name_en: String,
    pub core: Vec<ItemRef>,
    pub g: f64,
    pub wr: f64,
    pub pick: f64,
    pub options: Vec<ItemRef>,
    pub tail: Vec<ItemRef>,
    /// The most common full build in this cluster (boots included).
    pub completion: Vec<ItemRef>,
    #[serde(rename = "routeBoot")]
    pub route_boot: Option<ItemRef>,
}

/// augment-stats.json: champion id -> rarity -> augment stats (for "best champions" lookups).
pub type AugStatsFile = HashMap<String, HashMap<String, Vec<AugStat>>>;

/// Data Dragon item.json "data" entries (only what build detection and buy orders need).
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct DdItem {
    pub name: String,
    pub tags: Vec<String>,
    pub gold: DdGold,
    pub stats: HashMap<String, f64>,
    /// Recipe: the items this one is built from.
    pub from: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct DdGold {
    pub total: f64,
}

#[derive(Debug, Default, Deserialize)]
pub struct DdItemFile {
    pub data: HashMap<String, DdItem>,
}

pub const RARITIES: [(&str, &str, [u8; 3]); 3] = [
    ("kPrismatic", "Prismatic", [0xe3, 0xb8, 0xff]),
    ("kGold", "Gold", [0xe8, 0xae, 0x5c]),
    ("kSilver", "Silver", [0xc3, 0xca, 0xd4]),
];

pub fn norm(text: &str) -> String {
    text.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

impl Meta {
    pub fn champ_name(&self, cid: u32) -> &str {
        self.champs.get(&cid.to_string()).map(|c| c.name_en.as_str()).unwrap_or("?")
    }

    pub fn find_champ(&self, name: &str) -> Option<u32> {
        let key = norm(name);
        self.champs
            .iter()
            .find(|(_, c)| norm(&c.alias) == key || norm(&c.name_en) == key)
            .and_then(|(id, _)| id.parse().ok())
    }

    pub fn item_icon(&self, id: u32) -> String {
        format!("https://ddragon.leagueoflegends.com/cdn/{}/img/item/{id}.png", self.ddv)
    }

    pub fn item_name(&self, id: u32) -> String {
        self.item_lut.get(&id.to_string()).map(|i| i.e.clone()).unwrap_or_else(|| id.to_string())
    }

    pub fn aug_icon(&self, id: u32) -> Option<String> {
        let a = self.augs.get(&id.to_string())?;
        if a.icon.is_empty() {
            return None;
        }
        Some(if a.icon.starts_with("http") { a.icon.clone() } else { format!("https://arammeta.com/{}", a.icon) })
    }

    pub fn cat_label(&self, cat: &str) -> String {
        self.aug_categories.labels.get(cat).map(|l| l.en.clone()).unwrap_or_else(|| cat.to_string())
    }

    /// What an augment gives, in words: the first three of its categories. The site tags anything
    /// that mentions damage as "amp", so that one also needs the game's own Damage tag (1).
    pub fn kinds(&self, a: &AugInfo) -> Vec<String> {
        let damage = a.display_tags.as_array().map_or(true, |t| t.is_empty() || t.contains(&1.into()));
        let shown = |c: &str| c != "new" && (c != "amp" || damage) && a.cats.iter().any(|x| x == c);
        let mut kinds: Vec<String> =
            CAT_ORDER.iter().filter(|c| shown(c)).take(3).map(|c| if *c == "amp" { "Damage".into() } else { self.cat_label(c) }).collect();
        // read as a list, only the first has a capital, other than AD and AP
        for kind in kinds.iter_mut().skip(1).filter(|k| k.chars().nth(1).is_some_and(char::is_lowercase)) {
            *kind = kind.chars().take(1).flat_map(char::to_lowercase).chain(kind.chars().skip(1)).collect();
        }
        kinds
    }
}

/// Augment descriptions use "[數值]" for scaling numbers; show something readable.
pub fn clean_desc(desc: &str) -> String {
    let mut out = String::with_capacity(desc.len());
    let mut in_tag = false;
    for ch in desc.replace("[數值]", "X").chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => {
                // line breaks go with the tags: "5 seconds.Next line"
                let mut back = out.chars().rev();
                if ch.is_uppercase() && back.next() == Some('.') && back.next().is_some_and(|c| c.is_lowercase() || c == ')') {
                    out.push(' ');
                }
                out.push(ch);
            }
            _ => {}
        }
    }
    out
}

// ------------------------------------------------------------------ ratings

#[derive(Clone, Copy, Debug)]
pub struct Rating {
    pub tier: Tier,
    /// Sample-adjusted win rate (the number the tier is based on).
    pub wr: f64,
    pub delta: f64,
    pub games: f64,
}

/// A champion with fewer games than this could be anything. The statistics leave them out of what moved, too.
const FEW: f64 = 500.;

/// How good a champion is, by `champion_rating`.
#[derive(Clone, Copy, Debug)]
pub struct ChampRating(pub Rating);
impl std::ops::Deref for ChampRating {
    type Target = Rating;
    fn deref(&self) -> &Rating {
        &self.0
    }
}
impl ChampRating {
    /// None while there are too few games to say, as in the first hours of a patch.
    pub fn tier(&self) -> Option<Tier> {
        (self.0.games >= FEW).then_some(self.0.tier)
    }
    /// What the creature makes of it, if anything.
    pub fn mood(&self) -> f64 {
        self.tier().map_or(f64::NAN, |_| self.0.mood())
    }
}

impl Rating {
    /// What the creature makes of it.
    pub fn mood(&self) -> f64 {
        crate::face::mood(self.tier, crate::face::good(self.delta))
    }
}

#[derive(Clone, Debug)]
pub struct AugRating {
    pub overall: Rating,
    pub rounds: Vec<Rating>,
    /// No data for this champion: rated from all-champion stats.
    pub global: bool,
    /// Rated with help from the other champions (see `prior`).
    pub informed: bool,
    /// Standard error overall, then of each round, where it's known (see `builds`).
    pub errors: Vec<f64>,
}

impl AugRating {
    /// Rating for a pick round (1-based), falling back to overall.
    pub fn at_round(&self, round: Option<u32>) -> (Rating, Option<u32>) {
        match round {
            Some(r) if r >= 1 && (r as usize) <= self.rounds.len() => (self.rounds[r as usize - 1], Some(r)),
            _ => (self.overall, None),
        }
    }

    /// Standard error of that rating; `smoothing` = games it was pulled toward the average with.
    pub fn error(&self, round: Option<u32>, smoothing: f64) -> f64 {
        let (r, at) = self.at_round(round);
        if let Some(e) = self.errors.get(at.unwrap_or(0) as usize) {
            return *e;
        }
        if !self.informed {
            return crate::draft::error(r.games, smoothing);
        }
        let overall = crate::draft::error(self.overall.games, OWN_GAMES);
        match at {
            Some(_) => crate::draft::error(r.games, ROUND_GAMES).hypot(overall * ROUND_GAMES / (r.games + ROUND_GAMES)),
            None => overall,
        }
    }
}

/// Rate one augment on a champion that wins `base` of its games. With a `prior` (what the augment
/// does elsewhere) small samples start from that, without one from the champion's average.
pub fn rate(a: &AugStat, base: f64, prior: Option<&(f64, [f64; 4])>, cfg: &Config) -> AugRating {
    let cut = &cfg.tier_cutoffs;
    let rating = |base: f64, delta: f64, games: f64| Rating { tier: Tier::from_delta(delta, cut), wr: base + delta, delta, games };
    let Some((expected, effect)) = prior else {
        let k = cfg.smoothing_games;
        let delta = (a.wr - base) * a.g / (a.g + k);
        let overall = rating(base, delta, a.g);
        // each round has ~1/4 of the games: pull it toward the overall result
        let round = |s: &Option<Slot>| match s {
            Some(s) => rating(s.wr - s.lift, (s.lift * s.g + delta * k) / (s.g + k), s.g),
            None => Rating { games: 0.0, ..overall },
        };
        return AugRating { overall, rounds: a.slots.iter().map(round).collect(), global: false, informed: false, errors: vec![] };
    };
    let own = Own::of(a);
    let delta = (own.lift * own.games + expected * OWN_GAMES) / (own.games + OWN_GAMES);
    let overall = rating(base, delta, own.games);
    let rounds = own.rounds.iter().zip(&a.slots).enumerate().map(|(i, (r, slot))| {
        let toward = delta + effect.get(i).copied().unwrap_or_default();
        match (r, slot) {
            (Some((g, lift)), Some(s)) => rating(s.wr - s.lift, (lift * g + toward * ROUND_GAMES) / (g + ROUND_GAMES), *g),
            _ => rating(base, toward, 0.),
        }
    });
    AugRating { overall, rounds: rounds.collect(), global: false, informed: true, errors: vec![] }
}

/// Rate every augment for a champion.
pub fn champ_ratings(meta: &Meta, detail: &ChampDetail, cid: u32, cfg: &Config) -> HashMap<u32, AugRating> {
    let base = meta.champs.get(&cid.to_string()).map(|c| c.wr).filter(|w| *w > 0.0).unwrap_or(0.5);
    let mut out = HashMap::new();
    let rate = |a: &AugStat| rate(a, base, detail.prior.get(&a.id), cfg);
    for a in detail.top.values().flatten().chain(detail.pool.iter()) {
        out.entry(a.id).or_insert_with(|| rate(a));
    }
    for (id, a) in &meta.augs {
        let Ok(id) = id.parse::<u32>() else { continue };
        if out.contains_key(&id) || a.g <= 0.0 {
            continue;
        }
        let r = global_aug_rating(a, cfg);
        out.insert(id, AugRating { overall: r, rounds: vec![], global: true, informed: false, errors: vec![] });
    }
    out
}

/// An augment across all champions, vs 50%.
pub fn global_aug_rating(a: &AugInfo, cfg: &Config) -> Rating {
    let k = cfg.smoothing_games;
    let delta = (a.wr - 0.5) * a.g / (a.g + k);
    Rating { tier: Tier::from_delta(delta, &cfg.tier_cutoffs), wr: 0.5 + delta, delta, games: a.g }
}

pub fn champion_rating(c: &ChampInfo, cfg: &Config) -> ChampRating {
    let k = cfg.champion_smoothing_games;
    let delta = (c.wr - 0.5) * c.g / (c.g + k);
    ChampRating(Rating { tier: Tier::from_delta(delta, &cfg.champion_tier_cutoffs), wr: 0.5 + delta, delta, games: c.g })
}

// ------------------------------------------------------------------ build detection

pub const BUILD_CATS: [&str; 5] = ["ad", "ap", "crit", "tank", "support"];
pub const CAT_ORDER: [&str; 11] =
    ["ap", "ad", "crit", "tank", "support", "cd", "amp", "gold", "mechanic", "other", "new"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BuildProfile {
    pub cats: HashSet<&'static str>,
}

impl BuildProfile {
    pub fn labels(&self, meta: &Meta) -> Vec<String> {
        CAT_ORDER.iter().filter(|c| self.cats.contains(*c)).map(|c| meta.cat_label(c)).collect()
    }
}

/// Score items by their stat amounts (not tags: Statikk Shiv is tagged SpellDamage).
pub fn build_profile(items: &HashMap<String, DdItem>, ids: &[u32]) -> BuildProfile {
    let mut score: HashMap<&'static str, f64> = BUILD_CATS.iter().map(|c| (*c, 0.0)).collect();
    for id in ids {
        let Some(it) = items.get(&id.to_string()) else { continue };
        let has = |t: &str| it.tags.iter().any(|x| x == t);
        if has("Boots") || has("Consumable") || has("Trinket") || it.gold.total < 700.0 {
            continue;
        }
        let st = |k: &str| it.stats.get(k).copied().unwrap_or(0.0);
        let w = if it.gold.total >= 1600.0 { 1.0 } else { 0.5 };
        let ap = st("FlatMagicDamageMod");
        *score.get_mut("ap").unwrap() += w * ap / 90.0;
        *score.get_mut("ad").unwrap() += w * (st("FlatPhysicalDamageMod") / 55.0 + st("PercentAttackSpeedMod") / 0.8);
        *score.get_mut("crit").unwrap() += w * st("FlatCritChanceMod") / 0.25;
        *score.get_mut("tank").unwrap() +=
            w * (st("FlatHPPoolMod") / 600.0 + st("FlatArmorMod") / 60.0 + st("FlatSpellBlockMod") / 60.0);
        if has("GoldPer") || has("Aura") || (has("ManaRegen") && ap <= 60.0) {
            *score.get_mut("support").unwrap() += w;
        }
    }
    let top = score.values().cloned().fold(0.0, f64::max);
    if top < 0.5 {
        return BuildProfile::default();
    }
    let mut cats: HashSet<&'static str> = score.iter().filter(|(_, v)| **v >= top * 0.5).map(|(c, _)| *c).collect();
    if score["crit"] >= 0.75 {
        cats.insert("crit");
        cats.insert("ad");
    }
    BuildProfile { cats }
}

/// Keep Flash (or whatever) on the key it's already on. None = already set.
pub fn pick_spell_slots(current: (u32, u32), want: &[u32]) -> Option<(u32, u32)> {
    let (a, b) = current;
    if want.len() != 2 {
        return None;
    }
    let set: HashSet<_> = want.iter().collect();
    if set.contains(&a) && set.contains(&b) && a != b {
        return None;
    }
    if want.contains(&b) {
        let other = if want[1] == b { want[0] } else { want[1] };
        return Some((other, b));
    }
    let first = if want.contains(&a) { a } else { want[0] };
    let second = if want[0] == first { want[1] } else { want[0] };
    Some((first, second))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spell_slots() {
        assert_eq!(pick_spell_slots((4, 32), &[4, 32]), None);
        assert_eq!(pick_spell_slots((32, 4), &[4, 32]), None);
        assert_eq!(pick_spell_slots((14, 4), &[4, 32]), Some((32, 4)));
        assert_eq!(pick_spell_slots((4, 14), &[4, 32]), Some((4, 32)));
        assert_eq!(pick_spell_slots((3, 14), &[4, 32]), Some((4, 32)));
    }

    #[test]
    fn a_champion_needs_some_games_for_a_letter() {
        let cfg = Config::default();
        let rated = |g: f64| champion_rating(&ChampInfo { wr: 0.7, g, ..Default::default() }, &cfg);
        assert_eq!(rated(12.).tier(), None);
        assert!(rated(12.).mood().is_nan());
        assert_eq!(rated(499.).tier(), None);
        assert_eq!(rated(50_000.).tier(), Some(Tier::SPlus));
        assert!(rated(50_000.).mood() > 0.9);
    }

    #[test]
    fn tiers() {
        let c = Config::default().tier_cutoffs;
        assert_eq!(Tier::from_delta(0.04, &c), Tier::SPlus);
        assert_eq!(Tier::from_delta(0.0, &c), Tier::B);
        assert_eq!(Tier::from_delta(-0.05, &c), Tier::F);
    }

    #[test]
    fn kinds_describe_an_augment() {
        let labels = serde_json::json!({ "labels": { "ap": { "en": "AP" }, "cd": { "en": "Cooldown" }, "mechanic": { "en": "Special mechanics" } } });
        let meta = Meta { aug_categories: serde_json::from_value(labels).unwrap(), ..Default::default() };
        let kinds = |cats: &[&str], tags: serde_json::Value| {
            let cats = cats.iter().map(|c| c.to_string()).collect();
            meta.kinds(&AugInfo { cats, display_tags: tags, ..Default::default() })
        };
        assert_eq!(kinds(&["new", "gold", "cd", "ap", "crit"], serde_json::json!([])).len(), 3);
        assert_eq!(kinds(&["amp"], serde_json::json!([1])), ["Damage"]);
        assert_eq!(kinds(&["cd", "mechanic"], serde_json::json!([])), ["Cooldown", "special mechanics"]);
        assert_eq!(kinds(&["cd", "ap"], serde_json::json!([])), ["AP", "cooldown"]);
        assert!(kinds(&["amp", "new"], serde_json::json!([4])).is_empty()); // Homeguard is speed
    }

    #[test]
    fn desc() {
        assert_eq!(clean_desc("Gain [數值] <b>bonus</b> damage"), "Gain X bonus damage");
        assert_eq!(clean_desc("Heal every 5 seconds.<br>Undaunted: 1.5 s, U.S."), "Heal every 5 seconds. Undaunted: 1.5 s, U.S.");
    }
}
