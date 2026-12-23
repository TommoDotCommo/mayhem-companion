//! What to say out loud, and when. Everything here is about the next few seconds: a card to take,
//! a relic coming up, a moment to push. Anything that can wait stays on screen.
use crate::board::Call;
use crate::draft::{self, Verdict};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// What the player wants to hear.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Topics {
    pub cards: bool,
    pub calls: bool,
    pub relics: bool,
    pub inhibitors: bool,
    pub buys: bool,
}
impl Default for Topics {
    fn default() -> Self {
        Topics { cards: true, calls: true, relics: true, inhibitors: true, buys: true }
    }
}

/// The game right now.
#[derive(Clone, Debug, Default)]
pub struct Moment<'a> {
    /// The offer on screen, left to right.
    pub cards: Vec<(u32, &'a str, Option<&'a Verdict>)>,
    pub call: Option<&'a Call>,
    /// Seconds until each relic is up (scoreboard order), if that's known well enough.
    pub relics: [Option<f64>; 4],
    pub blue: Option<bool>,
    /// Yours or theirs, and seconds until it's back.
    pub inhibitors: &'a [(bool, u32)],
    pub dead: bool,
    /// The next item, once you have the gold for it.
    pub buy: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    /// Replaces whatever is being said: it was about something that has changed.
    pub now: bool,
}

#[derive(Default)]
pub struct Caller {
    /// The card advice last given, and the advice waiting to settle.
    offer: String,
    waiting: Option<(String, f64)>,
    said: HashMap<String, f64>,
    /// This death's shopping has been mentioned.
    dead: bool,
}

/// Card verdicts change while the screen is still being read, so wait this long for them to settle.
const SETTLE: f64 = 0.6;
const RELIC_NOTICE: f64 = 10.;
const INHIBITOR_NOTICE: u32 = 20;

impl Caller {
    /// `t` is any clock in seconds that only moves forward.
    pub fn next(&mut self, t: f64, m: &Moment, want: &Topics) -> Vec<Line> {
        let mut out = vec![];
        let offer = card_line(&m.cards).unwrap_or_default();
        if offer.is_empty() || offer == self.offer {
            self.waiting = None;
            if m.cards.is_empty() {
                self.offer.clear();
            }
        } else {
            match &self.waiting {
                Some((text, since)) if *text == offer => {
                    if t - since >= SETTLE {
                        out.extend(want.cards.then(|| Line { text: offer.clone(), now: true }));
                        self.offer = offer;
                        self.waiting = None;
                    }
                }
                _ => self.waiting = Some((offer, t)),
            }
        }
        if !m.dead {
            self.dead = false;
        }
        if !m.cards.is_empty() {
            return out; // while you're choosing, nothing else matters; what still holds is said after
        }
        // `ongoing`: counts from the last time it was so, not from when it was said
        let mut due = |key: &str, every: f64, ongoing: bool| {
            let due = self.said.get(key).map_or(true, |at| t - at >= every);
            if due || ongoing {
                self.said.insert(key.into(), t);
            }
            due
        };
        let mut say = |on: bool, text: String| out.extend(on.then_some(Line { text, now: false }));
        if let Some(c) = m.call {
            // one lead is one call, however long it lasts and though it flickers as people die and come back
            if due(if c.push { "push" } else { "back" }, 12., true) {
                say(want.calls, call_line(c));
            }
        }
        let near: Vec<usize> = (0..4).filter(|i| m.relics[*i].is_some_and(|s| s > 4. && s <= RELIC_NOTICE)).collect();
        let near: Vec<usize> = near.into_iter().filter(|i| due(&format!("relic {i}"), 30., false)).collect();
        let first = near.iter().filter_map(|i| m.relics[*i]).fold(RELIC_NOTICE, f64::min);
        if let Some(what) = relic_names(&near, m.blue) {
            say(want.relics, format!("{what} {}.", if first > 8. { "in ten seconds" } else { "coming up" }));
        }
        for (ours, left) in m.inhibitors.iter().filter(|i| i.1 > 5 && i.1 <= INHIBITOR_NOTICE) {
            let whose = if *ours { "Your" } else { "Their" };
            if due(&format!("inhibitor {ours}"), 60., false) {
                say(want.inhibitors, format!("{whose} inhibitor is back in {left} seconds."));
            }
        }
        if let Some(item) = m.buy.filter(|_| m.dead && !self.dead) {
            self.dead = true;
            say(want.buys, format!("You can buy {item}."));
        }
        out
    }
}

