//! Pairs of cards: the measured ones (see `builds`) and, where there are none, ideas from what the
//! cards do. The ideas never change a rating.
use crate::builds::Builds;
use crate::model::Meta;

// Match both names against this patch's data. Missing or renamed augments
// disappear from suggestions instead of being matched to a recycled ID.
const PAIRS: &[(&str, &str, &str)] = &[
    ("Ethereal Weapon", "Mystic Punch", "On-hit cooldowns"),
    ("Ethereal Weapon", "Firebrand", "On-hit burn"),
    ("Ethereal Weapon", "Juiced", "On-hit damage"),
    ("Dual Wield", "Firebrand", "On-hit burn"),
    ("Double Tap", "Juiced", "Crit and on-hit"),
    ("Double Tap", "Firebrand", "Crit and on-hit"),
    ("Vulnerability", "Infernal Conduit", "Burn crits"),
    ("Vulnerability", "Firebrand", "Burn crits"),
    ("Vulnerability", "Pressure Cooker", "Burn crits"),
    ("Jeweled Gauntlet", "Soul Siphon", "Healing from crits"),
    ("It's Critical", "Jeweled Gauntlet", "Ability crits"),
    ("It's Critical", "Tank It Or Leave It", "Crit defence"),
    ("Critical Rhythm", "Double Tap", "Crit and attack speed"),
    ("Infinite Recursion", "With Haste", "Haste to speed"),
    ("Recursion", "With Haste", "Haste to speed"),
    ("Eureka", "With Haste", "Haste to speed"),
    ("Courage of the Colossus", "Cruelty", "Immobilize"),
    ("Slap Around", "Cruelty", "Immobilize"),
    ("Soul Eater", "Courage of the Colossus", "Immobilize"),
    ("Windspeaker's Blessing", "Sonic Boom", "Ally support"),
    ("Enchanting Butterflies", "Spirit Bomb", "Ally support"),
];

#[derive(Debug, PartialEq)]
pub struct Pair {
    pub have: u32,
    pub partner: u32,
    pub kind: &'static str,
    pub complete: bool,
}

pub fn pairs(meta: &Meta, picks: &[u32]) -> Vec<Pair> {
    if picks.is_empty() {
        return vec![];
    }
    let mut rows = vec![];
    for (x, y, kind) in catalog(meta) {
        let (have, partner) = if picks.contains(&x) {
            (x, y)
        } else if picks.contains(&y) {
            (y, x)
        } else {
            continue;
        };
        rows.push(Pair { have, partner, kind, complete: picks.contains(&partner) });
    }
    rows.sort_by_key(|r| !r.complete);
    rows
}

pub fn name(meta: &Meta, id: u32) -> String {
    meta.augs.get(&id.to_string()).map(|a| a.name_en.clone()).unwrap_or_else(|| format!("#{id}"))
}

pub fn progress(goal: &[u32], picks: &[u32]) -> (usize, Vec<u32>) {
    let missing: Vec<_> = goal.iter().copied().filter(|id| !picks.contains(id)).collect();
    (goal.len() - missing.len(), missing)
}

