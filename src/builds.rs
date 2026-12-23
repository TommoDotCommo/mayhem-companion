//! What each augment does on each of a champion's builds, from ARAMKit's results: tens of millions
//! of matches a patch. Its files run to ten megabytes a champion, so only this summary is kept.
//!
//! The constants were tuned by predicting patch 16.24 from 16.23 on 30 champions. The best of three
//! cards was missed in 21% of offers without any of this, and in 12% with it before the first item.
//! Known items bring that to 10%; knowing the build for certain would only make it 9%.
use crate::config::{Config, Cutoffs};
use crate::model::{champ_ratings, AugRating, ChampDetail, DdItem, Meta, Rating, Tier};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

pub const SITE: &str = "https://data.aramkit.com";
/// Games it takes for a card's result here to count as much as what we expected of it.
const CARD_GAMES: f64 = 1000.;
/// The same for one round against all rounds, and for one build against all builds.
const ROUND_GAMES: f64 = 3000.;
const BUILD_GAMES: f64 = 1000.;
/// The same for two cards together against what each does alone. Pairs with fewer games than this
/// are on the site's list by luck: of 26 on 16.23, not one was still there on 16.24.
const PAIR_GAMES: f64 = 1000.;
/// Smaller differences between two cards aren't worth a word.
const PAIR_WORTH: f64 = 0.01;
/// A skill order has to be played this much before it's worth suggesting.
const ORDER_SHARE: f64 = 0.05;
/// How many of the six skill orders the site lists: the best ones, so the most played may not be there.
const ORDERS: usize = 5;
/// Matches long enough to show an order win this much more than all of them. It's 0.6 points for the
/// champions whose orders are all listed, give or take 0.4.
const ORDERED: (f64, f64) = (0.006, 0.004);
/// Goes up when `parse` keeps something new, so that saved files are fetched again.
pub const FORMAT: u32 = 1;
/// What stays uncertain however many games there are.
const DRIFT: f64 = 0.003;
/// Matches a new patch needs before it's worth more than the finished one before it.
const ENOUGH: f64 = 3e6;

/// One set of results on the site.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Source {
    pub path: String,
    pub patch: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Builds {
    /// `FORMAT` when it was saved.
    #[serde(default)]
    pub format: u32,
    /// `Source::path`: changes with every new set of results.
    pub source: String,
    pub patch: String,
    pub wr: f64,
    pub games: f64,
    /// Which ability most people max first, e.g. "EQW".
    pub skills: String,
    /// An order that wins more than that.
    #[serde(default)]
    better: Option<Order>,
    /// Most played first.
    pub list: Vec<Build>,
    cards: HashMap<u32, Card>,
    /// Average win rate of matches that got to each round.
    rounds: [f64; 4],
    /// Two cards that do more, or less, together than each of them does alone.
    #[serde(default)]
    pairs: Vec<Together>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Order {
    order: String,
    /// Of all matches.
    share: f64,
    gain: f64,
    /// Could come from the builds people play it with, a point of it or more.
    build: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Together {
    cards: (u32, u32),
    pub games: f64,
    /// Gain on top of both cards' own.
    pub extra: f64,
}

impl Together {
    fn other(&self, id: u32) -> Option<u32> {
        match self.cards {
            (a, b) if a == id => Some(b),
            (a, b) if b == id => Some(a),
            _ => None,
        }
    }

    pub fn points(&self) -> String {
        points_of(self.extra)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Build {
    /// ARAMKit's name for it, e.g. "on_hit".
    pub key: String,
    /// Share of this champion's matches.
    pub share: f64,
    pub wr: f64,
    pub games: f64,
    /// How many of its cores have each item.
    items: HashMap<u32, f64>,
}

/// Games, and the gain over the average of the same games.
type Seen = (f64, f64);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Card {
    all: Seen,
    rounds: [Seen; 4],
    /// In the order of `Builds::list`.
    builds: Vec<Seen>,
}

/// Why the ranks are for this build.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Why {
    #[default]
    Common,
    Usual,
    Preset,
    Imported,
    Items,
    Chosen,
}

impl Why {
    pub fn text(self) -> &'static str {
        match self {
            Why::Common => "the most common build",
            Why::Usual => "what you usually build",
            Why::Preset => "from your presets",
            Why::Imported => "the build you imported",
            Why::Items => "from your items",
            Why::Chosen => "your choice",
        }
    }
}

/// From here on a build is named as the one being played, not as one of two.
const LIKELY: f64 = 0.6;

/// The build being played, for the badges and the window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Playing {
    /// The likeliest one: its place in `Builds::list`, and its key there.
    pub at: usize,
    pub key: String,
    /// In a sentence: "on-hit", or "tank or bruiser" while it could be either.
    pub name: String,
    pub why: Why,
    /// How likely each build is. Cards are rated for the mix.
    pub odds: Vec<f64>,
    /// How many core items are bought.
    pub bought: usize,
    /// Key, name and share of every build to choose from.
    pub options: Vec<(String, String, f64)>,
}

impl Playing {
    pub fn clear(&self) -> bool {
        self.odds.get(self.at).is_some_and(|p| *p >= LIKELY)
    }

    /// The name, where it says something: not when everybody plays this build, or it isn't clear yet.
    pub fn tag(&self) -> &str {
        let real = self.options.iter().filter(|o| o.2 >= 0.05).count();
        if self.clear() && (self.at > 0 || real > 1) {
            &self.name
        } else {
            ""
        }
    }

    pub fn reason(&self) -> &'static str {
        if self.clear() {
            self.why.text()
        } else {
            "your items will tell"
        }
    }
}

/// A build's name in the middle of a sentence.
pub fn name(key: &str) -> String {
    match key {
        "ap" => "AP".into(),
        "ad" => "AD".into(),
        "utility" => "support".into(),
        "on_hit" => "on-hit".into(),
        _ => key.replace('_', " "),
    }
}

/// And on a button.
pub fn title(name: &str) -> String {
    let mut c = name.chars();
    c.next().map_or(String::new(), |first| first.to_uppercase().chain(c).collect())
}

fn made_of(dd: &HashMap<String, DdItem>, id: u32, part: u32, deep: u32) -> bool {
    let from = dd.get(&id.to_string()).into_iter().flat_map(|i| &i.from).filter_map(|f| f.parse::<u32>().ok());
    from.into_iter().any(|f| f == part || deep > 0 && made_of(dd, f, part, deep - 1))
}

