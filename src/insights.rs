//! Explainable bench ranking with arammeta's trained team model. It picks the winner of about 56%
//! of games: enough to order a bench, not a match win probability.
use crate::{
    config::Config,
    model::{champion_rating, Meta},
};
use std::collections::HashSet;

/// One point = one percentage point of champion win rate, so every part is on the same scale.
#[derive(Debug, Default)]
pub struct Recommendation {
    pub score: f64,
    pub base: f64,
    pub synergy: f64,
    pub composition: f64,
    pub reasons: Vec<String>,
}

/// A team's shape, labelled the way the model's tables are keyed.
struct Shape {
    score: f64,
    lacks: Vec<&'static str>,
    ad_share: f64,
}

/// Partial teams are projected to five players, and count for less.
fn shape(meta: &Meta, ids: &[u32]) -> Shape {
    let rules = &meta.recommendation_composition;
    let size = ids.len().max(1) as f64;
    let team: Vec<_> = ids.iter().filter_map(|id| meta.champs.get(&id.to_string())).collect();
    let stat = |key: &str| team.iter().filter_map(|c| c.comp.get(key)).filter(|v| v.is_finite()).sum::<f64>();
    let count = |n: usize| match n as f64 * 5. / size {
        n if n >= 1.5 => "2+",
        n if n >= 0.5 => "1",
        _ => "0",
    };
    let role = |tag: &str| count(team.iter().flat_map(|c| &c.tags).filter(|t| *t == tag).count());
    let lacks: Vec<&'static str> = ["wave", "cc", "engage", "damage", "poke", "sustain", "front"]
        .into_iter()
        .filter(|key| rules.lack_thresholds.get(*key).is_some_and(|t| *t > 0. && stat(key) < t * (size / 5.)))
        .collect();
    let (physical, magic) = (stat("phys"), stat("magic"));
    let ad_share = if physical + magic > 0. { physical / (physical + magic) } else { 0.5 };
    let ad = match ad_share {
        s if s < 0.35 => "<35% AD",
        s if s < 0.45 => "35-45% AD",
        s if s < 0.55 => "45-55% AD",
        s if s < 0.65 => "55-65% AD",
        _ => ">=65% AD",
    };
    let front = count(team.iter().filter(|c| c.comp.get("front").is_some_and(|v| *v >= 2.)).count());
    let state = |key: &str| format!("{key} {}", if lacks.contains(&key) { "lack" } else { "ok" });
    let score = [
        ("ad_front", format!("{front} front|{ad}")),
        ("poke_front", format!("{front} front|{}", state("poke"))),
        ("wave_engage", format!("{}|{}", state("wave"), state("engage"))),
        ("all_lacks", count(lacks.len()).to_string()),
        ("mage_ad", format!("{}|{ad}", role("Mage"))),
        ("marksman_ad", format!("{}|{ad}", role("Marksman"))),
    ]
    .iter()
    .filter_map(|(table, key)| Some(rules.table_weights.get(*table)? * rules.tables.get(*table)?.get(key)?))
    .sum::<f64>();
    let clamp = if rules.clamp > 0. { rules.clamp } else { 0.05 };
    Shape { score: score.clamp(-clamp, clamp) * ((size - 1.) / 4.).clamp(0., 1.), lacks, ad_share }
}