/// Rows about your set and the pairs you have or could still get. `gone`: cards that can't come back.
pub fn tracker(meta: &Meta, kit: Option<&Builds>, picks: &[u32], gone: &[u32], goal: &[u32], pool: &[crate::model::AugStat]) -> Vec<(String, String)> {
    let mut rows = vec![];
    if !goal.is_empty() {
        let (count, missing) = progress(goal, picks);
        let label = format!("My set {count}/{}", goal.len());
        let value = if missing.is_empty() {
            "Complete".into()
        } else {
            format!("Missing  {}", missing.iter().map(|id| name(meta, *id)).collect::<Vec<_>>().join(" · "))
        };
        rows.push((label, value));
    }
    let mut row = |have: u32, partner: u32, what: &str| {
        let complete = picks.contains(&partner);
        if complete || !gone.contains(&partner) {
            let label = if complete { "Pair" } else { "Possible" };
            rows.push((format!("{label} · {what}"), format!("{} + {}", name(meta, have), name(meta, partner))));
        }
    };
    for (have, partner, pair) in kit.map(|k| k.pairs_with(picks)).unwrap_or_default() {
        row(have, partner, &pair.points());
    }
    for pair in pairs(meta, picks) {
        let measured = kit.is_some_and(|k| k.together(pair.have, pair.partner).is_some());
        let offered = pair.complete || pool.is_empty() || pool.iter().any(|a| a.id == pair.partner);
        if !measured && offered {
            row(pair.have, pair.partner, pair.kind);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn progress_deduplicates_picks_and_ignores_unrelated_cards() {
        assert_eq!(progress(&[1, 2, 3], &[2, 2, 5]), (1, vec![1, 3]));
        assert_eq!(progress(&[2, 1], &[1, 2]), (2, vec![]));
    }
    #[test]
    fn pairs_are_symmetric_and_patch_scoped() {
        let mut meta = Meta::default();
        for (id, name) in [(1, "Recursion"), (2, "With Haste")] {
            meta.augs.entry(id.to_string()).or_default().name_en = name.into();
        }
        assert_eq!(pairs(&meta, &[2])[0].partner, 1);
        assert_eq!(pairs(&meta, &[1])[0].partner, 2);
        let rows = pairs(&meta, &[1, 2, 1]);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].complete);
        let pool = [crate::model::AugStat { id: 1, ..Default::default() }];
        assert!(tracker(&meta, None, &[1], &[], &[], &pool).is_empty());
        assert_eq!(tracker(&meta, None, &[2], &[], &[1, 2], &pool).len(), 2);
        assert_eq!(tracker(&meta, None, &[1, 2], &[], &[1, 2], &pool)[0].1, "Complete");
        meta.augs.remove("2");
        assert!(pairs(&meta, &[1]).is_empty());
    }
    #[test]
    fn measured_pairs_come_first_and_replace_the_idea() {
        let mut meta = Meta::default();
        for (id, name) in [(1, "Recursion"), (2, "With Haste"), (3, "Firebrand"), (4, "Terror")] {
            meta.augs.entry(id.to_string()).or_default().name_en = name.into();
        }
        let kit = crate::builds::tests::with_pairs(&[(1, 3, 1e6, 0.60), (1, 4, 1e6, 0.62), (2, 4, 1e6, 0.45)]);
        let rows = |picks: &[u32], gone: &[u32]| tracker(&meta, Some(&kit), picks, gone, &[], &[]).into_iter().map(|r| format!("{}: {}", r.0, r.1)).collect::<Vec<_>>();
        let (best, next) = (kit.together(1, 4).unwrap().points(), kit.together(1, 3).unwrap().points());
        let idea = format!("Possible · {}: Recursion + With Haste", catalog(&meta)[0].2);
        assert_eq!(rows(&[1], &[]), [format!("Possible · {best}: Recursion + Terror"), format!("Possible · {next}: Recursion + Firebrand"), idea.clone()]);
        assert_eq!(rows(&[1, 3], &[4]), [format!("Pair · {next}: Recursion + Firebrand"), idea]);
        assert!(rows(&[4], &[1]).is_empty()); // the weaker one isn't worth going for
        let measured = crate::builds::tests::with_pairs(&[(1, 2, 1e6, 0.45)]);
        assert!(tracker(&meta, Some(&measured), &[1], &[], &[], &[]).is_empty());
    }
}

pub fn catalog(meta: &Meta) -> Vec<(u32, u32, &'static str)> {
    let ids: std::collections::HashMap<_, u32> =
        meta.augs.iter().filter_map(|(id, a)| Some((a.name_en.as_str(), id.parse().ok()?))).collect();

    PAIRS.iter().filter_map(|&(a, b, k)| Some((*ids.get(a)?, *ids.get(b)?, k))).collect()
}