/// Every card for a champion. `odds`: see `Builds::rate`. Without `kit`: from the smaller sample alone.
pub fn ratings(meta: &Meta, detail: &ChampDetail, cid: u32, kit: Option<&Builds>, odds: &[f64], cfg: &Config) -> HashMap<u32, AugRating> {
    let mut out = champ_ratings(meta, detail, cid, cfg);
    if let Some(kit) = kit {
        let base = meta.champs.get(&cid.to_string()).map(|c| c.wr).filter(|w| *w > 0.).unwrap_or(0.5);
        kit.rate(&mut out, meta, base, odds, cfg);
    }
    out
}

/// All the odds on one build.
pub fn one(build: usize, of: usize) -> Vec<f64> {
    (0..of).map(|i| if i == build { 1. } else { 0. }).collect()
}

/// The first of the highest.
fn likeliest(odds: &[f64]) -> Option<usize> {
    (0..odds.len()).max_by(|a, b| odds[*a].total_cmp(&odds[*b]).then(b.cmp(a)))
}

/// Short numbers: a smaller file, and the same after saving as before.
fn short(x: f64) -> f64 {
    (x * 1e5).round() / 1e5
}

/// Some modes sell the same item under a longer number.
fn plain(id: u32) -> u32 {
    if id >= 10_000 {
        id % 10_000
    } else {
        id
    }
}

// ------------------------------------------------------------------ the site's files

