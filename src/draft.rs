//! Augment offers: what to do with this one, how past ones went, and practice.
//!
//! Rules this relies on (League wiki): every card on a screen shares a rarity, each card can be
//! rerolled once into the same rarity, and a card that has been shown never comes back.
use crate::{
    advisor::Offer,
    history::MatchRecord,
    model::{AugRating, Meta, Tier, RARITIES},
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Pentakill games hand out ability upgrades (HEAVY, POWER, THRASH, DOOM) on a screen of their
/// own, plus an unnamed bonus. They're extra: they don't use up a round.
pub fn bonus(id: u32) -> bool {
    (3170..=3176).contains(&id)
}

/// Names for augments League records but the statistics don't cover.
pub fn known_name(id: u32) -> Option<&'static str> {
    (id == 3176).then_some("Pentakill bonus")
}

// ------------------------------------------------------------------ the offer on screen

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Call {
    /// The one to keep, while the others still have a free reroll.
    Keep,
    Take,
    Reroll,
    Close,
    Skip,
}

impl Call {
    pub fn label(self) -> &'static str {
        match self {
            Call::Keep => "Best so far",
            Call::Take => "Take",
            Call::Reroll => "Reroll",
            Call::Close => "Close call",
            Call::Skip => "Skip",
        }
    }

    /// The card to click. It's drawn in yellow, and none of the others are.
    pub fn best(self) -> bool {
        matches!(self, Call::Keep | Call::Take)
    }

    /// What it's written in on a card that isn't the best one.
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Call::Close => crate::face::YELLOW,
            Call::Skip => [0xc0, 0xb2, 0xe0],
            _ => [0xff, 0xfd, 0xf8],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    pub call: Call,
    pub why: String,
    /// 1-3: how clearly the samples separate the best card from the next one.
    pub sure: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct Card {
    /// Win-rate gain over the champion's average; NaN = no data.
    pub delta: f64,
    /// Standard error of that gain.
    pub error: f64,
    pub rerolled: bool,
    /// Part of the player's own set.
    pub wanted: bool,
}

/// How uncertain a rating is: `prior` games already pull it toward the average.
pub fn error(games: f64, prior: f64) -> f64 {
    (0.25 / (games.max(0.) + prior.max(1.))).sqrt()
}

/// Normal CDF (Abramowitz & Stegun 7.1.26, good to 1e-7).
fn phi(x: f64) -> f64 {
    let z = x.abs() / std::f64::consts::SQRT_2;
    let t = 1. / (1. + 0.3275911 * z);
    let poly = t * (0.254829592 + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429))));
    let erf = 1. - poly * (-z * z).exp();
    if x < 0. {
        (1. - erf) / 2.
    } else {
        (1. + erf) / 2.
    }
}

