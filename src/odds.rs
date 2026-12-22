//! Chance of being offered a set of augments, following the game's rules: one rarity per screen,
//! three cards, one reroll per card, and a card that has been shown never comes back.
use std::collections::{HashMap, HashSet};

/// Rarity odds published by ARAMKit. Every array is in `RARITIES` order: prismatic, gold, silver.
#[derive(Clone, Debug, PartialEq)]
pub struct Published {
    pub patch: String,
    pub first: [f64; 3],
    /// [round - 2][rarity of the round before][rarity]
    pub next: [[[f64; 3]; 3]; 3],
}

impl Default for Published {
    /// Patch 16.24, for when the page can't be read.
    fn default() -> Self {
        Self {
            patch: "16.24".into(),
            first: [0.278, 0.607, 0.115],
            next: [
                [[0.186, 0.488, 0.326], [0.263, 0.403, 0.334], [0.402, 0.570, 0.027]],
                [[0.167, 0.481, 0.352], [0.280, 0.437, 0.284], [0.306, 0.423, 0.271]],
                [[0.180, 0.473, 0.347], [0.262, 0.470, 0.268], [0.285, 0.400, 0.315]],
            ],
        }
        .normalised()
    }
}

impl Published {
    fn normalised(mut self) -> Self {
        for row in std::iter::once(&mut self.first).chain(self.next.iter_mut().flatten()) {
            let sum: f64 = row.iter().sum();
            row.iter_mut().for_each(|v| *v /= sum);
        }
        self
    }

    /// Read ARAMKit's augment-rarity page. None if anything about it looks different.
    pub fn parse(html: &str) -> Option<Self> {
        let patch = html.split_once("Game version: v")?.1.split('"').next()?.to_string();
        if patch.is_empty() || patch.len() > 8 || !patch.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return None;
        }
        let percent = |s: &str| s.split_once('%')?.0.trim().parse::<f64>().ok();
        let complete = |row: &[f64; 3]| (98.0..=102.0).contains(&row.iter().sum()) && row.iter().all(|v| *v >= 0.);
        let label = html.split_once("aria-label=\"Stage 1")?.1.split('"').next()?;
        let mut first = [0.; 3];
        for (slot, name) in first.iter_mut().zip(["Prismatic ", "Gold ", "Silver "]) {
            *slot = percent(label.split_once(name)?.1)?;
        }
        let mut next = [[[0.; 3]; 3]; 3];
        let mut tables = html.split("<table class=\"augment-rarity-matrix\"").skip(1);
        for table in &mut next {
            let body = tables.next()?.split_once("</table>")?.0.split_once("<tbody>")?.1;
            let rows: Vec<_> = body.split("<th scope=\"row\"").skip(1).collect();
            for (row, name) in table.iter_mut().zip(["prismatic", "gold", "silver"]) {
                let text = rows.iter().find(|r| r.starts_with(&format!(" data-rarity=\"{name}\"")))?;
                for (cell, name) in row.iter_mut().zip(["prismatic", "gold", "silver"]) {
                    *cell = percent(text.split_once(&format!("<td data-rarity=\"{name}\""))?.1.split_once("<span>")?.1)?;
                }
            }
        }
        (complete(&first) && next.iter().flatten().all(complete)).then(|| Self { patch, first, next }.normalised())
    }

    /// Condition the chain on rounds whose rarity is already known.
    fn conditioned(&self, known: &[Option<usize>; 4], rounds: usize) -> Option<([f64; 3], [[[f64; 3]; 3]; 3])> {
        let allowed = |round: usize, i: usize| round >= rounds || known[round].is_none_or(|k| k == i);
        let mut ahead = [1.; 3];
        let mut next = self.next;
        for r in (1..4).rev() {
            let mut before = [0.; 3];
            for from in 0..3 {
                for to in 0..3 {
                    next[r - 1][from][to] *= if allowed(r, to) { ahead[to] } else { 0. };
                }
                before[from] = next[r - 1][from].iter().sum();
                if before[from] > 0. {
                    next[r - 1][from].iter_mut().for_each(|v| *v /= before[from]);
                }
            }
            ahead = before;
        }
        let mut first = self.first;
        for i in 0..3 {
            first[i] *= if allowed(0, i) { ahead[i] } else { 0. };
        }
        let sum: f64 = first.iter().sum();
        (sum > 0.).then(|| (first.map(|v| v / sum), next))
    }
}