#[derive(Deserialize)]
struct RawVersions {
    versions: Vec<RawVersion>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawVersion {
    version: String,
    data_path: String,
    all_matches: f64,
}

/// The results to use: this patch's, or the newest finished ones while there are too few of them.
pub fn source(versions: &[u8], patch: &str) -> Result<Source, String> {
    let raw: RawVersions = serde_json::from_slice(versions).map_err(|e| format!("ARAMKit's list of patches: {e}"))?;
    let safe = |p: &str| p.starts_with("data/") && !p.contains("..") && p.chars().all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c));
    let all: Vec<_> = raw.versions.into_iter().filter(|v| safe(&v.data_path)).collect();
    let enough = |v: &&RawVersion| v.all_matches >= ENOUGH;
    let ours = || all.iter().filter(|v| v.version == patch);
    let best = ours().find(enough).or_else(|| all.iter().find(enough)).or_else(|| ours().next()).or(all.first());
    best.map(|v| Source { path: v.data_path.clone(), patch: v.version.clone() }).ok_or_else(|| "ARAMKit lists no patches".into())
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawChampion {
    champion: RawStats,
    skills: Vec<RawSkills>,
    augments: RawAugments,
    augment_combinations: Vec<RawPair>,
    builds: RawBuildLists,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawStats {
    stats: RawCard,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawSkills {
    order: String,
    sample_count: f64,
    pick_rate: f64,
    win_rate: f64,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawPair {
    augment_ids: Vec<u32>,
    sample_count: f64,
    win_rate: f64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawAugments {
    all: Vec<RawCard>,
    stages: HashMap<String, Vec<RawCard>>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawCard {
    id: u32,
    sample_count: f64,
    win_rate: f64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawBuildLists {
    unfiltered: RawBuilds,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawBuilds {
    augment_id: u32,
    archetypes: Vec<RawBuild>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawBuild {
    key: String,
    sample_count: f64,
    pick_rate: f64,
    win_rate: f64,
    profiles: Vec<RawCore>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawCore {
    sample_count: f64,
    item_set: Vec<RawItem>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawItem {
    id: u32,
}

#[derive(Deserialize)]
struct RawByCard {
    builds: Vec<RawBuilds>,
}

impl Builds {
    /// From the site's two files: the champion, and its builds with each augment.
    pub fn parse(source: &Source, champion: &[u8], by_card: &[u8]) -> Result<Builds, String> {
        let bad = |e: serde_json::Error| format!("ARAMKit's builds: {e}");
        let c: RawChampion = serde_json::from_slice(champion).map_err(bad)?;
        let by_card = serde_json::from_slice::<RawByCard>(by_card).map_err(bad)?.builds;
        let fair = |games: f64, wr: f64| games > 0. && games.is_finite() && (0.0..=1.0).contains(&wr);
        let stats = &c.champion.stats;
        if !fair(stats.sample_count, stats.win_rate) || c.augments.all.is_empty() {
            return Err("ARAMKit has no results for this champion".into());
        }
        let raw = &c.builds.unfiltered.archetypes;
        let mut list: Vec<Build> = raw
            .iter()
            .filter(|b| !b.key.is_empty() && b.sample_count >= 2000. && fair(b.sample_count, b.win_rate))
            .map(|b| Build { key: b.key.clone(), share: short(b.pick_rate.clamp(0., 1.)), wr: short(b.win_rate), games: b.sample_count, items: HashMap::new() })
            .collect();
        list.sort_by(|a, b| b.games.total_cmp(&a.games));

        // each card has its own five most played cores, so together they cover most of what people buy
        for b in &mut list {
            let same = |r: &&RawBuild| r.key == b.key;
            let mut cores = 0.;
            for core in raw.iter().chain(by_card.iter().flat_map(|c| &c.archetypes)).filter(same).flat_map(|r| &r.profiles) {
                cores += core.sample_count;
                for i in &core.item_set {
                    *b.items.entry(plain(i.id)).or_default() += core.sample_count;
                }
            }
            b.items.values_mut().for_each(|n| *n = short(*n / cores.max(1.)));
        }

        let mut cards: HashMap<u32, Card> = HashMap::new();
        for a in c.augments.all.iter().filter(|a| fair(a.sample_count, a.win_rate)) {
            cards.insert(a.id, Card { all: (a.sample_count, short(a.win_rate - stats.win_rate)), builds: vec![(0., 0.); list.len()], ..Default::default() });
        }
        let mut rounds = [short(stats.win_rate); 4];
        for (i, average) in rounds.iter_mut().enumerate() {
            let Some(stage) = c.augments.stages.get(&(i + 1).to_string()) else { continue };
            let known = || stage.iter().filter(|a| fair(a.sample_count, a.win_rate));
            let games: f64 = known().map(|a| a.sample_count).sum();
            if games > 0. {
                *average = short(known().map(|a| a.sample_count * a.win_rate).sum::<f64>() / games);
            }
            for a in known() {
                if let Some(card) = cards.get_mut(&a.id) {
                    card.rounds[i] = (a.sample_count, short(a.win_rate - *average));
                }
            }
        }
        for c in &by_card {
            let Some(card) = cards.get_mut(&c.augment_id) else { continue };
            for r in c.archetypes.iter().filter(|r| fair(r.sample_count, r.win_rate)) {
                if let Some(i) = list.iter().position(|b| b.key == r.key) {
                    card.builds[i] = (r.sample_count, short(r.win_rate - list[i].wr));
                }
            }
        }
        let (skills, better) = skill_orders(&c.skills, short(stats.win_rate), &list);
        let mut out = Builds {
            format: FORMAT,
            source: source.path.clone(),
            patch: source.patch.clone(),
            wr: short(stats.win_rate),
            games: stats.sample_count,
            skills,
            better,
            list,
            cards,
            rounds,
            pairs: vec![],
        };
        out.pairs = c.augment_combinations.iter().filter(|p| fair(p.sample_count, p.win_rate)).filter_map(|p| out.measure(p)).collect();
        out.pairs.sort_by(|a, b| b.extra.total_cmp(&a.extra));
        Ok(out)
    }

    // -------------------------------------------------------------- two cards together

    /// What a pair does beyond its two cards. Both can point to the same build, and that build may
    /// win more anyway, so they're compared on the builds people make with the two of them.
    fn measure(&self, p: &RawPair) -> Option<Together> {
        let [x, y] = p.augment_ids[..] else { return None };
        let (a, b) = (self.cards.get(&x)?, self.cards.get(&y)?);
        if x == y || p.sample_count < PAIR_GAMES {
            return None;
        }
        let share = |c: &Card, build: usize| {
            let all: f64 = c.builds.iter().map(|seen| seen.0).sum();
            if all > 0. { c.builds[build].0 / all } else { self.list[build].share }
        };
        let (mut sum, mut all) = (0., 0.);
        for i in 0..self.list.len() {
            let likely = share(a, i) * share(b, i) / self.list[i].share.max(1e-3);
            sum += likely * (self.gain(a, i) + self.gain(b, i) - self.edge(i));
            all += likely;
        }
        let apart = if all > 0. { sum / all } else { a.all.1 + b.all.1 };
        let extra = short((p.win_rate - self.wr - apart) * p.sample_count / (p.sample_count + PAIR_GAMES));
        (extra.abs() >= PAIR_WORTH).then_some(Together { cards: (x, y), games: p.sample_count, extra })
    }

    pub fn together(&self, a: u32, b: u32) -> Option<&Together> {
        self.pairs.iter().find(|p| p.other(a) == Some(b))
    }

    /// The card you have that changes this one the most. Only the one: two that do the same for it
    /// would count twice.
    pub fn partner(&self, id: u32, taken: &[u32]) -> Option<(u32, &Together)> {
        let known = self.pairs.iter().filter_map(|p| Some((p.other(id).filter(|o| taken.contains(o))?, p)));
        known.max_by(|a, b| a.1.extra.abs().total_cmp(&b.1.extra.abs()))
    }

    /// Good pairs with at least one of these cards, best first: one you have, the other, and how good.
    pub fn pairs_with(&self, taken: &[u32]) -> Vec<(u32, u32, &Together)> {
        let has = |id: u32| taken.contains(&id);
        let order = |p: &Together| if has(p.cards.0) { p.cards } else { (p.cards.1, p.cards.0) };
        self.pairs.iter().filter(|p| p.extra > 0. && (has(p.cards.0) || has(p.cards.1))).map(|p| (order(p).0, order(p).1, p)).collect()
    }

    /// The ratings once these cards are taken.
    pub fn with(&self, ratings: &Arc<HashMap<u32, AugRating>>, taken: &[u32], cutoffs: &Cutoffs) -> Arc<HashMap<u32, AugRating>> {
        let mut ids: Vec<u32> = self.pairs.iter().flat_map(|p| [p.cards.0, p.cards.1]).filter(|id| !taken.contains(id)).collect();
        ids.sort_unstable();
        ids.dedup();
        let known: Vec<_> = ids.into_iter().filter_map(|id| Some((id, self.partner(id, taken)?.1))).collect();
        if known.is_empty() {
            return ratings.clone();
        }
        let mut out = HashMap::clone(ratings);
        for (id, pair) in known {
            let Some(r) = out.get_mut(&id).filter(|r| !r.global) else { continue };
            for r in std::iter::once(&mut r.overall).chain(&mut r.rounds) {
                let delta = r.delta + pair.extra;
                *r = Rating { tier: Tier::from_delta(delta, cutoffs), wr: r.wr + pair.extra, delta, games: r.games };
            }
            r.errors.iter_mut().for_each(|e| *e = e.hypot(crate::draft::error(pair.games, PAIR_GAMES)));
        }
        Arc::new(out)
    }

    // -------------------------------------------------------------- which build

    pub fn find(&self, key: &str) -> Option<usize> {
        self.list.iter().position(|b| b.key == key)
    }

    /// How likely each build is with these items, and how many of them are core items. `lean` is the
    /// build to expect before the first one, and how sure that is; without it, what people play.
    /// With `recipes`, parts of core items count too, for less.
    pub fn odds(&self, lean: Option<(usize, f64)>, items: &[u32], recipes: Option<&HashMap<String, DdItem>>) -> (Vec<f64>, usize) {
        let known = |id: &u32| self.list.iter().any(|b| b.items.contains_key(id));
        let mut own: Vec<u32> = items.iter().map(|i| plain(*i)).collect();
        own.sort_unstable();
        own.dedup();
        let (core, parts): (Vec<u32>, Vec<u32>) = own.into_iter().partition(known);
        let within = |part: &u32| -> Vec<u32> {
            let Some(dd) = recipes else { return vec![] };
            let mut all: Vec<u32> = self.list.iter().flat_map(|b| b.items.keys().copied()).collect();
            all.sort_unstable();
            all.dedup();
            all.retain(|id| made_of(dd, *id, *part, 3));
            all
        };
        let parts: Vec<Vec<u32>> = parts.iter().map(within).filter(|v| !v.is_empty()).collect();
        let shares: f64 = self.list.iter().map(|b| b.share).sum::<f64>().max(1e-9);
        let score = |(i, b): (usize, &Build)| {
            let common = b.share / shares;
            let expected = lean.map_or(common, |(at, sure)| (1. - sure) * common + if at == i { sure } else { 0. });
            let has = |id: &u32| b.items.get(id).copied().unwrap_or(0.);
            let parts = parts.iter().map(|of| (of.iter().map(has).sum::<f64>().min(1.) + 0.1).ln());
            (expected + 1e-4).ln() + core.iter().map(|id| (has(id) + 0.01).ln()).chain(parts).sum::<f64>()
        };
        let scores: Vec<f64> = self.list.iter().enumerate().map(score).collect();
        let top = scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let all: f64 = scores.iter().map(|s| (s - top).exp()).sum();
        // in whole percents: cards are only rated again when it matters
        (scores.iter().map(|s| ((s - top).exp() / all * 100.).round() / 100.).collect(), core.len())
    }

    /// The likeliest build for a set of items, and how many of them are core items.
    pub fn guess(&self, items: &[u32]) -> Option<(usize, usize)> {
        let (odds, core) = self.odds(None, items, None);
        Some((likeliest(&odds)?, core))
    }

    /// The build most of these sets of items belong to, if at least `n` of them agree.
    pub fn usual<'a>(&self, sets: impl Iterator<Item = &'a [u32]>, n: usize) -> Option<usize> {
        let mut count = vec![0; self.list.len()];
        for (i, core) in sets.filter_map(|s| self.guess(s)) {
            count[i] += usize::from(core >= 2);
        }
        let all: usize = count.iter().sum();
        (0..count.len()).find(|i| count[*i] >= n.max(1) && count[*i] * 5 >= all * 3)
    }

    /// `why` is what `lean` came from.
    pub fn playing(&self, lean: Option<(usize, f64)>, why: Why, items: &[u32], recipes: Option<&HashMap<String, DdItem>>) -> Playing {
        let (mut odds, bought) = self.odds(lean, items, recipes);
        let mut at = likeliest(&odds).unwrap_or(0);
        let mut why = if bought > 0 || lean.map_or(0, |l| l.0) != at { Why::Items } else { why };
        if let Some((chosen, _)) = lean.filter(|l| l.1 >= 1.) {
            (at, why) = (chosen, Why::Chosen);
            odds = one(at, self.list.len());
        }
        let title = |i: usize| name(&self.list[i].key);
        let label = match (0..odds.len()).filter(|i| *i != at).max_by(|a, b| odds[*a].total_cmp(&odds[*b])) {
            Some(second) if odds[at] < LIKELY => format!("{} or {}", title(at), title(second)),
            _ => title(at),
        };
        let options = self.list.iter().enumerate().filter(|(i, b)| b.share >= 0.01 || *i == at).map(|(_, b)| (b.key.clone(), name(&b.key), b.share)).collect();
        Playing { at, key: self.list[at].key.clone(), name: label, why, odds, bought, options }
    }

    /// Average win rate of matches where the build is known. They run longer, so it's a little
    /// under the champion's.
    fn built(&self) -> f64 {
        let shares: f64 = self.list.iter().map(|b| b.share).sum();
        if shares > 0. { self.list.iter().map(|b| b.share * b.wr).sum::<f64>() / shares } else { self.wr }
    }

    /// How much more a build wins than the others.
    pub fn edge(&self, build: usize) -> f64 {
        self.list[build].wr - self.built()
    }

    // -------------------------------------------------------------- how good a card is

    /// What a build changes about a card, and how uncertain that is.
    fn effect(&self, card: &Card, build: usize) -> (f64, f64) {
        let (games, lift) = card.builds[build];
        ((lift - card.all.1) * games / (games + BUILD_GAMES), crate::draft::error(games, BUILD_GAMES))
    }

    /// Gain over the champion's average with this card on this build.
    fn gain(&self, card: &Card, build: usize) -> f64 {
        self.edge(build) + card.all.1 * card.all.0 / (card.all.0 + CARD_GAMES) + self.effect(card, build).0
    }

    /// Which of these cards would do clearly better on another build that people really play than
    /// the best of them does here, with the cards you have: its place, the build and the gain there.
    pub fn better_elsewhere(&self, ids: &[u32], taken: &[u32], playing: &Playing) -> Vec<(usize, usize, f64)> {
        let extra = |id: &u32| self.partner(*id, taken).map_or(0., |p| p.1.extra);
        let cards: Vec<_> = ids.iter().map(|id| Some((self.cards.get(id)?, extra(id)))).collect();
        let mix = |c: &Card| playing.odds.iter().enumerate().map(|(b, p)| p * self.gain(c, b)).sum::<f64>();
        let here = cards.iter().flatten().map(|(c, extra)| mix(c) + extra).fold(f64::NEG_INFINITY, f64::max);
        let other = |(c, extra): (&Card, f64)| {
            let real = |b: &usize| *b != playing.at && self.list[*b].share >= 0.05 && c.builds[*b].0 >= 3000.;
            let best = (0..self.list.len()).filter(real).map(|b| (b, self.gain(c, b) + extra)).max_by(|a, b| a.1.total_cmp(&b.1));
            best.filter(|b| here.is_finite() && b.1 >= here + 0.01)
        };
        cards.iter().enumerate().filter_map(|(i, c)| c.and_then(other).map(|(b, gain)| (i, b, gain))).collect()
    }

    /// One card on every build people play: name, gain over the champion's average, gain over the
    /// build's own, games.
    pub fn by_build(&self, id: u32) -> Vec<(String, f64, f64, f64)> {
        let Some(c) = self.cards.get(&id) else { return vec![] };
        let real = (0..self.list.len()).filter(|b| self.list[*b].share >= 0.03 && c.builds[*b].0 >= 500.);
        real.map(|b| (name(&self.list[b].key), self.gain(c, b), self.gain(c, b) - self.edge(b), c.builds[b].0)).collect()
    }

    /// Put these results over ratings from the smaller sample, which fill in where games are few.
    /// `odds`: how likely each build is, or nothing for all matches together. `base` is the
    /// champion's win rate as shown elsewhere.
    pub fn rate(&self, ratings: &mut HashMap<u32, AugRating>, meta: &Meta, base: f64, odds: &[f64], cfg: &Config) {
        // the two sites count different players: line up their averages first
        let (mut sum, mut all) = (0., 0.);
        for (id, c) in &self.cards {
            if let Some(r) = ratings.get(id).filter(|r| !r.global) {
                let w = c.all.0.min(r.overall.games);
                sum += w * (r.overall.delta - c.all.1);
                all += w;
            }
        }
        let shift = if all > 0. { sum / all } else { 0. };
        let make = |delta: f64, base: f64, games: f64| Rating { tier: Tier::from_delta(delta, &cfg.tier_cutoffs), wr: base + delta, delta, games };
        for (_, r) in ratings.iter_mut().filter(|(id, r)| !r.global && !self.cards.contains_key(id)) {
            for r in std::iter::once(&mut r.overall).chain(&mut r.rounds) {
                *r = make(r.delta - shift, r.wr - r.delta, r.games);
            }
        }
        let error = |games: f64, lean: f64| crate::draft::error(games, lean);
        for (id, c) in self.cards.iter().filter(|(id, _)| meta.augs.contains_key(&id.to_string())) {
            let old = ratings.get(id);
            let expected = old.map_or(0., |r| r.overall.delta - if r.global { 0. } else { shift });
            let whole = (c.all.1 * c.all.0 + expected * CARD_GAMES) / (c.all.0 + CARD_GAMES);
            let doubt = error(c.all.0, CARD_GAMES);
            let (mut extra, mut extra_doubt, mut base, mut games) = (0., DRIFT, base, None);
            if !odds.is_empty() {
                let effects: Vec<_> = (0..odds.len()).map(|b| (odds[b], self.effect(c, b))).collect();
                extra = effects.iter().map(|(p, e)| p * e.0).sum();
                // not knowing which build it is counts too
                let spread = effects.iter().map(|(p, e)| p * (e.0 - extra).powi(2) + (p * e.1).powi(2)).sum::<f64>();
                extra_doubt = spread.sqrt().hypot(DRIFT);
                base += odds.iter().enumerate().map(|(b, p)| p * self.edge(b)).sum::<f64>();
                games = Some(odds.iter().zip(&c.builds).map(|(p, seen)| p * seen.0).sum::<f64>().round());
            }
            let mut errors = vec![doubt.hypot(extra_doubt)];
            let mut rounds = vec![];
            for (i, (n, lift)) in c.rounds.iter().enumerate() {
                let effect = old.filter(|r| !r.global).and_then(|r| Some(r.rounds.get(i)?.delta - r.overall.delta)).unwrap_or(0.);
                let delta = (lift * n + (whole + effect) * ROUND_GAMES) / (n + ROUND_GAMES);
                rounds.push(make(delta + extra, base + self.rounds[i] - self.wr, games.unwrap_or(*n)));
                errors.push(error(*n, ROUND_GAMES).hypot(doubt * ROUND_GAMES / (n + ROUND_GAMES)).hypot(extra_doubt));
            }
            let overall = make(whole + extra, base, games.unwrap_or(c.all.0));
            ratings.insert(*id, AugRating { overall, rounds, global: false, informed: true, errors });
        }
    }

    /// The order most people max abilities in, and one that wins more: its order, share of matches,
    /// gain, and whether the builds it's played with could be why.
    pub fn orders(&self) -> Option<(&str, Option<(&str, f64, String, bool)>)> {
        let better = self.better.as_ref().map(|b| (b.order.as_str(), b.share, points_of(b.gain), b.build));
        Some((self.skills.as_str(), better)).filter(|o| !o.0.is_empty())
    }

    /// Which ability to max, with the one to take now if the game says how far each is, and the
    /// order that wins more as long as there's time for it.
    pub fn skill_lines(&self, level: u32, abilities: &serde_json::Value) -> Vec<(&'static str, String)> {
        if self.skills.is_empty() {
            return vec![];
        }
        let points = |order: &str| order.chars().map(|k| abilities[k.to_string()]["abilityLevel"].as_u64().unwrap_or(0)).collect::<Vec<_>>();
        let Some(better) = &self.better else { return vec![("Skills", skill_line(&self.skills, level, abilities))] };
        let usual = points(&self.skills);
        if points(&better.order) > usual {
            return vec![("Skills", skill_line(&better.order, level, abilities))]; // already at it
        }
        let mut out = vec![("Skills", skill_line(&self.skills, level, abilities))];
        let apart = self.skills.chars().zip(better.order.chars()).position(|(a, b)| a != b).unwrap_or(0);
        if usual[apart] < 5 {
            let why = if better.build { ", maybe due to the build" } else { "" };
            out.push(("Skills that win more", format!("{}, {}, played by {:.0}%{why}", arrows(&better.order), points_of(better.gain), better.share * 100.)));
        }
        out
    }
}

/// The order most people play, and the one that wins the most if that's another one.
fn skill_orders(listed: &[RawSkills], wr: f64, list: &[Build]) -> (String, Option<Order>) {
    let plain = |s: &RawSkills| s.order.replace('>', "");
    let normal = |o: &str| o.len() == 3 && ['Q', 'W', 'E'].iter().all(|k| o.contains(*k));
    let Some(top) = listed.iter().max_by(|a, b| a.sample_count.total_cmp(&b.sample_count)) else { return Default::default() };
    if !listed.iter().all(|s| normal(&plain(s))) {
        return (Some(plain(top)).filter(|o| normal(o)).unwrap_or_default(), None);
    }
    // order, share, win rate and how far off that may be
    let mut usual = (plain(top), top.pick_rate, top.win_rate, crate::draft::error(top.sample_count, 1.));
    let left = 1. - listed.iter().map(|s| s.pick_rate).sum::<f64>();
    if listed.len() == ORDERS && top.pick_rate > 0. && left > top.pick_rate {
        let all = ["QWE", "QEW", "WQE", "WEQ", "EQW", "EWQ"];
        if let Some(missing) = all.iter().find(|o| listed.iter().all(|s| plain(s) != **o)) {
            let won = wr + ORDERED.0 - listed.iter().map(|s| s.pick_rate * s.win_rate).sum::<f64>();
            usual = (missing.to_string(), left, won / left, ORDERED.1 / left);
        }
    }
    let common = listed.iter().filter(|s| s.pick_rate >= ORDER_SHARE && plain(s) != usual.0);
    let better = common.max_by(|a, b| a.win_rate.total_cmp(&b.win_rate)).and_then(|s| {
        let gain = s.win_rate - usual.2;
        let doubt = 2. * crate::draft::error(s.sample_count, 1.).hypot(usual.3);
        let build = builds_explain(list, usual.1, s.pick_rate) >= 0.01;
        (gain >= 0.01 && gain > doubt).then(|| Order { order: plain(s), share: short(s.pick_rate), gain: short(gain), build })
    });
    (usual.0, better)
}

/// The most that builds alone could make one group win over another, given how much of all matches
/// each of them is: if the first only played the worst builds, and the second only the best.
fn builds_explain(list: &[Build], worst: f64, best: f64) -> f64 {
    let all: f64 = list.iter().map(|b| b.share).sum();
    let mut order: Vec<_> = list.iter().map(|b| (b.wr, b.share / all)).collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let average = |builds: &mut dyn Iterator<Item = &(f64, f64)>, size: f64| {
        let (mut sum, mut got) = (0., 0.);
        for (wr, share) in builds {
            let part = share.min(size - got);
            sum += wr * part;
            got += part;
        }
        sum / got
    };
    if all <= 0. || worst <= 0. || best <= 0. {
        return 0.;
    }
    average(&mut order.iter().rev(), best) - average(&mut order.iter(), worst)
}

fn arrows(order: &str) -> String {
    order.chars().map(|c| c.to_string()).collect::<Vec<_>>().join(" → ")
}

/// "+4.2 pts"
fn points_of(gain: f64) -> String {
    format!("{:+.1} pts", gain * 100.).replace('-', "\u{2212}")
}

fn skill_line(skills: &str, level: u32, abilities: &serde_json::Value) -> String {
    let order = skills.chars().map(|c| c.to_string()).collect::<Vec<_>>();
    let mut line = arrows(skills);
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
                line += &format!(" · Lv {next} option {k}")
            }
        }
    }
    line
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use serde_json::{json, Value};

    /// Two builds: AP on 70% of matches with items 1 and 2, crit on 20% with 3 and 4. Card 7 is good
    /// with crit and bad with AP, card 8 the other way round, card 9 the same on both.
    fn sample() -> Builds {
        let core = |ids: &[u32], n: f64| json!({"sampleCount": n, "itemSet": ids.iter().map(|id| json!({"id": id})).collect::<Vec<_>>()});
        let build = |key: &str, n: f64, wr: f64, cores: Vec<Value>| json!({"key": key, "sampleCount": n, "pickRate": n / 1e6, "winRate": wr, "profiles": cores});
        let card = |id: u32, wr: f64| json!({"id": id, "sampleCount": 100_000, "winRate": wr});
        let cards = || vec![card(7, 0.50), card(8, 0.51), card(9, 0.505)];
        let champion = json!({
            "champion": {"id": 1, "stats": {"sampleCount": 1_000_000, "winRate": 0.5}},
            "skills": [{"order": "Q>W>E", "sampleCount": 10}, {"order": "E>Q>W", "sampleCount": 900}],
            "augments": {"all": cards(), "stages": {"1": cards(), "2": [], "3": cards(), "4": [card(7, 0.52), card(8, 0.52)]}},
            "builds": {"unfiltered": {"archetypes": [
                build("crit", 2e5, 0.48, vec![core(&[3, 220_004], 900.), core(&[3, 1], 100.)]),
                build("ap", 7e5, 0.51, vec![core(&[1, 2], 1000.)]),
                build("tank", 40., 0.9, vec![core(&[5], 40.)]),
            ]}},
        });
        let with = |id: u32, ap: f64, crit: f64| json!({"augmentId": id, "archetypes": [build("ap", 7e4, ap, vec![core(&[1, 2], 500.)]), build("crit", 2e4, crit, vec![core(&[3, 4], 500.)])]});
        let by_card = json!({"items": [], "builds": [with(7, 0.49, 0.54), with(8, 0.52, 0.45), with(9, 0.515, 0.485)]});
        let source = Source { path: "data/x".into(), patch: "1.1".into() };
        Builds::parse(&source, champion.to_string().as_bytes(), by_card.to_string().as_bytes()).unwrap()
    }

    #[test]
    fn picks_the_patch_with_enough_matches() {
        let list = |new: u32| {
            json!({"latest": "1.3", "versions": [
                {"version": "1.3", "dataPath": "data/1.3-a", "allMatches": new},
                {"version": "1.2", "dataPath": "data/1.2-a", "allMatches": 50_000_000},
                {"version": "1.1", "dataPath": "data/1.1-a", "allMatches": 40_000_000},
            ]})
            .to_string()
        };
        let pick = |new: u32, patch: &str| source(list(new).as_bytes(), patch).unwrap().patch;
        assert_eq!(pick(9_000_000, "1.3"), "1.3");
        assert_eq!(pick(90_000, "1.3"), "1.2"); // the first day of a patch
        assert_eq!(pick(9_000_000, "1.2"), "1.2");
        assert_eq!(pick(9_000_000, "1.4"), "1.3");
        let odd = br#"{"versions": [{"version": "1.3", "dataPath": "https://elsewhere/x", "allMatches": 9e9}, {"version": "1.2", "dataPath": "data/../../x", "allMatches": 9e9}]}"#;
        assert!(source(odd, "1.3").is_err() && source(b"<html>", "1.3").is_err());
    }

    #[test]
    fn items_tell_which_build_it_is() {
        let b = sample();
        assert_eq!(b.list.iter().map(|b| b.key.as_str()).collect::<Vec<_>>(), ["ap", "crit"]); // forty games are no build
        assert_eq!((b.guess(&[]), b.guess(&[1001, 9999])), (Some((0, 0)), Some((0, 0)))); // boots and such say nothing
        assert_eq!((b.guess(&[3]), b.guess(&[3, 3, 4]), b.guess(&[1, 2])), (Some((1, 1)), Some((1, 2)), Some((0, 2))));
        // a part of item 4 alone hints at crit, and bends to a build that was planned
        let part = |from: &str| DdItem { from: vec![from.into()], ..Default::default() };
        let dd = HashMap::from([("4".to_string(), part("50")), ("50".into(), part("51"))]);
        let play = |lean, items: &[u32]| b.playing(lean, Why::Imported, items, Some(&dd));
        assert_eq!((play(None, &[51]).key.as_str(), play(None, &[52]).key.as_str(), play(None, &[51, 1]).key.as_str()), ("crit", "ap", "ap"));
        let planned = play(Some((1, 0.9)), &[]);
        assert_eq!((planned.key.as_str(), planned.why, planned.tag()), ("crit", Why::Imported, "crit"));
        let changed = play(Some((1, 0.9)), &[1, 2]);
        assert_eq!((changed.key.as_str(), changed.why, changed.bought), ("ap", Why::Items, 2));
        let chosen = play(Some((1, 1.)), &[1, 2]);
        assert_eq!((chosen.key.as_str(), chosen.why, chosen.odds), ("crit", Why::Chosen, vec![0., 1.]));
        let open = play(Some((1, 0.4)), &[]); // about as likely as the other
        assert_eq!((open.name.as_str(), open.tag(), open.clear()), ("crit or AP", "", false));
        let games: [&[u32]; 4] = [&[3, 4], &[3, 4], &[1, 2], &[]];
        assert_eq!(b.usual(games.into_iter(), 2), Some(1));
        assert_eq!(b.usual(games.into_iter().take(1), 2), None);
        assert_eq!(b.usual([&[3u32, 4][..], &[1, 2]].into_iter(), 1), None); // one of each
        assert_eq!((title(&name("on_hit")).as_str(), title(&name("ap")).as_str(), name("something_new").as_str()), ("On-hit", "AP", "something new"));
    }

    #[test]
    fn cards_are_rated_for_the_build() {
        let b = sample();
        let mut meta = Meta::default();
        for id in [7, 8, 9, 10] {
            meta.augs.entry(id.to_string()).or_default().rarity = "kGold".into();
        }
        let cfg = Config::default();
        let old = |delta: f64| {
            let r = Rating { tier: Tier::B, wr: 0.53 + delta, delta, games: 500. };
            AugRating { overall: r, rounds: vec![r; 4], global: false, informed: true, errors: vec![] }
        };
        let rate = |odds: &[f64]| {
            // the smaller sample has everything two points higher, and one card more
            let mut r = HashMap::from([(7, old(0.02)), (8, old(0.03)), (9, old(0.025)), (10, old(0.02))]);
            b.rate(&mut r, &meta, 0.53, odds, &cfg);
            r
        };
        let order = |r: &HashMap<u32, AugRating>| {
            let mut ids = vec![7, 8, 9];
            ids.sort_by(|a, b| r[b].at_round(Some(1)).0.delta.total_cmp(&r[a].at_round(Some(1)).0.delta));
            ids
        };
        let (any, ap, crit) = (rate(&[]), rate(&[1., 0.]), rate(&[0., 1.]));
        assert_eq!((order(&any), order(&ap), order(&crit)), (vec![8, 9, 7], vec![8, 9, 7], vec![7, 9, 8]));
        assert!((crit[&7].overall.delta - 0.057).abs() < 0.002, "{:?}", crit[&7].overall);
        // shown with the build's own average: crit wins less than the other
        assert!((crit[&7].overall.wr - (0.53 + b.edge(1) + crit[&7].overall.delta)).abs() < 1e-9 && b.edge(1) < -0.02);
        // between the two while it isn't known which one it is, and less certain than either
        let open = rate(&[0.5, 0.5]);
        assert!((open[&7].overall.delta - (ap[&7].overall.delta + crit[&7].overall.delta) / 2.).abs() < 1e-9);
        assert!(open[&7].error(None, 300.) > 2. * crit[&7].error(None, 300.));
        assert_eq!(crit[&7].overall.games, 2e4);
        // the card only the smaller sample knows is moved along with the rest
        assert!(any[&10].overall.delta.abs() < 1e-3 && any[&10].overall.wr < 0.532);
        assert!(any[&7].error(None, 300.) < crit[&7].error(None, 300.) && crit[&7].error(Some(4), 300.) < 0.01);
        let playing = b.playing(None, Why::Common, &[1, 2], None);
        // a card that would be worth changing the build for
        let better = b.better_elsewhere(&[7, 9], &[], &playing);
        assert_eq!(better.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), [(0, 1)]);
        assert!(b.better_elsewhere(&[8, 9], &[], &playing).is_empty() && b.better_elsewhere(&[1, 2], &[], &playing).is_empty());
        assert_eq!(b.by_build(7).len(), 2);
    }

    /// Cards 1 and 2 mostly go with crit, which wins ten points more than AP; 3 and 4 go with
    /// either. `pairs`: two cards, games and win rate.
    pub fn with_pairs(pairs: &[(u32, u32, f64, f64)]) -> Builds {
        let build = |key: &str, share: f64, wr: f64, games: f64| json!({"key": key, "sampleCount": games * share, "pickRate": share, "winRate": wr});
        let card = |id: u32, crit: f64| (json!({"id": id, "sampleCount": 1e6, "winRate": 0.45 + 0.1 * crit}),
            json!({"augmentId": id, "archetypes": [build("ap", 1. - crit, 0.45, 1e6), build("crit", crit, 0.55, 1e6)]}));
        let (all, by): (Vec<_>, Vec<_>) = [card(1, 0.9), card(2, 0.9), card(3, 0.5), card(4, 0.5)].into_iter().unzip();
        let pairs: Vec<_> = pairs.iter().map(|p| json!({"augmentIds": [p.0, p.1], "sampleCount": p.2, "winRate": p.3})).collect();
        let champion = json!({"champion": {"stats": {"sampleCount": 1e7, "winRate": 0.5}}, "augments": {"all": all}, "augmentCombinations": pairs,
            "builds": {"unfiltered": {"archetypes": [build("ap", 0.5, 0.45, 1e7), build("crit", 0.5, 0.55, 1e7)]}}});
        let source = Source { path: "data/x".into(), patch: "1.1".into() };
        Builds::parse(&source, champion.to_string().as_bytes(), json!({"builds": by}).to_string().as_bytes()).unwrap()
    }

    #[test]
    fn a_pair_is_what_two_cards_do_beyond_their_build() {
        let extra = |games: f64, wr: f64| with_pairs(&[(1, 2, games, wr)]).together(2, 1).map(|p| p.extra);
        // both are four points up because of crit, so together they still win what crit wins
        assert_eq!((extra(1e6, 0.549), extra(1e6, 0.555)), (None, None));
        let good = extra(9000., 0.60).unwrap();
        assert!((good - 0.9 * (0.60 - 0.549)).abs() < 0.002, "{good}"); // a tenth off for so few games
        assert!(extra(9000., 0.50).unwrap() < -0.04);
        assert_eq!(extra(900., 0.9), None); // luck
        let odd = with_pairs(&[(1, 1, 9e4, 0.9), (1, 99, 9e4, 0.9), (1, 3, 9e4, 1.7), (1, 4, 9e4, 0.6)]);
        assert_eq!(odd.pairs.len(), 1);
        assert_eq!((odd.pairs[0].points().as_str(), Together { extra: -0.0312, ..odd.pairs[0] }.points().as_str()), ("+5.9 pts", "\u{2212}3.1 pts"));
        assert_eq!(odd.pairs_with(&[4]).iter().map(|p| (p.0, p.1)).collect::<Vec<_>>(), [(4, 1)]);
        assert!(odd.pairs_with(&[2]).is_empty());
    }

    #[test]
    fn a_card_is_rated_with_the_ones_you_have() {
        let b = with_pairs(&[(1, 3, 1e6, 0.60), (2, 3, 1e6, 0.58), (3, 4, 1e6, 0.45)]);
        let r = Rating { tier: Tier::B, wr: 0.5, delta: 0., games: 1e6 };
        let card = |global| AugRating { overall: r, rounds: vec![r; 4], global, informed: true, errors: vec![0.003; 5] };
        let ratings = Arc::new(HashMap::from([(1, card(false)), (2, card(false)), (3, card(false)), (4, card(true))]));
        let cutoffs = Config::default().tier_cutoffs;
        let with = |taken: &[u32]| b.with(&ratings, taken, &cutoffs);
        assert!(Arc::ptr_eq(&with(&[]), &ratings) && Arc::ptr_eq(&with(&[99]), &ratings));
        // two good partners: the better one counts, not the sum
        let both = with(&[1, 2]);
        let extra = b.together(1, 3).unwrap().extra;
        assert!(extra > b.together(2, 3).unwrap().extra && extra > 0.05);
        for round in [None, Some(1), Some(4)] {
            let r = both[&3].at_round(round).0;
            assert_eq!((r.tier, r.delta, r.wr, r.games), (Tier::SPlus, extra, 0.5 + extra, 1e6));
            assert!(both[&3].error(round, 300.) > 0.003 && both[&3].error(round, 300.) < 0.004);
        }
        assert_eq!((both[&1].overall.delta, both[&2].overall.delta), (0., 0.)); // already yours
        // worse with one you have, unless it was only rated from other champions
        assert_eq!((with(&[3])[&1].overall.tier, with(&[3])[&4].overall.delta), (Tier::SPlus, 0.));
        assert_eq!(with(&[4])[&3].overall.tier, Tier::F);
        assert_eq!(b.partner(3, &[1, 4]).unwrap().0, 1);
    }

    #[test]
    fn a_summary_reads_back_and_bad_files_are_refused() {
        let b = sample();
        assert_eq!(serde_json::from_slice::<Builds>(&serde_json::to_vec(&b).unwrap()).unwrap(), b);
        let s = Source::default();
        for bad in ["<html>", "{}", r#"{"champion": {"stats": {"sampleCount": 10, "winRate": 7}}}"#] {
            assert!(Builds::parse(&s, bad.as_bytes(), br#"{"builds": []}"#).is_err());
        }
    }

    #[test]
    fn next_ability() {
        let b = sample();
        let at = |q: u32, w: u32, e: u32, r: u32| json!({"Q": {"abilityLevel": q}, "W": {"abilityLevel": w}, "E": {"abilityLevel": e}, "R": {"abilityLevel": r}});
        let line = |level: u32, now: &Value| vec![("Skills", b.skill_lines(level, now).remove(0).1)];
        assert_eq!(line(3, &Value::Null)[0].1, "E → Q → W");
        assert_eq!(line(4, &at(1, 1, 1, 0))[0].1, "E → Q → W · Lv 4 option E");
        assert_eq!(line(6, &at(1, 1, 3, 0))[0].1, "E → Q → W · Lv 6 option R");
        assert!(Builds::default().skill_lines(3, &Value::Null).is_empty());
        // the better one is worth a word until it's too late for it, and followed once you're at it
        let mut b = b.clone();
        b.better = Some(Order { order: "EWQ".into(), share: 0.081, gain: 0.0263, build: false });
        let all = |b: &Builds, level: u32, now: &Value| b.skill_lines(level, now).into_iter().map(|(t, l)| format!("{t}: {l}")).collect::<Vec<_>>();
        let more = "Skills that win more: E → W → Q, +2.6 pts, played by 8%";
        assert_eq!(all(&b, 3, &Value::Null), ["Skills: E → Q → W", more]);
        assert_eq!(all(&b, 9, &at(1, 1, 5, 1)), ["Skills: E → Q → W · Lv 9 option Q", more]);
        assert_eq!(all(&b, 10, &at(1, 2, 5, 1)), ["Skills: E → W → Q · Lv 10 option W"]);
        assert_eq!(all(&b, 14, &at(5, 1, 5, 2)), ["Skills: E → Q → W · Lv 14 option W"]);
        b.better.as_mut().unwrap().build = true;
        assert_eq!(all(&b, 1, &Value::Null)[1], format!("{more}, maybe due to the build"));
    }

    #[test]
    fn the_most_played_skill_order_may_be_the_one_left_out() {
        let order = |order: &str, share: f64, wr: f64| RawSkills { order: order.into(), sample_count: 1e6 * share, pick_rate: share, win_rate: wr };
        let build = |share: f64, wr: f64| Build { key: "x".into(), share, wr, games: 1e5, items: HashMap::new() };
        let one = [build(0.9, 0.5)];
        let find = |listed: &[RawSkills], list: &[Build]| skill_orders(listed, 0.5, list);
        // everything listed: a common order that wins more, and not the rare one that wins the most
        let all = || vec![order("Q>W>E", 0.7, 0.49), order("W>Q>E", 0.27, 0.52), order("E>W>Q", 0.03, 0.6)];
        let (usual, better) = find(&all(), &one);
        assert_eq!((usual.as_str(), better), ("QWE", Some(Order { order: "WQE".into(), share: 0.27, gain: 0.03, build: false })));
        // five of six, and most matches are missing: they won 47.8% if the whole is to be right
        let mut five = vec![order("W>E>Q", 0.1, 0.55), order("Q>W>E", 0.16, 0.54), order("Q>E>W", 0.02, 0.5), order("E>W>Q", 0.01, 0.5), order("E>Q>W", 0.01, 0.5)];
        let (usual, better) = find(&five, &one);
        let better = better.unwrap();
        assert_eq!((usual.as_str(), better.order.as_str()), ("WQE", "WEQ"));
        assert!((better.gain - (0.55 - (0.506 - 0.055 - 0.0864 - 0.02) / 0.7)).abs() < 1e-3, "{better:?}");
        // barely better than a result that's only worked out
        (five[0].win_rate, five[1].win_rate) = (0.512, 0.511);
        assert_eq!(find(&five, &one).1, None);
        // half a point, or too few games
        assert_eq!(find(&[order("Q>W>E", 0.7, 0.49), order("W>Q>E", 0.3, 0.495)], &one).1, None);
        let few = [("Q>W>E", 0.7, 0.49), ("W>Q>E", 0.3, 0.52)].map(|(o, share, wr)| RawSkills { sample_count: 2_000. * share, ..order(o, share, wr) });
        assert_eq!(find(&few, &one).1, None);
        // a stronger build that fits everyone who plays the better order
        assert!(find(&all(), &[build(0.6, 0.48), build(0.3, 0.52)]).1.unwrap().build);
        assert!(!find(&all(), &[build(0.6, 0.498), build(0.3, 0.502)]).1.unwrap().build);
        // champions who level something else
        assert_eq!(find(&[order("R>Q>W>E", 0.7, 0.49), order("W>Q>E", 0.3, 0.52)], &one), (String::new(), None));
        assert_eq!(find(&[], &one), (String::new(), None));
    }
}
