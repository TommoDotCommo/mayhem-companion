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

/// Games are ordered newest first. A gap of 90 minutes after the last game ends a session.
pub fn session(games: &[MatchRecord], now: u64) -> &[MatchRecord] {
    let mut edge = now;
    let mut n = 0;
    for g in games {
        if g.created_ms == 0 || edge.saturating_sub(g.created_ms.saturating_add(g.duration_secs.saturating_mul(1000))) > 5_400_000 {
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

pub fn jackpot(meta: &Meta, picks: &[u32]) -> bool {
    combos::pairs(meta, picks).iter().filter(|p| p.complete).count() >= 2
}

#[derive(Default)]
pub struct Book {
    pub cards: HashMap<u32, usize>,
    pub pairs: BTreeMap<(u32, u32), usize>,
    pub champions: HashMap<u32, (u64, u64, u64)>,
    pub jackpots: usize,
    pub sets: usize,
    pub rare: Vec<(Vec<u32>, usize)>,
}
pub fn book(meta: &Meta, games: &[MatchRecord]) -> Book {
    let mut b = Book::default();
    let mut combos = BTreeMap::new();
    let catalog = crate::combos::catalog(meta);
    for (a, c, _) in &catalog {
        b.pairs.insert((*a, *c), 0);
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
        let mut complete = 0;
        for ((a, c), count) in b.pairs.iter_mut() {
            if ids.contains(a) && ids.contains(c) {
                *count += 1;
                complete += 1;
            }
        }
        if complete >= 2 {
            b.jackpots += 1;
        }
        if game.goal.len() >= 2 && game.goal.iter().all(|id| ids.contains(id)) {
            b.sets += 1;
        }
        if ids.len() >= 3 {
            *combos.entry(ids).or_insert(0) += 1;
        }
    }
    b.rare = combos.into_iter().filter(|(_, n)| *n == 1).collect();
    b
}

pub fn share(title: &str, lines: &[String]) -> Result<std::path::PathBuf, String> {
    let svg = card_svg(title, lines);
    let dir = crate::config::data_dir().join("cards");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("mayhem-{}.svg", now_ms()));
    std::fs::write(&path, svg).map_err(|e| e.to_string())?;
    Ok(path)
}

fn card_svg(title: &str, lines: &[String]) -> String {
    let safe = |s: &str| {
        s.chars().filter(|c| !c.is_control()).take(64).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    };
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="600">
<defs><linearGradient id="night" x2="1" y2="1"><stop stop-color="#1a2545"/><stop offset="1" stop-color="#0a0e1b"/></linearGradient></defs>
<rect width="1080" height="600" rx="36" fill="url(#night)"/><path d="M856 0L1080 214V0" fill="#292052"/><path d="M950 50l35 52-35 52-35-52z" fill="#65f3ff"/>
<g font-family="Segoe UI, sans-serif" fill="#edf3ff"><text x="64" y="83" fill="#62eaff" font-weight="700" font-size="25" letter-spacing="5">MAYHEM COMPANION</text>
<text x="60" y="177" font-size="54" font-weight="800">{}</text><path stroke="#ff60a4" stroke-width="6" d="M64 216h145"/>"##,
        safe(title)
    );
    for (i, l) in lines.iter().take(6).enumerate() {
        svg += &format!(r#"<text x="64" y="{}" font-size="26">{}</text>"#, 277 + 48 * i, safe(l));
    }
    svg += "</g></svg>";
    svg
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escapes_card_text() {
        let svg = card_svg("A&B", &["<script>test</script>".into()]);
        assert!(svg.contains("A&amp;B") && svg.contains("&lt;script&gt;") && !svg.contains("<script>"));
    }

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
        assert_eq!((b.cards[&2], b.jackpots, b.sets), (2, 2, 2));
        assert_eq!(session(&games, 10000000).len(), 1);
        assert!(session(&games, 19000000).is_empty());
        assert!(!jackpot(&m, &[1, 1, 2]));
        let p = crate::config::Plan { name: "Build".into(), augments: vec![1, 2], ..Default::default() };
        assert_eq!(crate::config::Plan::decode(&p.code(), &m).unwrap(), p);
        assert!(crate::config::Plan::decode(&crate::config::Plan { augments: vec![1, 1], ..p }.code(), &m).is_err());
    }
}
