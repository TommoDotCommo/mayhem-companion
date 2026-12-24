//! Local milestones. No other player's identity or match identifiers are exported.
use crate::{
    combos,
    history::{MatchRecord, Summary},
    model::Meta,
};
use std::collections::{BTreeMap, HashMap};

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

/// How long after a game the session is over.
pub const BREAK_MS: u64 = 90 * 60_000;

/// Games are ordered newest first. A gap of 90 minutes after the last game ends a session.
pub fn session(games: &[MatchRecord], now: u64) -> &[MatchRecord] {
    let mut edge = now;
    let mut n = 0;
    for g in games {
        if g.created_ms == 0 || edge.saturating_sub(g.created_ms.saturating_add(g.duration_secs.saturating_mul(1000))) > BREAK_MS {
            break;
        }
        edge = g.created_ms;
        n += 1;
    }
    &games[..n]
}

/// "5 won, 2 lost (71%), 3 wins in a row"; newest match first.
pub fn record(games: &[MatchRecord]) -> String {
    let mut s = Summary::default();
    for g in games {
        s.add(g);
    }
    let Some(first) = games.first() else { return "No games".into() };
    let streak = games.iter().take_while(|g| g.win == first.win).count();
    let row = match streak {
        1 => String::new(),
        n => format!(", {n} {} in a row", if first.win { "wins" } else { "losses" }),
    };
    format!("{} won, {} lost ({:.0}%){row}", s.wins, s.games - s.wins, s.win_rate() * 100.)
}

#[derive(Default)]
pub struct Book {
    pub cards: HashMap<u32, usize>,
    pub pairs: BTreeMap<(u32, u32), usize>,
    pub champions: HashMap<u32, (u64, u64, u64)>,
    pub sets: usize,
}

pub fn book(meta: &Meta, games: &[MatchRecord]) -> Book {
    let mut b = Book::default();
    for (a, c, _) in combos::catalog(meta) {
        b.pairs.insert((a, c), 0);
    }
    for game in games {
        let entry = b.champions.entry(game.champion).or_default();
        entry.0 = entry.0.max(game.damage);
        entry.1 = entry.1.max(game.kills);
        entry.2 = entry.2.max(game.assists);
        let mut ids = game.augments.clone();
        ids.sort_unstable();
        ids.dedup();
        for id in &ids {
            *b.cards.entry(*id).or_default() += 1;
        }
        for ((a, c), count) in b.pairs.iter_mut() {
            *count += usize::from(ids.contains(a) && ids.contains(c));
        }
        if game.goal.len() >= 2 && game.goal.iter().all(|id| ids.contains(id)) {
            b.sets += 1;
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_distinct_pairs_and_respects_session_breaks() {
        let mut m = Meta::default();
        for (i, n) in [(1, "Ethereal Weapon"), (2, "Firebrand"), (3, "Mystic Punch")] {
            m.augs.entry(i.to_string()).or_default().name_en = n.into();
        }
        let g:MatchRecord=serde_json::from_value(serde_json::json!({"game_id":1,"champion":1,"patch":"a","created_ms":9000000,"duration_secs":600,"win":true,"kills":4,"deaths":2,"assists":12,"damage":30400,"items":[],"augments":[1,2,2,3],"goal":[1,2]})).unwrap();
        let mut old = g.clone();
        old.created_ms = 1;
        let games = [g, old];
        let b = book(&m, &games);
        assert_eq!((b.cards[&2], b.pairs[&(1, 2)], b.sets), (2, 2, 2));
        assert_eq!(session(&games, 10000000).len(), 1);
        assert!(session(&games, 19000000).is_empty());
        let p = crate::config::Plan { name: "Build".into(), augments: vec![1, 2], ..Default::default() };
        assert_eq!(crate::config::Plan::decode(&p.code(), &m).unwrap(), p);
        assert!(crate::config::Plan::decode(&crate::config::Plan { augments: vec![1, 1], ..p }.code(), &m).is_err());
    }
}
