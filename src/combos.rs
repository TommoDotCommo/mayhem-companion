//! Mechanic-based pair ideas. These do not change empirical win rates.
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

pub fn tracker(meta: &Meta, picks: &[u32], goal: &[u32], pool: &[crate::model::AugStat]) -> Vec<(String, String)> {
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
    for pair in pairs(meta, picks) {
        if !pair.complete && !pool.is_empty() && !pool.iter().any(|a| a.id == pair.partner) {
            continue;
        }
        let label = if pair.complete { "Pair" } else { "Possible" };
        rows.push((format!("{label} · {}", pair.kind), format!("{} + {}", name(meta, pair.have), name(meta, pair.partner))));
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
        assert!(tracker(&meta, &[1], &[], &pool).is_empty());
        assert_eq!(tracker(&meta, &[2], &[1, 2], &pool).len(), 2);
        assert_eq!(tracker(&meta, &[1, 2], &[1, 2], &pool)[0].1, "Complete");
        meta.augs.remove("2");
        assert!(pairs(&meta, &[1]).is_empty());
    }
}

pub fn catalog(meta: &Meta) -> Vec<(u32, u32, &'static str)> {
    let ids: std::collections::HashMap<_, u32> =
        meta.augs.iter().filter_map(|(id, a)| Some((a.name_en.as_str(), id.parse().ok()?))).collect();

    PAIRS.iter().filter_map(|&(a, b, k)| Some((*ids.get(a)?, *ids.get(b)?, k))).collect()
}
