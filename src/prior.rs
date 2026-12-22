//! What to expect from an augment on a champion before looking at that champion's own games: how it
//! does on every other champion, plus how often it's taken on this one. Small samples start from
//! here. The constants were tuned on held-out halves of patch 16.24's samples.
use crate::model::{AugStat, AugStatsFile};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Games it takes for a champion's own result to count as much as the other champions'.
pub const OWN_GAMES: f64 = 960.;
/// Most of the difference between pick rounds is noise, so a round needs far more games to stand out.
pub const ROUND_GAMES: f64 = 6000.;
/// Augments players pick more on a champion than elsewhere do better there, per e-fold.
const POPULARITY: f64 = 0.016;
/// The same for the gap between rounds, over all champions.
const EFFECT_GAMES: f64 = 20000.;

/// Expected gains, as fractions of a win.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Priors {
    /// champion -> augment -> gain over the champion's average
    lift: HashMap<u32, HashMap<u32, f32>>,
    /// augment -> how each round differs from the augment's overall gain
    rounds: HashMap<u32, [f32; 4]>,
}

/// A champion's own sample: (games, gain) overall and per round.
pub struct Own {
    pub games: f64,
    pub lift: f64,
    pub rounds: Vec<Option<(f64, f64)>>,
}

impl Own {
    /// The site tops thin rounds up to 150 games with older results and still reports 150. What
    /// gives it away is rounds adding up to more games than the augment has: scale those back.
    pub fn of(a: &AugStat) -> Own {
        let sum: f64 = a.slots.iter().flatten().map(|s| s.g).sum();
        let real = if sum > a.g * 1.02 && a.g > 0. { a.g / sum } else { 1. };
        let rounds: Vec<_> = a.slots.iter().map(|s| s.map(|s| (s.g * real, s.raw_wr.map_or(s.lift, |raw| raw - (s.wr - s.lift))))).collect();
        let games: f64 = rounds.iter().flatten().map(|r| r.0).sum();
        if games <= 0. {
            return Own { games: a.g, lift: a.lift, rounds };
        }
        Own { games, lift: rounds.iter().flatten().map(|(g, l)| g * l).sum::<f64>() / games, rounds }
    }
}

impl Priors {
    pub fn build(stats: &AugStatsFile) -> Priors {
        let mut rows = vec![];
        for (cid, rarities) in stats {
            let Ok(cid) = cid.parse::<u32>() else { continue };
            rows.extend(rarities.values().flatten().map(|a| (cid, a.id, Own::of(a))).filter(|r| r.2.games > 0.));
        }
        let (mut champ, mut aug, mut all) = (HashMap::<u32, f64>::new(), HashMap::<u32, f64>::new(), 0.);
        for (cid, id, own) in &rows {
            *champ.entry(*cid).or_default() += own.games;
            *aug.entry(*id).or_default() += own.games;
            all += own.games;
        }
        let popular = |cid: &u32, id: &u32, games: f64| {
            let expected = champ[cid] * aug[id] / all;
            POPULARITY * ((games + 5.) / (expected + 5.)).ln().clamp(-3., 3.)
        };
        let weight = |games: f64| 1. / (1. / OWN_GAMES + 1. / games);
        let mut total = HashMap::<u32, (f64, f64)>::new();
        let mut effect = HashMap::<u32, [(f64, f64); 4]>::new();
        for (cid, id, own) in &rows {
            let t = total.entry(*id).or_default();
            t.0 += weight(own.games);
            t.1 += weight(own.games) * (own.lift - popular(cid, id, own.games));
            let e = effect.entry(*id).or_default();
            for (e, r) in e.iter_mut().zip(&own.rounds) {
                if let Some((g, lift)) = r {
                    e.0 += g;
                    e.1 += g * (lift - own.lift);
                }
            }
        }
        let mut out = Priors::default();
        for (cid, id, own) in &rows {
            let (w, pop) = (weight(own.games), popular(cid, id, own.games));
            let others = total[id].0 - w; // without this champion's own result
            if others > 1. {
                let lift = (total[id].1 - w * (own.lift - pop)) / others + pop;
                out.lift.entry(*cid).or_default().insert(*id, lift as f32);
            }
        }
        out.rounds = effect.into_iter().map(|(id, e)| (id, e.map(|(g, sum)| (sum / (g + EFFECT_GAMES)) as f32))).collect();
        out
    }

    pub fn is_empty(&self) -> bool {
        self.lift.is_empty()
    }

    /// One champion's expectations: augment -> (gain, how each round differs).
    pub fn of(&self, cid: u32) -> HashMap<u32, (f64, [f64; 4])> {
        let round = |id| self.rounds.get(id).map_or([0.; 4], |r| r.map(f64::from));
        self.lift.get(&cid).into_iter().flatten().map(|(id, l)| (*id, (f64::from(*l), round(id)))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Slot;

    fn stat(id: u32, games: f64, lift: f64) -> AugStat {
        let slot = Slot { g: games / 4., wr: 0.5 + lift, lift, raw_wr: Some(0.5 + lift) };
        AugStat { id, g: games, wr: 0.5 + lift, lift, slots: vec![Some(slot); 4] }
    }

    #[test]
    fn a_champion_is_judged_by_the_others_not_by_itself() {
        let row = |lift| HashMap::from([("kGold".to_string(), vec![stat(1, 4000., lift), stat(2, 4000., 0.)])]);
        let stats = HashMap::from([("1".into(), row(-0.10)), ("2".into(), row(0.04)), ("3".into(), row(0.04))]);
        let p = Priors::build(&stats);
        assert!((p.of(1)[&1].0 - 0.04).abs() < 1e-3, "{:?}", p.of(1)[&1]);
        assert!(p.of(2)[&1].0 < 0.);
        assert!(p.of(9).is_empty());
    }

    #[test]
    fn topped_up_rounds_count_for_what_they_are() {
        let mut a = stat(1, 600., 0.02);
        assert_eq!(Own::of(&a).games, 600.);
        a.g = 150.; // four rounds of "150" out of 150 games
        let own = Own::of(&a);
        assert_eq!(own.games.round(), 150.);
        assert_eq!(own.rounds[0].unwrap().0.round(), 38.);
    }
}