fn places(n: usize) -> &'static [&'static str] {
    match n {
        2 => &["left", "right"],
        3 => &["left", "middle", "right"],
        _ => &["first", "second", "third", "fourth"],
    }
}

/// The advice for an offer in one breath, by name and place.
fn card_line(cards: &[(u32, &str, Option<&Verdict>)]) -> Option<String> {
    let place = places(cards.len());
    let with = |call: draft::Call| -> Vec<usize> {
        (0..cards.len().min(4)).filter(|i| cards[*i].2.is_some_and(|v| v.call == call)).collect()
    };
    let at = |i: usize| format!("{}, {}", cards[i].1, if cards.len() > 3 { place[i].to_string() } else { format!("on the {}", place[i]) });
    let at = |i: usize| if place[i] == "middle" { format!("{}, in the middle", cards[i].1) } else { at(i) };
    let rerolls = with(draft::Call::Reroll);
    if let Some(&i) = with(draft::Call::Take).first() {
        return Some(format!("Take {}.", at(i)));
    }
    if let Some(&i) = with(draft::Call::Keep).first() {
        let others = match rerolls[..] {
            [r] => format!("Reroll the {} one", place[r]),
            _ => "Reroll the others".into(),
        };
        return Some(format!("Keep {}. {others}.", at(i)));
    }
    match rerolls[..] {
        [] => {}
        [r] => return Some(format!("Reroll {}.", at(r))),
        _ if rerolls.len() == cards.len() => return Some("Reroll all of them.".into()),
        _ => return Some(format!("Reroll the {} ones.", rerolls.iter().map(|r| place[*r]).collect::<Vec<_>>().join(" and "))),
    }
    match with(draft::Call::Close)[..] {
        [] => None,
        [a, b] => Some(format!("Close call between {} and {}.", cards[a].1, cards[b].1)),
        _ => Some("Close call. Take what you like.".into()),
    }
}

fn call_line(c: &Call) -> String {
    let n = ["", "One", "Two", "Three", "Four", "Five"][c.down.min(5) as usize];
    match (&c.target, c.push) {
        (Some(target), _) => format!("Push. {n} enemies down. The {target} {} next.", if target.ends_with('s') { "are" } else { "is" }),
        (None, true) => format!("Push. {n} enemies down."),
        (None, false) if c.down == 4 => "Back off. You're the last one alive.".into(),
        (None, false) => format!("Back off. {n} of your team are down."),
    }
}