/// One verdict per card. `pool` = gains of the cards a reroll could still turn up, all equally
/// likely. Rerolling anything but the best card is free, so that always comes first; giving up
/// the best card is worth it only if the average result improves.
pub fn judge(cards: &[Card], pool: &[f64]) -> Vec<Option<Verdict>> {
    let mut order: Vec<usize> = (0..cards.len()).filter(|&i| cards[i].delta.is_finite()).collect();
    if order.len() < 2 {
        return vec![None; cards.len()];
    }
    order.sort_by(|&a, &b| cards[b].wanted.cmp(&cards[a].wanted).then(cards[b].delta.total_cmp(&cards[a].delta)));
    let best = order[0];
    let next = order[1];
    let top = cards[best].delta;
    let spread = cards[best].error.hypot(cards[next].error).max(1e-6);
    let sure = match phi((top - cards[next].delta) / spread) {
        p if cards[best].wanted || p >= 0.9 => 3,
        p if p >= 0.7 => 2,
        _ => 1,
    };
    let share = |floor: f64| pool.iter().filter(|d| **d > floor).count() as f64 / pool.len().max(1) as f64;
    // no point in rerolling once nothing left can beat the best card
    let free = |i: usize| !cards[i].rerolled && share(top) > 0.;
    let others_open = (0..cards.len()).any(|i| i != best && free(i));
    (0..cards.len())
        .map(|i| {
            let (call, why) = if i != best {
                if free(i) {
                    (Call::Reroll, format!("Free · {:.0}% to beat the best", share(top) * 100.))
                } else if !cards[i].delta.is_finite() {
                    return None;
                } else if i == next && sure == 1 {
                    (Call::Close, "Too close to separate".into())
                } else {
                    (Call::Skip, format!("{:.1} pts behind", (top - cards[i].delta) * 100.))
                }
            } else if cards[i].wanted {
                (Call::Take, "In your set".into())
            } else if others_open {
                (Call::Keep, "Reroll the others first".into())
            } else if free(i) {
                // the reroll replaces this card, but the other two stay as a fallback
                let gain = pool.iter().map(|d| d.max(cards[next].delta) - top).sum::<f64>() / pool.len() as f64;
                let odds = format!("{:.0}% to improve · {:+.1} avg", share(top) * 100., gain * 100.);
                if gain > 0.002 {
                    (Call::Reroll, odds)
                } else if gain > -0.002 {
                    (Call::Close, odds)
                } else {
                    (Call::Take, odds)
                }
            } else if sure == 1 {
                (Call::Close, "Too close to separate".into())
            } else {
                (Call::Take, format!("{:.1} pts ahead", (top - cards[next].delta) * 100.))
            };
            Some(Verdict { call, why, sure })
        })
        .collect()
}

/// Gains of every card of `rarity` that could still turn up for this champion.
pub fn pool(meta: &Meta, ratings: &HashMap<u32, AugRating>, rarity: &str, round: u32, seen: &HashSet<u32>) -> Vec<f64> {
    ratings
        .iter()
        .filter(|(id, r)| !r.global && !bonus(**id) && !seen.contains(id))
        .filter(|(id, _)| meta.augs.get(&id.to_string()).is_some_and(|a| a.rarity == rarity))
        .map(|(_, r)| r.at_round(Some(round)).0.delta)
        .filter(|d| d.is_finite())
        .collect()
}

/// Place among every augment of the same rarity (1 = highest), and how many there are.
pub fn place(meta: &Meta, ratings: &HashMap<u32, AugRating>, id: u32, round: u32) -> Option<(u32, u32)> {
    let rarity = &meta.augs.get(&id.to_string())?.rarity;
    let own = ratings.get(&id)?.at_round(Some(round)).0.delta;
    if !own.is_finite() {
        return None;
    }
    let (mut of, mut above) = (0, 0);
    for (other, r) in ratings {
        if meta.augs.get(&other.to_string()).is_some_and(|a| a.rarity == *rarity) {
            let d = r.at_round(Some(round)).0.delta;
            if d.is_finite() {
                of += 1;
                above += u32::from(d > own);
            }
        }
    }
    Some((above + 1, of.max(above + 1)))
}

/// Which cards on screen have already used their reroll, tracked by position: the card in a
/// place changed, so that place's reroll is gone.
#[derive(Clone, Debug, Default)]
pub struct Rerolls {
    cards: Vec<(u32, f32)>,
    used: Vec<f32>,
}

impl Rerolls {
    /// `now` = card ids and centre x; cards closer than `reach` are in the same place.
    pub fn see(&mut self, now: &[(u32, f32)], reach: f32) -> Vec<bool> {
        for (id, x) in now {
            match self.cards.iter_mut().find(|(_, old)| (old - x).abs() < reach) {
                Some(card) if card.0 != *id => {
                    *card = (*id, *x);
                    self.used.push(*x);
                }
                Some(_) => {}
                None => self.cards.push((*id, *x)), // a title that wasn't read the first time
            }
        }
        now.iter().map(|(_, x)| self.used.iter().any(|u| (u - x).abs() < reach)).collect()
    }
}

/// The last click on a card, by where the card is and not which one: a card rerolled a moment
/// before may not have been read yet.
#[derive(Clone, Copy, Debug)]
pub struct Click {
    pub x: f32,
    pub at: std::time::Instant,
}