pub fn recommend(meta: &Meta, cfg: &Config, candidate: u32, teammates: &[u32]) -> Option<Recommendation> {
    let champ = meta.champs.get(&candidate.to_string())?;
    if champ.g <= 0.0 || !champ.wr.is_finite() {
        return None;
    }
    let base = champion_rating(champ, cfg).delta * 100.0;
    let mut result = Recommendation { base, ..Default::default() };
    let mut seen = HashSet::new();
    let team: Vec<_> = teammates
        .iter()
        .filter(|id| **id != candidate && seen.insert(**id))
        .filter_map(|id| meta.champs.get(&id.to_string()).map(|c| (*id, c)))
        .collect();
    let mut lifts = 0.0;
    for (id, ally) in &team {
        // Each pairing counts once; use the larger available sample if both directions exist.
        let pair = champ
            .pairs
            .iter()
            .filter(|p| p.id == *id)
            .chain(ally.pairs.iter().filter(|p| p.id == candidate))
            .filter(|p| p.g >= meta.min_games_per_pair.max(100.0) && p.lift.is_finite())
            .max_by(|a, b| a.g.total_cmp(&b.g));
        if let Some(pair) = pair {
            lifts += pair.lift.clamp(-0.05, 0.05);
            // most pairings are close to neutral: only name the ones that matter
            if pair.lift.abs() >= 0.005 {
                let word = if pair.lift > 0.0 { "Strong" } else { "Weak" };
                result.reasons.push(format!("{word} with {} ({:+.1}%, {} games)", ally.name_en, pair.lift * 100.0, pair.g as u64));
            }
        }
    }
    if !team.is_empty() {
        let size = (team.len() + 1) as f64;
        // The model averages champion strength over the team and pair lift over every pair, in log
        // odds (4 per unit of win rate near 50%). Rescale both to this champion's own points.
        result.synergy = meta.team_score.pair_logit_weight * lifts * 50.0 / (size - 1.0);
        let mut ids: Vec<u32> = team.iter().map(|(id, _)| *id).collect();
        let before = shape(meta, &ids);
        ids.push(candidate);
        let after = shape(meta, &ids);
        result.composition = meta.team_score.composition_logit_weight * after.score * 25.0 * size;
        for key in before.lacks.iter().filter(|key| !after.lacks.contains(key)) {
            let label = match *key {
                "front" => "frontline",
                "wave" => "wave clear",
                "cc" => "crowd control",
                other => other,
            };
            result.reasons.push(format!("Adds needed {label}"));
        }
        let off = |share: f64| (share - 0.45).abs();
        if off(before.ad_share) - off(after.ad_share) > 0.05 {
            result.reasons.push("Balances physical and magic damage".into());
        }
    }
    result.score = result.base + result.synergy + result.composition;
    if team.is_empty() {
        result.reasons.push("Waiting for teammates; using champion strength".into());
    } else if result.reasons.is_empty() {
        result.reasons.push("No reliable pairing or role advantage in the available data".into());
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn team_fit_can_change_bench_order_and_duplicate_allies_do_not_inflate_it() {
        let meta: Meta = serde_json::from_value(json!({"champs": {
            "1":{"name_en":"Ally","g":10000,"wr":0.5},
            "2":{"g":10000,"wr":0.51,"pairs":[{"id":1,"g":600,"lift":0.025}]},
            "3":{"g":10000,"wr":0.52}}, "min_games_per_pair":15}))
        .unwrap();
        let cfg = Config::default();
        let a = recommend(&meta, &cfg, 2, &[1]).unwrap();
        let b = recommend(&meta, &cfg, 3, &[1]).unwrap();
        assert!(a.score > b.score);
        assert_eq!(a.score, recommend(&meta, &cfg, 2, &[1, 1, 2, 999]).unwrap().score);
        assert_eq!(recommend(&meta, &cfg, 2, &[]).unwrap().synergy, 0.0);
    }
    #[test]
    fn team_shape_uses_the_trained_tables_and_skips_what_is_missing() {
        let meta: Meta = serde_json::from_value(json!({"champs": {
            "1":{"g":10000,"wr":0.5,"tags":["Mage"],"comp":{"front":0,"magic":2,"phys":0}},
            "2":{"g":10000,"wr":0.5,"tags":["Tank"],"comp":{"front":3,"magic":1,"phys":3},"pairs":[{"id":1,"g":2,"lift":0.9}]},
            "3":{"g":10000,"wr":0.5}},
            "recommendation_composition":{"clamp":0.05,"lack_thresholds":{"front":2},"table_weights":{"ad_front":0.5,"all_lacks":0.2},
                "tables":{"ad_front":{"2+ front|45-55% AD":0.02,"0 front|<35% AD":-0.04},"all_lacks":{"0":0.01,"2+":-0.03}}}}))
        .unwrap();
        let cfg = Config::default();
        // tank + mage projects to 2+ fronts, half physical, nothing lacking; two players count a quarter
        let tank = recommend(&meta, &cfg, 2, &[1]).unwrap();
        let expected = (0.5 * 0.02 + 0.2 * 0.01) / 4.0 * 0.75 * 25.0 * 2.0;
        assert!((tank.composition - expected).abs() < 1e-9, "{}", tank.composition);
        assert_eq!(tank.synergy, 0.0); // two games is no sample
        assert!(tank.reasons.iter().any(|r| r == "Adds needed frontline"));
        assert!(tank.reasons.iter().any(|r| r.starts_with("Balances")));
        let unknown = recommend(&meta, &cfg, 3, &[1]).unwrap();
        assert!(unknown.composition < 0.0 && unknown.composition < tank.composition);
        assert!(recommend(&meta, &cfg, 999, &[1]).is_none());
        // no tables (an older download): strength and pairings only
        let bare: Meta = serde_json::from_value(json!({"champs":{"1":{"g":10,"wr":0.5},"2":{"g":10,"wr":0.5}}})).unwrap();
        assert_eq!(recommend(&bare, &cfg, 2, &[1]).unwrap().composition, 0.0);
    }
}

#[cfg(test)]
mod schema_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn patch_comparison_reads_real_field_names_and_preserves_empty_categories() {
        let meta: Meta=serde_json::from_value(json!({"patchChanges":{
            "currentPatch":"16.21","baselinePatch":"16.20","currentGames":800000,"baselineGames":700000,
            "heroRisers":[{"id":164,"name_en":"Camille","current_wr":0.4966,"baseline_wr":0.4516,"delta":0.045,"current_games":19963,"baseline_games":11019}],
            "augmentFallers":[{"id":1328,"name_en":"Critical Rhythm","current_wr":0.483,"baseline_wr":0.5031,"delta":-0.0201,"current_games":220866,"baseline_games":223763}]
        }})).unwrap();
        let changes = meta.patch_changes;
        assert_eq!(changes.current_patch, "16.21");
        assert_eq!(changes.baseline_patch, "16.20");
        assert_eq!(changes.hero_risers[0].current_games, 19963.0);
        assert!((changes.hero_risers[0].delta * 100.0 - 4.5).abs() < 1e-9);
        assert!(changes.augment_fallers[0].delta < 0.0);
        assert!(changes.item_risers.is_empty());
        assert!(serde_json::from_value::<Meta>(json!({})).unwrap().patch_changes.hero_risers.is_empty());
    }
}