/// Relics by where they are for you. Scoreboard order: blue inner, blue outer, red outer, red inner.
fn relic_names(soon: &[usize], blue: Option<bool>) -> Option<String> {
    let name = |i: usize| {
        let place = if i == 1 || i == 2 { "outer" } else { "inner" };
        match blue {
            Some(b) => format!("{} {place} relic", if (i < 2) == b { "Your" } else { "Enemy" }),
            None => format!("{} {place} relic", if i < 2 { "Blue" } else { "Red" }),
        }
    };
    Some(match soon {
        [] => return None,
        [i] => name(*i),
        [1, 2] => "Both outer relics".into(),
        [0, 1] | [2, 3] if blue.is_some() => format!("{} relics", if (soon[0] == 0) == (blue == Some(true)) { "Both your" } else { "Both enemy" }),
        _ => format!("{} relics", ["", "", "Two", "Three", "All four"][soon.len()]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draft::Call as V;

    fn verdict(call: V) -> Verdict {
        Verdict { call, why: String::new(), sure: 2 }
    }
    fn heard(c: &mut Caller, t: f64, m: &Moment) -> Vec<String> {
        c.next(t, m, &Topics::default()).into_iter().map(|l| l.text).collect()
    }

    #[test]
    fn card_advice_waits_until_it_settles_and_is_given_once() {
        let v: Vec<_> = [V::Keep, V::Reroll, V::Reroll, V::Take, V::Skip, V::Skip].map(verdict).into();
        let first = Moment { cards: vec![(1, "Typhoon", Some(&v[0])), (2, "Goliath", Some(&v[1])), (3, "Marksmage", Some(&v[2]))], ..Default::default() };
        let mut c = Caller::default();
        assert!(heard(&mut c, 0., &first).is_empty(), "still reading");
        assert_eq!(heard(&mut c, 0.7, &first), ["Keep Typhoon, on the left. Reroll the others."]);
        assert!(heard(&mut c, 5., &first).is_empty(), "said it already");
        let second = Moment { cards: vec![(1, "Typhoon", Some(&v[4])), (9, "Earthwake", Some(&v[3])), (8, "Vulnerability", Some(&v[5]))], ..Default::default() };
        assert!(heard(&mut c, 6., &second).is_empty());
        let line = c.next(6.7, &second, &Topics::default());
        assert_eq!(line, [Line { text: "Take Earthwake, in the middle.".into(), now: true }]);
        // the next offer may well get the same advice
        assert!(heard(&mut c, 8., &Moment::default()).is_empty());
        assert!(heard(&mut c, 60., &second).is_empty());
        assert_eq!(heard(&mut c, 61., &second).len(), 1);
    }

    #[test]
    fn every_kind_of_offer_has_words() {
        let say = |calls: &[V]| {
            let v: Vec<_> = calls.iter().map(|c| verdict(*c)).collect();
            card_line(&v.iter().zip(["A", "B", "C", "D"]).map(|(v, n)| (0, n, Some(v))).collect::<Vec<_>>())
        };
        assert_eq!(say(&[V::Reroll; 3]).unwrap(), "Reroll all of them.");
        assert_eq!(say(&[V::Reroll, V::Skip, V::Skip]).unwrap(), "Reroll A, on the left.");
        assert_eq!(say(&[V::Skip, V::Keep, V::Reroll]).unwrap(), "Keep B, in the middle. Reroll the right one.");
        assert_eq!(say(&[V::Close, V::Close, V::Skip]).unwrap(), "Close call between A and B.");
        assert_eq!(say(&[V::Close, V::Close, V::Close]).unwrap(), "Close call. Take what you like.");
        assert_eq!(say(&[V::Skip, V::Take, V::Skip, V::Skip]).unwrap(), "Take B, second.");
        assert!(card_line(&[(1, "Armor Shard", None), (2, "Health Shard", None)]).is_none(), "shards get no advice");
    }

    #[test]
    fn one_lead_is_one_call_and_choosing_comes_first() {
        let push = Call { push: true, down: 3, back: 14, target: Some("inhibitor turret".into()) };
        let back = Call { push: false, down: 4, back: 9, target: None };
        let mut c = Caller::default();
        let m = Moment { call: Some(&push), ..Default::default() };
        assert_eq!(heard(&mut c, 0., &m), ["Push. Three enemies down. The inhibitor turret is next."]);
        let ending = Call { target: Some("Nexus turrets".into()), ..push.clone() };
        assert_eq!(call_line(&ending), "Push. Three enemies down. The Nexus turrets are next.");
        assert!(heard(&mut c, 1., &Moment::default()).is_empty());
        assert!(heard(&mut c, 3., &m).is_empty());
        assert_eq!(heard(&mut c, 4., &Moment { call: Some(&back), ..Default::default() }), ["Back off. You're the last one alive."]);
        // a long lead isn't a new one
        let mut long = Caller::default();
        assert_eq!((0..60).map(|t| heard(&mut long, t as f64, &m).len()).sum::<usize>(), 1);
        assert_eq!(heard(&mut long, 80., &m).len(), 1);
        let v = verdict(V::Take);
        let choosing = Moment { cards: vec![(1, "Typhoon", Some(&v)), (2, "Goliath", None)], call: Some(&push), ..Default::default() };
        assert!(heard(&mut c, 40., &choosing).is_empty());
        assert_eq!(heard(&mut c, 41., &choosing), ["Take Typhoon, on the left."]);
        assert_eq!(heard(&mut c, 43., &m).len(), 1, "still true once the card is taken");
    }

    #[test]
    fn relics_that_come_up_together_are_one_line() {
        let mut c = Caller::default();
        let at = |relics, blue| Moment { relics, blue, ..Default::default() };
        assert!(heard(&mut c, 0., &at([Some(50.), Some(12.), Some(12.), None], Some(true))).is_empty());
        assert_eq!(heard(&mut c, 2., &at([Some(48.), Some(10.), Some(9.6), None], Some(true))), ["Both outer relics in ten seconds."]);
        assert!(heard(&mut c, 3., &at([Some(47.), Some(9.), Some(8.6), None], Some(true))).is_empty());
        assert_eq!(heard(&mut c, 40., &at([Some(10.), None, None, None], Some(false))), ["Enemy inner relic in ten seconds."]);
        assert_eq!(heard(&mut c, 90., &at([Some(9.8), Some(9.8), None, None], Some(true))), ["Both your relics in ten seconds."]);
        assert_eq!(heard(&mut c, 200., &at([None, None, Some(9.), None], None)), ["Red outer relic in ten seconds."]);
        // a few seconds apart: a line each, in either order
        for (a, b) in [(2, 3), (3, 2)] {
            let mut c = Caller::default();
            let mut said = vec![];
            for t in 0..12 {
                let mut relics = [None; 4];
                (relics[a], relics[b]) = (Some(10. - t as f64), Some(14. - t as f64));
                said.extend(heard(&mut c, t as f64, &at(relics, None)));
            }
            assert_eq!(said.len(), 2, "{said:?}");
            assert!(said.iter().all(|s| s.starts_with("Red ") && s.ends_with("relic in ten seconds.")), "{said:?}");
        }
        assert_eq!(heard(&mut c, 300., &at([Some(6.), None, None, None], Some(true))), ["Your inner relic coming up."]);
    }

    #[test]
    fn inhibitors_and_buys_are_said_once_and_topics_can_be_turned_off() {
        let mut c = Caller::default();
        let m = Moment { inhibitors: &[(false, 20), (true, 200)], ..Default::default() };
        assert_eq!(heard(&mut c, 0., &m), ["Their inhibitor is back in 20 seconds."]);
        assert!(heard(&mut c, 1., &Moment { inhibitors: &[(false, 19)], ..Default::default() }).is_empty());
        let dead = Moment { dead: true, buy: Some("Infinity Edge"), ..Default::default() };
        assert_eq!(heard(&mut c, 10., &dead), ["You can buy Infinity Edge."]);
        assert!(heard(&mut c, 30., &dead).is_empty(), "once per death");
        heard(&mut c, 31., &Moment::default());
        assert_eq!(heard(&mut c, 60., &dead).len(), 1);
        // dead with an offer open: said once the card is taken
        let v = verdict(V::Take);
        let mut c = Caller::default();
        let choosing = Moment { cards: vec![(1, "Typhoon", Some(&v))], ..dead.clone() };
        assert!(heard(&mut c, 0., &choosing).is_empty());
        assert_eq!(heard(&mut c, 3., &dead), ["You can buy Infinity Edge."]);
        let off = Topics { buys: false, ..Default::default() };
        assert!(Caller::default().next(0., &dead, &off).is_empty());
    }
}