impl Click {
    /// The card in that place. `cards` = ids and centre x, `reach` as in `Rerolls::see`.
    pub fn card(&self, cards: &[(u32, f32)], reach: f32) -> Option<u32> {
        let off = |c: &&(u32, f32)| (c.1 - self.x).abs();
        cards.iter().min_by(|a, b| off(a).total_cmp(&off(b))).filter(|c| off(c) < reach).map(|c| c.0)
    }
}

/// Match each offer to the augment League recorded for it. Slots normally follow the rounds, but
/// bonus augments go in front and push everything along, so look for the offered cards first.
pub fn match_recorded(offers: &mut [Offer], slots: &[Option<u32>]) {
    let mut taken = vec![false; slots.len()];
    for offer in offers.iter_mut() {
        let offered = |id: u32| offer.choices.iter().any(|c| c.0 == id);
        let at = (0..slots.len())
            .filter(|&i| !taken[i] && slots[i].is_some_and(offered))
            .max_by_key(|&i| (slots[i] == offer.picked, std::cmp::Reverse(i)));
        offer.recorded = at.and_then(|i| slots[i]);
        if let Some(i) = at {
            taken[i] = true;
        }
    }
    // an augment can turn into another one after it's picked: fall back to the round's own slot
    let shift = slots.iter().flatten().filter(|id| bonus(**id)).count();
    for offer in offers.iter_mut().filter(|o| o.recorded.is_none() && o.round > 0) {
        let i = offer.round as usize - 1 + shift;
        if taken.get(i) == Some(&false) {
            offer.recorded = slots[i];
            taken[i] = slots[i].is_some();
        }
    }
}

// ------------------------------------------------------------------ looking back

/// "B 38/96" -> (38, 96): the place saved with each offered card when it was shown.
pub fn parse_place(label: &str) -> Option<(u32, u32)> {
    let (rank, of) = label.split_whitespace().last()?.split_once('/')?;
    let (rank, of) = (rank.parse().ok()?, of.parse().ok()?);
    (rank >= 1 && of >= rank).then_some((rank, of))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scored {
    pub best: u32,
    pub took: u32,
    /// Places given up by not taking the best card shown.
    pub behind: u32,
    /// 100 = took the best card shown; 0 = passed up the best of the rarity for the worst.
    pub score: f64,
}

pub fn score(offer: &Offer) -> Option<Scored> {
    let took = offer.recorded.or(offer.picked)?;
    let places: Option<Vec<_>> = offer.choices.iter().map(|(id, label)| Some((*id, parse_place(label)?))).collect();
    let places = places.filter(|p| p.len() >= 2 && !p.iter().any(|(id, _)| bonus(*id)))?;
    let (_, (rank, of)) = *places.iter().find(|(id, _)| *id == took)?;
    let (best, (top, _)) = *places.iter().min_by_key(|(_, (rank, _))| *rank)?;
    let behind = rank - top;
    Some(Scored { best, took, behind, score: 100. * (1. - behind as f64 / (of - 1).max(1) as f64) })
}

/// Mean of the match's scored offers.
pub fn match_score(game: &MatchRecord) -> Option<f64> {
    let scores: Vec<f64> = game.offers.iter().filter_map(score).map(|s| s.score).collect();
    (!scores.is_empty()).then(|| scores.iter().sum::<f64>() / scores.len() as f64)
}

#[derive(Debug, Default)]
pub struct Habits {
    pub games: usize,
    pub offers: usize,
    pub took_best: usize,
    /// Rerolls used on cards, out of two free ones per offer.
    pub rerolls: usize,
    pub score: f64,
    /// Mean score of the older and newer half, once there are enough games to split.
    pub trend: Option<(f64, f64)>,
    /// The most expensive single pick: game, offer and score.
    pub worst: Option<(u64, u32, Scored)>,
    /// Match scores, oldest first.
    pub matches: Vec<f64>,
}

/// `games` newest first, as saved.
pub fn habits<'a>(games: impl DoubleEndedIterator<Item = &'a MatchRecord>) -> Habits {
    let mut out = Habits::default();
    let mut total = 0.;
    for game in games.rev() {
        let Some(mean) = match_score(game) else { continue };
        out.games += 1;
        out.matches.push(mean);
        for offer in &game.offers {
            let Some(s) = score(offer) else { continue };
            out.offers += 1;
            out.took_best += usize::from(s.behind == 0);
            out.rerolls += offer.rerolled.len().min(2);
            total += s.score;
            if s.behind > 0 && out.worst.as_ref().is_none_or(|w| s.score < w.2.score) {
                out.worst = Some((game.game_id, offer.round, s));
            }
        }
    }
    out.score = total / out.offers.max(1) as f64;
    if out.matches.len() >= 8 {
        let (old, new) = out.matches.split_at(out.matches.len() / 2);
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        out.trend = Some((mean(old), mean(new)));
    }
    out
}