/// A bounded familiarity adjustment, expressed in the same points as team fit.
/// Shrink champion results toward their global rate with 24 prior games.
pub fn personalize(r: &mut Recommendation, record: crate::history::Summary, global: f64, mastery: Option<u32>) {
    let results = if record.games >= 3 {
        ((record.wins as f64 - global * record.games as f64) / (record.games as f64 + 24.) * 16.).clamp(-3., 3.)
    } else { 0. };
    let comfort = f64::from(mastery.unwrap_or(0).min(10)) * 0.1;
    r.score += results + comfort;
    if record.games > 0 {
        r.reasons.push(format!("Your record {}W / {}L ({results:+.1} pts){}", record.wins, record.games-record.wins,
            if record.games < 3 { " · need 3 games" } else { "" }));
    } else {
        r.reasons.push("No Mayhem games saved for this champion".into());
    }
    if let Some(level) = mastery {
        r.reasons.push(format!("Mastery {level} ({comfort:+.1} pts)"));
    }
}

#[test]
fn personal_scores_are_bounded_and_cold_start_is_neutral() {
    use crate::history::Summary;
    let score = |games,wins,level| {
        let mut r=Recommendation::default();
        personalize(&mut r, Summary{games,wins,..Default::default()}, 0.5, level);
        r.score
    };
    assert_eq!(score(2,2,None),0.);
    assert_eq!(score(0,0,Some(52)),1.);
    assert_eq!(score(100,100,Some(10)),4.);
    assert_eq!(score(100,0,None),-3.);
    assert!(score(3,3,None)<score(9,9,None));
}