pub struct Scenario {
    pub rounds: usize,
    /// Rerolls spent looking for a target, per round (each of the three cards has one).
    pub rolls: [u8; 4],
    /// Rarities already seen, as an index into `RARITIES`.
    pub known: [Option<usize>; 4],
    pub excluded: HashSet<u32>,
    pub query: String,
}

impl Default for Scenario {
    fn default() -> Self {
        Self { rounds: 4, rolls: [3; 4], known: [None; 4], excluded: HashSet::new(), query: String::new() }
    }
}

#[derive(Default, Debug)]
pub struct ResultRow {
    pub any: f64,
    pub all: f64,
    /// Chance this round is each rarity.
    pub rarity: [f64; 3],
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct State {
    rarity: usize,
    /// Cards and targets that haven't been shown yet.
    cards: [usize; 3],
    targets: [usize; 3],
    got: usize,
}

impl Scenario {
    pub fn project(&self, odds: &Published, pool: [usize; 3], goals: [usize; 3], rerolls: bool) -> Option<Vec<ResultRow>> {
        let wanted: usize = goals.iter().sum();
        if wanted == 0 || (0..3).any(|i| goals[i] > pool[i]) {
            return None;
        }
        let (first, next) = odds.conditioned(&self.known, self.rounds)?;
        let mut states = HashMap::from([(State { rarity: 0, cards: pool, targets: goals, got: 0 }, 1.)]);
        let mut rows = Vec::new();
        for r in 0..self.rounds.min(4) {
            let mut after: HashMap<State, f64> = HashMap::new();
            let mut row = ResultRow::default();
            for (state, mass) in states {
                for i in 0..3 {
                    let mass = mass * if r == 0 { first[i] } else { next[r - 1][state.rarity][i] };
                    if mass == 0. {
                        continue;
                    }
                    if pool[i] == 0 {
                        return None;
                    }
                    row.rarity[i] += mass;
                    let mut add = |shown: usize, hits: usize, p: f64| {
                        if p > 0. {
                            let mut s = State { rarity: i, ..state };
                            s.cards[i] -= shown;
                            // one is taken; any other target on the screen is gone for good
                            s.targets[i] -= hits;
                            s.got += usize::from(hits > 0);
                            *after.entry(s).or_insert(0.) += mass * p;
                        }
                    };
                    let (cards, targets) = (state.cards[i], state.targets[i]);
                    if targets == 0 || cards == 0 {
                        add(0, 0, 1.);
                        continue;
                    }
                    let shown = cards.min(3);
                    for hits in 1..=targets.min(shown) {
                        add(shown, hits, exactly(cards, targets, shown, hits));
                    }
                    let mut miss = exactly(cards, targets, shown, 0);
                    let mut shown = shown;
                    // reroll one card at a time and stop at the first target
                    for _ in 0..if rerolls { self.rolls[r].min(3) } else { 0 } {
                        if shown == cards {
                            break;
                        }
                        let hit = targets as f64 / (cards - shown) as f64;
                        shown += 1;
                        add(shown, 1, miss * hit);
                        miss *= 1. - hit;
                    }
                    add(shown, 0, miss);
                }
            }
            states = after;
            let total = |f: &dyn Fn(&State) -> bool| states.iter().filter(|(s, _)| f(s)).map(|(_, p)| p).fold(0., |a, p| a + p);
            row.any = total(&|s| s.got > 0);
            row.all = total(&|s| s.got == wanted);
            rows.push(row);
        }
        Some(rows)
    }
}

/// Hypergeometric: exactly `hits` targets among `shown` of `cards`.
fn exactly(cards: usize, targets: usize, shown: usize, hits: usize) -> f64 {
    let choose = |n: usize, k: usize| if k > n { 0. } else { (0..k).fold(1., |p, i| p * (n - i) as f64 / (i + 1) as f64) };
    choose(targets, hits) * choose(cards - targets, shown - hits) / choose(cards, shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn only(rarity: usize) -> Published {
        let mut row = [0.; 3];
        row[rarity] = 1.;
        Published { patch: String::new(), first: row, next: [[row; 3]; 3] }
    }

    #[test]
    fn shown_cards_never_come_back() {
        let odds = only(0);
        let s = Scenario::default();
        // ten cards, three a round without rerolls: 3/10, 6/10, 9/10, then the last one
        let p = s.project(&odds, [10, 0, 0], [1, 0, 0], false).unwrap();
        for (row, want) in p.iter().zip([0.3, 0.6, 0.9, 1.]) {
            assert!((row.all - want).abs() < 1e-9, "{row:?}");
        }
        // three rerolls show six cards
        let p = s.project(&odds, [10, 0, 0], [1, 0, 0], true).unwrap();
        assert!((p[0].all - 0.6).abs() < 1e-9 && (p[1].all - 1.).abs() < 1e-9);
        // only three rerolls exist, however many are entered
        let greedy = Scenario { rolls: [9; 4], ..Default::default() };
        assert!((greedy.project(&odds, [10, 0, 0], [1, 0, 0], true).unwrap()[0].all - 0.6).abs() < 1e-9);
    }

    #[test]
    fn two_targets_on_one_screen_cost_you_one() {
        let odds = only(0);
        let p = Scenario::default().project(&odds, [3, 0, 0], [2, 0, 0], false).unwrap();
        assert_eq!((p[0].any, p[0].all), (1., 0.));
        // four cards, two targets: the set needs exactly one of them on the first screen
        let s = Scenario { rounds: 2, ..Default::default() };
        let p = s.project(&odds, [4, 0, 0], [2, 0, 0], false).unwrap();
        assert!((p[1].all - 0.5).abs() < 1e-9);
        assert!(s.project(&odds, [1, 0, 0], [2, 0, 0], true).is_none());
        assert!(s.project(&odds, [0, 5, 0], [0, 1, 0], true).is_none());
    }

    #[test]
    fn rarities_follow_the_published_chain() {
        let odds = Published::default();
        let s = Scenario::default();
        let p = s.project(&odds, [72, 92, 71], [1, 0, 0], true).unwrap();
        assert!((p[0].rarity[1] - 0.607).abs() < 1e-3);
        for row in &p {
            assert!((row.rarity.iter().sum::<f64>() - 1.).abs() < 1e-9);
            assert!(row.all <= row.any + 1e-12);
        }
        // silver twice in a row at the start is all but ruled out
        let s = Scenario { known: [Some(2), None, None, None], ..Default::default() };
        let p = s.project(&odds, [72, 92, 71], [1, 0, 0], true).unwrap();
        assert_eq!(p[0].rarity, [0., 0., 1.]);
        assert!(p[1].rarity[2] < 0.03);
        // knowing round 2 was silver says round 1 almost certainly wasn't
        let s = Scenario { known: [None, Some(2), None, None], ..Default::default() };
        let p = s.project(&odds, [72, 92, 71], [1, 0, 0], true).unwrap();
        assert!(p[0].rarity[2] < 0.02 && (p[1].rarity[2] - 1.).abs() < 1e-9);
        // a rarity set for a round that isn't being modelled is ignored
        let s = Scenario { rounds: 1, known: [None, Some(2), None, None], ..Default::default() };
        assert!((s.project(&odds, [72, 92, 71], [1, 0, 0], true).unwrap()[0].rarity[2] - 0.115).abs() < 1e-3);
    }

    #[test]
    fn page_is_read_in_our_order_and_changes_are_refused() {
        let cell = |r: &str, v: f64| format!("<td data-rarity=\"{r}\" class=\"\" style=\"--cell-tint:5%;\"><span>{v}%</span></td>");
        let row = |r: &str, v: [f64; 3]| {
            format!("<th scope=\"row\" data-rarity=\"{r}\">x</th>{}{}{}", cell("silver", v[0]), cell("gold", v[1]), cell("prismatic", v[2]))
        };
        let table = format!(
            "<table class=\"augment-rarity-matrix\"><caption>5%</caption><tbody>{}{}{}</tbody></table>",
            row("silver", [2.7, 57.1, 40.2]),
            row("gold", [33.4, 40.3, 26.3]),
            row("prismatic", [32.6, 48.8, 18.6])
        );
        let head = "title=\"Game version: v16.24\" aria-label=\"Stage 1：Silver 11.5%，Gold 60.7%，Prismatic 27.8%\"";
        let p = Published::parse(&format!("{head}{table}{table}{table}")).unwrap();
        assert_eq!(p.patch, "16.24");
        assert!((p.first[0] - 0.278).abs() < 1e-9);
        assert!((p.next[0][2][0] - 0.402).abs() < 1e-9 && (p.next[2][0][2] - 0.326).abs() < 1e-9);
        assert!(Published::parse(&format!("{head}{table}{table}")).is_none());
        assert!(Published::parse(&format!("{head}{table}{table}{table}").replace("33.4%", "3.4%")).is_none());
        assert!(Published::parse("").is_none());
    }
}