/// Whether the advice goes together with winning, in your own matches. Remakes don't count.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Check {
    /// Games and wins when you took the strongest card at least three times in four, and when you didn't.
    pub mostly: (usize, usize),
    pub rarely: (usize, usize),
    /// Matches with a chance from the draft: how many, the wins it expected, and the wins.
    pub drafts: (usize, f64, usize),
}

/// Fewer games than this of either kind say nothing.
pub const ENOUGH: usize = 20;

pub fn check<'a>(games: impl Iterator<Item = &'a MatchRecord>) -> Check {
    let mut out = Check::default();
    for g in games.filter(|g| g.duration_secs >= 300) {
        if let Some(c) = g.chance {
            out.drafts = (out.drafts.0 + 1, out.drafts.1 + c, out.drafts.2 + usize::from(g.win));
        }
        let scored: Vec<_> = g.offers.iter().filter_map(score).collect();
        if scored.len() < 2 {
            continue; // one offer is no habit
        }
        let best = scored.iter().filter(|s| s.behind == 0).count();
        let side = if best * 4 >= scored.len() * 3 { &mut out.mostly } else { &mut out.rarely };
        *side = (side.0 + 1, side.1 + usize::from(g.win));
    }
    out
}

impl Check {
    /// The difference in win rate and how far off luck alone could put it (95%); None = too few games.
    pub fn gap(&self) -> Option<(f64, f64)> {
        let ((a, aw), (b, bw)) = (self.mostly, self.rarely);
        if a.min(b) < ENOUGH {
            return None;
        }
        let (p, q) = (aw as f64 / a as f64, bw as f64 / b as f64);
        // one win and one loss added to each, so a clean sweep doesn't look certain
        let spread = |w: usize, n: usize| {
            let p = (w + 1) as f64 / (n + 2) as f64;
            p * (1. - p) / (n + 2) as f64
        };
        Some((p - q, 1.96 * (spread(aw, a) + spread(bw, b)).sqrt()))
    }
}

// ------------------------------------------------------------------ practice

#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub champion: u32,
    pub round: u32,
    /// Card, place and letter, e.g. (1133, (38, 96), B).
    pub cards: Vec<(u32, (u32, u32), Option<Tier>)>,
    /// What was taken in the real game; None for a made-up offer.
    pub took: Option<u32>,
    /// The build the places are for (`Build::key`), if it's known.
    pub build: String,
}

impl Question {
    pub fn best(&self) -> u32 {
        self.cards.iter().min_by_key(|c| c.1 .0).map(|c| c.0).unwrap_or(0)
    }
}

/// Every past offer that can be replayed, newest game first.
pub fn past_questions(games: &[MatchRecord]) -> Vec<Question> {
    games
        .iter()
        .flat_map(|g| g.offers.iter().map(move |o| (g, o)))
        .filter_map(|(g, o)| {
            let s = score(o)?;
            let cards = o.choices.iter().map(|(id, label)| Some((*id, parse_place(label)?, Tier::read(label)))).collect::<Option<Vec<_>>>()?;
            Some(Question { champion: g.champion, round: o.round, cards, took: Some(s.took), build: o.build.clone() })
        })
        .collect()
}

/// Small deterministic generator: practice offers don't need better randomness.
pub struct Dice(pub u64);
impl Dice {
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n.saturating_sub(1))
    }
}

/// Three cards of one rarity this champion can be offered.
pub fn made_up(meta: &Meta, ratings: &HashMap<u32, AugRating>, champion: u32, dice: &mut Dice) -> Option<Question> {
    let round = 1 + dice.below(4) as u32;
    let rarity = RARITIES[dice.below(3)].0;
    let mut ids: Vec<u32> = ratings
        .iter()
        .filter(|(id, r)| !r.global && !bonus(**id) && meta.augs.get(&id.to_string()).is_some_and(|a| a.rarity == rarity))
        .map(|(id, _)| *id)
        .collect();
    ids.sort_unstable();
    let mut cards = vec![];
    while cards.len() < 3 {
        if ids.is_empty() {
            return None;
        }
        let id = ids.swap_remove(dice.below(ids.len()));
        cards.push((id, place(meta, ratings, id, round)?, Some(ratings.get(&id)?.at_round(Some(round)).0.tier)));
    }
    Some(Question { champion, round, cards, took: None, build: String::new() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Rating, Tier};
    use serde_json::json;

    fn card(delta: f64, rerolled: bool) -> Card {
        Card { delta, error: 0.002, rerolled, wanted: false }
    }
    fn calls(cards: &[Card], pool: &[f64]) -> Vec<Call> {
        judge(cards, pool).into_iter().map(|v| v.unwrap().call).collect()
    }

    #[test]
    fn worst_cards_reroll_first_and_the_best_only_when_it_pays() {
        let pool = [-0.03, -0.02, -0.01, 0.0, 0.01, 0.05];
        let fresh = [card(0.02, false), card(-0.01, false), card(-0.02, false)];
        assert_eq!(calls(&fresh, &pool), [Call::Keep, Call::Reroll, Call::Reroll]);
        // the others are spent and the best is strong: one card in six beats it
        let spent = [card(0.02, false), card(-0.01, true), card(-0.02, true)];
        assert_eq!(calls(&spent, &pool), [Call::Take, Call::Skip, Call::Skip]);
        assert!(judge(&spent, &pool)[0].as_ref().unwrap().why.starts_with("17%"));
        // everything is poor: most of the pool is better
        let poor = [card(-0.02, false), card(-0.03, true), card(-0.04, true)];
        assert_eq!(calls(&poor, &pool)[0], Call::Reroll);
        // nothing left to reroll
        let done = [card(0.02, true), card(-0.01, true), card(-0.02, true)];
        assert_eq!(calls(&done, &pool), [Call::Take, Call::Skip, Call::Skip]);
        assert_eq!(calls(&fresh, &[]), [Call::Take, Call::Skip, Call::Skip]);
    }

    #[test]
    fn close_calls_come_from_sample_size_and_wanted_cards_win() {
        let noisy = |delta| Card { delta, error: 0.02, rerolled: true, wanted: false };
        let v = judge(&[noisy(0.011), noisy(0.01), noisy(-0.1)], &[0.0]);
        assert_eq!(v[0].as_ref().unwrap().call, Call::Close);
        assert_eq!(v[1].as_ref().unwrap().call, Call::Close);
        assert_eq!(v[2].as_ref().unwrap().call, Call::Skip);
        assert_eq!(v[0].as_ref().unwrap().sure, 1);
        let sure = judge(&[card(0.011, true), card(-0.01, true)], &[0.0]);
        assert_eq!(sure[0].as_ref().unwrap().sure, 3);
        let mine = Card { wanted: true, ..card(-0.02, false) };
        assert_eq!(calls(&[mine, card(0.03, true)], &[0.05]), [Call::Take, Call::Skip]);
        // one unknown card can still be rerolled, but is never judged on numbers
        let v = judge(&[card(0.01, false), card(0., true), card(f64::NAN, true)], &[0.0]);
        assert!(v[2].is_none());
        assert!(judge(&[card(0.01, false), card(f64::NAN, false)], &[0.0]).iter().all(Option::is_none));
        assert!((phi(0.) - 0.5).abs() < 1e-6 && (phi(1.2816) - 0.9).abs() < 1e-4 && (phi(-1.2816) - 0.1).abs() < 1e-4);
    }

    #[test]
    fn a_click_takes_the_card_that_ended_up_there() {
        let click = Click { x: 1000., at: std::time::Instant::now() };
        assert_eq!(click.card(&[(1, 500.), (2, 1004.), (3, 1500.)], 170.), Some(2));
        assert_eq!(click.card(&[(1, 500.), (9, 990.), (3, 1500.)], 170.), Some(9)); // rerolled since
        assert_eq!(click.card(&[(1, 500.), (3, 1500.)], 170.), None); // its title wasn't read
        assert_eq!(click.card(&[], 170.), None);
    }

    #[test]
    fn rerolls_follow_the_place_not_the_order() {
        let mut r = Rerolls::default();
        // the third title was missed on the first read: that's not a reroll
        assert_eq!(r.see(&[(1, 100.), (2, 500.)], 100.), [false, false]);
        assert_eq!(r.see(&[(1, 100.), (2, 500.), (3, 900.)], 100.), [false; 3]);
        assert_eq!(r.see(&[(4, 110.), (2, 500.), (3, 900.)], 100.), [true, false, false]);
        assert_eq!(r.see(&[(2, 500.), (5, 890.)], 100.), [false, true]);
        assert_eq!(r.see(&[(4, 110.), (2, 500.), (5, 890.)], 100.), [true, false, true]);
    }

    fn offer(round: u32, ids: [u32; 3], picked: Option<u32>) -> Offer {
        let choices = ids.iter().enumerate().map(|(i, id)| (*id, format!("B {}/71", 1 + 10 * i))).collect();
        Offer { round, choices, picked, ..Default::default() }
    }

    #[test]
    fn recorded_augments_match_by_card_when_bonuses_shift_the_slots() {
        // a real Pentakill game: the bonus and HEAVY come first
        let slots = [3176, 3170, 2132, 1333, 1105, 1029].map(Some);
        let mut offers = [offer(0, [3170, 3171, 3172], None), offer(1, [5, 2132, 6], None), offer(2, [1333, 7, 8], Some(1333))];
        match_recorded(&mut offers, &slots);
        assert_eq!(offers.map(|o| o.recorded), [Some(3170), Some(2132), Some(1333)]);
        // no bonus: rounds are slots, and a card that changed after picking is still found
        let mut offers = [offer(1, [1, 2, 3], Some(1)), offer(2, [4, 5, 6], Some(4))];
        match_recorded(&mut offers, &[Some(99), Some(4), None, None, None, None]);
        assert_eq!(offers.map(|o| o.recorded), [Some(99), Some(4)]);
        let mut offers = [offer(1, [1, 2, 3], None), offer(4, [4, 5, 6], None)];
        match_recorded(&mut offers, &[Some(2), None, None, None, None, None]);
        assert_eq!(offers.map(|o| o.recorded), [Some(2), None]);
    }

    fn game(id: u64, offers: Vec<Offer>) -> MatchRecord {
        serde_json::from_value(json!({"game_id":id,"champion":1,"patch":"16.24","created_ms":id,"duration_secs":900,"win":true,
            "kills":1,"deaths":1,"assists":1,"damage":1,"items":[],"augments":[],"offers":offers}))
        .unwrap()
    }

    #[test]
    fn reviews_compare_the_pick_with_the_best_card_shown() {
        assert_eq!(parse_place("S+ 2/71"), Some((2, 71)));
        assert_eq!(parse_place("S+"), None);
        assert_eq!(parse_place("B 9/3"), None);
        let best = score(&offer(1, [1, 2, 3], Some(1))).unwrap();
        assert_eq!((best.behind, best.score), (0, 100.));
        let worse = score(&offer(1, [1, 2, 3], Some(3))).unwrap();
        assert_eq!((worse.best, worse.behind), (1, 20));
        assert!((worse.score - 100. * (1. - 20. / 70.)).abs() < 1e-9);
        assert!(score(&offer(1, [1, 2, 3], None)).is_none());
        assert!(score(&offer(1, [1, 2, 3], Some(9))).is_none());
        assert!(score(&offer(0, [3170, 3171, 3172], Some(3170))).is_none());
        // League's record outranks the inferred click
        assert_eq!(score(&Offer { recorded: Some(1), ..offer(1, [1, 2, 3], Some(3)) }).unwrap().took, 1);

        let mut rerolled = offer(2, [1, 2, 3], Some(3));
        rerolled.rerolled = vec![8, 9, 10];
        let games = [game(9, vec![offer(1, [1, 2, 3], Some(1)), rerolled]), game(3, vec![]), game(2, vec![offer(1, [1, 2, 3], Some(1))])];
        let h = habits(games.iter());
        assert_eq!((h.games, h.offers, h.took_best, h.rerolls), (2, 3, 2, 2));
        assert_eq!(h.worst.unwrap().0, 9);
        assert!(h.trend.is_none() && h.matches.len() == 2 && h.matches[0] > h.matches[1]);
        assert_eq!(habits([].iter()).score, 0.);
        let q = past_questions(&games);
        assert_eq!(q.len(), 3);
        assert_eq!((q[0].best(), q[0].took), (1, Some(1)));
    }

    #[test]
    fn advice_is_only_judged_on_enough_games() {
        let play = |took: u32, win: bool, chance: Option<f64>| MatchRecord {
            win,
            chance,
            ..game(1, vec![offer(1, [1, 2, 3], Some(took)), offer(2, [1, 2, 3], Some(took))])
        };
        let mut games: Vec<_> = (0..20).map(|i| play(1, i < 15, Some(0.5))).collect();
        games.extend((0..19).map(|i| play(3, i < 5, None)));
        games.push(game(2, vec![offer(1, [1, 2, 3], Some(1))])); // one offer: not counted
        let c = check(games.iter());
        assert_eq!((c.mostly, c.rarely, c.drafts), ((20, 15), (19, 5), (20, 10., 15)));
        assert!(c.gap().is_none());
        games.push(MatchRecord { duration_secs: 120, ..play(3, false, Some(0.5)) });
        assert_eq!(check(games.iter()), c);
        games.push(play(3, false, None));
        let (gap, luck) = check(games.iter()).gap().unwrap();
        assert!((gap - 0.5).abs() < 1e-9 && gap > luck && luck > 0.2, "{gap} {luck}");
    }

    #[test]
    fn made_up_offers_use_cards_the_champion_can_get() {
        let mut meta = Meta::default();
        let mut ratings = HashMap::new();
        for id in 1..=30 {
            meta.augs.entry(id.to_string()).or_default().rarity = RARITIES[id as usize % 3].0.into();
            let overall = Rating { tier: Tier::B, wr: 0.5, delta: id as f64 / 1000., games: 500. };
            ratings.insert(id, AugRating { overall, rounds: vec![], global: id > 27, informed: false, errors: vec![] });
        }
        let mut dice = Dice(7);
        for _ in 0..200 {
            let q = made_up(&meta, &ratings, 5, &mut dice).unwrap();
            let ids: HashSet<u32> = q.cards.iter().map(|c| c.0).collect();
            assert_eq!(ids.len(), 3);
            assert!(ids.iter().all(|id| *id <= 27) && ids.iter().map(|id| id % 3).collect::<HashSet<_>>().len() == 1);
            assert_eq!(q.best(), *ids.iter().max().unwrap());
        }
        assert_eq!(place(&meta, &ratings, 30, 1), Some((1, 10)));
        let seen = HashSet::from([3, 6]);
        assert_eq!(pool(&meta, &ratings, RARITIES[0].0, 1, &seen).len(), 7);
        assert!(made_up(&meta, &HashMap::new(), 5, &mut dice).is_none());
    }
}
