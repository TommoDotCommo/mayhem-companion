//! Data for the window's tests: enough champions and cards to fill every page, and a few accounts,
//! some of them odd. Names are real where it matters how long they are; every number is invented.
use crate::advisor::Offer;
use crate::builds::{Builds, Source};
use crate::challenges::{Challenge, Snapshot, Title};
use crate::fights::{Fallen, Kill, Log, Mine, Player, Seen};
use crate::history::MatchRecord;
use serde_json::{json, Map, Value};
use std::path::Path;

#[path = "../../../tests/matches/stats.rs"]
#[allow(dead_code)]
mod stats;
use stats::made_up;

/// Sixty matches; one; three hundred, some with things missing or out of range; a file that can't be read.
pub const USUAL: char = 'a';
pub const FIRST: char = 'b';
pub const ODD: char = 'c';
pub const BROKEN: char = 'd';
pub fn account(c: char) -> String {
    c.to_string().repeat(64)
}

const NAMES: &str = "Aatrox,Ahri,Akali,Akshan,Alistar,Anivia,Aphelios,Aurelion Sol,Azir,Bard,Bel'Veth,Blitzcrank,Brand,Braum,Camille,Cassiopeia,Cho'Gath,\
    Corki,Darius,Diana,Dr. Mundo,Draven,Ekko,Elise,Evelynn,Ezreal,Fiddlesticks,Fiora,Fizz,Galio,Gangplank,Gnar,Gragas,Graves,Gwen,Hecarim,Heimerdinger,Hwei,\
    Illaoi,Irelia,Ivern,Jarvan IV,Jax,Jayce,Jhin,K'Sante,Kalista,Karma,Karthus,Kassadin,Katarina,Kayle,Kayn,Kennen,Kha'Zix,Kindred,Kled,Kog'Maw,LeBlanc,Lee Sin,\
    Leona,Lillia,Lissandra,Lucian,Lulu,Malphite,Maokai,Master Yi,Milio,Miss Fortune,Mordekaiser,Morgana,Nami,Nasus,Nautilus,Neeko,Nidalee,Nilah,Nocturne,\
    Nunu & Willump,Olaf,Orianna,Ornn,Pantheon,Poppy,Pyke,Qiyana,Quinn,Rakan,Rammus,Rek'Sai,Rell,Renata Glasc,Renekton,Rengar,Riven,Rumble,Ryze,Samira,Sejuani,\
    Senna,Seraphine,Sett,Shaco,Shen,Shyvana,Singed,Sion,Sivir,Skarner,Smolder,Sona,Soraka,Swain,Sylas,Syndra,Tahm Kench,Taliyah,Talon,Teemo,Thresh,Tristana,\
    Trundle,Tryndamere,Twisted Fate,Twitch,Udyr,Urgot,Varus,Vayne,Veigar,Vel'Koz,Vex,Vi,Viego,Viktor,Vladimir,Volibear,Warwick,Xayah,Xerath,Xin Zhao,Yasuo,\
    Yone,Yorick,Yunara,Yuumi,Zac,Zed,Zeri,Ziggs,Zilean,Zoe,Zyra";
/// Ones that pair up, and the longest there are.
const CARDS: &str = "Mystic Punch,Juiced,Dual Wield,Double Tap,Vulnerability,Infernal Conduit,Pressure Cooker,Critical Rhythm,With Haste,Infinite Recursion,\
    Courage of the Colossus,Cruelty,Slap Around,Soul Eater,Windspeaker's Blessing,Sonic Boom,Enchanting Butterflies,Spirit Bomb,Tank It Or Leave It,\
    Upgrade Sword of Blossoming Dawn,Empowered By The Faithful,Stats on Stats on Stats!,Don't Change the Channel,Upgrade Zhonya's";
const CATS: [&str; 9] = ["ad", "ap", "crit", "amp", "tank", "support", "cd", "gold", "mechanic"];

fn split(list: &'static str) -> impl Iterator<Item = &'static str> {
    list.split(',').map(str::trim)
}

/// Every champion: id and name.
fn champions() -> Vec<(u32, String)> {
    let first = stats::CHAMPIONS.iter().map(|c| (c.0, c.1.to_string()));
    first.chain(split(NAMES).enumerate().map(|(i, n)| (2_001 + i as u32, n.to_string()))).collect()
}
/// Every card: id, rarity and name.
fn cards() -> Vec<(u32, &'static str, String)> {
    const A: [&str; 14] = ["Quiet", "Restless", "Borrowed", "Second", "Glass", "Hollow", "Patient", "Lucky", "Frozen", "Sudden", "Gentle", "Crooked", "Golden", "Last"];
    const B: [&str; 11] = ["Harvest", "Momentum", "Reflection", "Orbit", "Bargain", "Thunder", "Garden", "Appetite", "Signal", "Tempo", "Lantern"];
    let rarity = |i: usize| ["kPrismatic", "kGold", "kSilver"][i % 3];
    let paired = split(CARDS).map(String::from);
    let filler = (0..150).map(|i| format!("{} {}", A[i % 14], B[i % 11]));
    let more = paired.chain(filler).enumerate().map(|(i, n)| (4_001 + i as u32, rarity(i), n));
    stats::CARDS.iter().map(|c| (c.0, c.1, c.2.to_string())).chain(more).collect()
}

fn describe(id: u32) -> String {
    let long = "Dealing damage with an Ability grants you a stack for 8 seconds, up to 30. At 10 stacks your next Attack burns for 4% of the target's max Health over 3 seconds. \
        Takedowns refresh the duration, and any stacks you had carry over to the next life at half strength.";
    match id % 4 {
        0 => long.into(),
        1 => "Gain <scaleAP>40 Ability Power</scaleAP>.<br>Your Ultimate gains <b>30 Ability Haste</b>.".into(),
        2 => "Your Attacks slow by 20% for 1 second.".into(),
        _ => "Explodes when you die, dealing massive true damage. Then do it again.".into(),
    }
}

fn tier_list() -> Value {
    let mut out = stats::files().remove(0).1;
    let all = champions();
    let mut champs = Map::new();
    for (i, (id, name)) in all.iter().enumerate() {
        let comp: Map<_, _> = ["phys", "magic", "front", "damage", "engage", "wave", "poke", "sustain", "cc"]
            .iter()
            .enumerate()
            .map(|(k, key)| (key.to_string(), json!(if k < 2 { 1_500. } else { 2.5 } * made_up(*id, 20 + k as u32))))
            .collect();
        let pairs: Vec<_> = (1..12).map(|k| &all[(i + k * 7) % all.len()].0).map(|p| json!({"id": p, "g": 3_000, "lift": 0.06 * made_up(*id, *p) - 0.03})).collect();
        let tag = ["Mage", "Marksman", "Tank", "Fighter", "Support", "Assassin"][i % 6];
        // one with hardly any games
        let g = if i == 40 { 12. } else { 8_000. + 120_000. * made_up(*id, 9) };
        champs.insert(
            id.to_string(),
            json!({"name_en": name, "alias": name.replace([' ', '\'', '.', '&'], ""), "wr": 0.44 + 0.12 * made_up(*id, 1), "g": g, "tags": [tag], "comp": comp, "pairs": pairs}),
        );
    }
    let augs: Map<_, _> = cards()
        .into_iter()
        .map(|(id, rarity, name)| {
            let cats = [CATS[id as usize % 9], CATS[(id as usize / 9 + 3) % 9], "new"];
            let cats = &cats[..1 + id as usize % 3];
            (id.to_string(), json!({"name_en": name, "rarity": rarity, "wr": 0.44 + 0.12 * made_up(id, 3), "g": 30_000. * made_up(id, 4) + 40., "desc_en": describe(id), "cats": cats}))
        })
        .collect();
    let change = |id: u32, name: &str, up: bool| {
        let d = 0.002 + 0.03 * made_up(id, 6);
        let d = if up { d } else { -d };
        json!({"id": id, "name_en": name, "current_wr": 0.5 + d, "baseline_wr": 0.5, "delta": d, "current_games": 25_000, "baseline_games": 52_000})
    };
    let some = |list: &[(u32, String)], up: bool| {
        let mut rows: Vec<_> = list.iter().map(|(id, n)| change(*id, n, up)).collect();
        rows.sort_by(|a, b| b["delta"].as_f64().unwrap().abs().total_cmp(&a["delta"].as_f64().unwrap().abs())); // as the site does
        rows
    };
    let deck: Vec<_> = cards().into_iter().map(|c| (c.0, c.2)).collect();
    let items: Vec<_> = stats::ITEMS.iter().map(|i| (i.0, i.1.to_string())).collect();
    out["champs"] = champs.into();
    out["augs"] = augs.into();
    let names = ["AD", "AP", "Crit", "Damage amp", "Tank", "Support", "Cooldown", "Gold", "Mechanic"];
    let labels: Map<_, _> = CATS.iter().zip(names).map(|(c, n)| (c.to_string(), json!({"en": n}))).collect();
    out["augCategories"] = json!({"order": CATS, "labels": labels});
    out["patchChanges"] = json!({"currentPatch": "1.1", "baselinePatch": "1.0", "currentGames": 812_345, "baselineGames": 1_640_000,
        "heroRisers": some(&all[..14], true), "heroFallers": some(&all[14..28], false),
        "augmentRisers": some(&deck[..14], true), "augmentFallers": some(&deck[14..28], false),
        "itemRisers": some(&items[..5], true), "itemFallers": some(&items[5..], false)});
    out["recommendation_composition"] = json!({"clamp": 0.05, "table_weights": {"ad_front": 0.55, "all_lacks": 0.15},
        "lack_thresholds": {"wave": 3., "cc": 3., "engage": 2.2, "damage": 5.5, "poke": 2., "sustain": 1.5, "front": 1.8}, "tables": {}});
    out
}

fn champion(id: u32) -> Value {
    let item = |id: u32| {
        let name = stats::ITEMS.iter().find(|i| i.0 == id).map_or("", |i| i.1);
        json!({"id": id, "name_en": name, "g": 4_000, "wr": 0.47 + 0.08 * made_up(id, 5), "pick": 0.05 + 0.5 * made_up(id, 7)})
    };
    let combo = |ids: &[u32]| {
        let n = ids.iter().sum::<u32>();
        let names: Vec<_> = ids.iter().filter_map(|id| stats::ITEMS.iter().find(|i| i.0 == *id)).map(|i| i.1).collect();
        json!({"name_en": names.join(" + "), "g": 40. + 9_000. * made_up(id, n), "wr": 0.45 + 0.1 * made_up(n, id), "lift": 0.08 * made_up(id, n) - 0.04, "pick": 0.4 * made_up(n, 8),
            "items": ids.iter().map(|i| item(*i)).collect::<Vec<_>>()})
    };
    let stat = |card: u32| {
        let gain = 0.14 * made_up(id, card) - 0.07;
        let g = 9_000. * made_up(card, id) + 5.;
        let slot = |n: u32| if made_up(card, id + n) < 0.05 { Value::Null } else { json!({"g": g / 4., "wr": 0.5 + gain + 0.02 * made_up(card, n), "lift": gain}) };
        json!({"id": card, "g": g, "wr": 0.5 + gain, "lift": gain, "slots": [slot(1), slot(2), slot(3), slot(4)]})
    };
    let of = |rarity: &str| cards().iter().filter(|c| c.1 == rarity).map(|c| stat(c.0)).collect::<Vec<_>>();
    let build = stats::BUILD;
    let cluster = |name: &str, core: &[u32], wr: f64| {
        json!({"name_en": name, "core": core.iter().map(|i| item(*i)).collect::<Vec<_>>(), "g": 9_000. * wr, "wr": wr, "pick": wr / 2.,
            "completion": build.map(item), "options": [item(3157), item(3089), item(4645)], "tail": [item(3089), item(3157)], "routeBoot": item(3020)})
    };
    json!({"top": {"kPrismatic": of("kPrismatic"), "kGold": of("kGold"), "kSilver": of("kSilver")},
        "poolAugments": cards().iter().map(|c| stat(c.0)).collect::<Vec<_>>(),
        "spells": {"top": [{"name_en": "Flash + Ghost", "g": 9_000, "wr": 0.51, "pick": 0.6, "items": [{"id": 4, "name_en": "Flash"}, {"id": 6, "name_en": "Ghost"}]}]},
        "items": {"top": [combo(&[6655, 4645]), combo(&[6655, 3089]), combo(&[4645, 3157])], "bot": [combo(&[3157, 3089])]},
        "singleItems": {"top": build.map(|i| combo(&[i])), "bot": [combo(&[3157])], "popularBad": [combo(&[3157]), combo(&[6655])]},
        "boots": {"top": [combo(&[3020])], "bot": []},
        "itemClusters": {"groups": [cluster("AP burst", &[6655, 4645], 0.52), cluster("AD bruiser / Lethality assassin", &[3157, 3089], 0.47), cluster("On-hit", &[4645], 0.5)]}})
}

const LUA: &str = "return { [\"Annie\"] = { [\"id\"] = 1, [\"stats\"] = { [\"aram\"] = { [\"dmg_dealt\"] = 0.95, [\"dmg_taken\"] = 1.05, [\"healing\"] = 0.9, [\"ability_haste\"] = -10 } } },\n}";

fn matches(n: usize, odd: bool) -> Vec<MatchRecord> {
    let (all, deck) = (champions(), cards());
    let now = crate::collection::now_ms();
    (0..n as u32)
        .map(|i| {
            let r = |k: u32| made_up(i + 1, k);
            let below = |k: u32, n: usize| ((r(k) * n as f64) as usize).min(n - 1);
            let champion = all[below(1, 14)].0;
            let mut offers = vec![];
            let mut augments = vec![];
            for round in 1..=4 {
                let rarity = ["kPrismatic", "kGold", "kSilver"][below(10 + round, 3)];
                let of: Vec<_> = deck.iter().filter(|c| c.1 == rarity).collect();
                let at = below(20 + round, of.len() - 6);
                let choices: Vec<_> = (0..3).map(|k| (of[at + k * 2].0, format!("B {}/{}", 1 + below(30 + round + 7 * k as u32, of.len()), of.len()))).collect();
                let took = choices[below(50 + round, 3)].0;
                augments.push(took);
                let rerolled = (0..below(60 + round, 3)).map(|k| of[at + 1 + k * 2].0).collect();
                offers.push(Offer { round, choices, picked: (r(70 + round) > 0.1).then_some(took), rerolled, recorded: Some(took), build: ["ap", "", "on_hit"][i as usize % 3].into() });
            }
            let build: Vec<_> = stats::BUILD.iter().copied().take(2 + below(3, 4)).collect();
            let inventory = (0..=build.len()).map(|k| (60 + 200 * k as u32, build[..k].to_vec())).collect();
            let mut game = MatchRecord {
                game_id: 10_000 - i as u64,
                champion,
                patch: if i < 40 { "1.1" } else { "1.0" }.into(),
                created_ms: now - 3_600_000 * (1 + 7 * i as u64),
                duration_secs: 700 + (900. * r(4)) as u64,
                win: r(5) > 0.45,
                kills: (22. * r(6)) as u64,
                deaths: (14. * r(7)) as u64,
                assists: (35. * r(8)) as u64,
                damage: 9_000 + (48_000. * r(9)) as u64,
                items: build,
                goal: augments[..2].to_vec(),
                augments,
                offers,
                suggested_core: vec![6655, 4645],
                inventory,
                challenge_gains: if i == 0 { vec!["ARAM Finesse: 1,204 to 1,219".into(), "Can't Touch This reached Platinum".into()] } else { vec![] },
                chance: Some(0.35 + 0.3 * r(2)),
            };
            if i % 9 == 5 {
                // from before the app was there
                (game.offers, game.inventory, game.goal, game.suggested_core, game.chance) = Default::default();
            }
            if odd {
                match i % 8 {
                    0 => (game.champion, game.augments, game.items) = (99_999, vec![99_998, 99_997], vec![99_996]),
                    1 => (game.kills, game.deaths, game.assists, game.damage, game.duration_secs, game.items, game.augments) = (0, 0, 0, 0, 95, vec![], vec![]),
                    2 => (game.kills, game.deaths, game.assists, game.damage, game.duration_secs) = (112, 104, 187, 1_234_567, 7_260),
                    3 => (game.created_ms, game.duration_secs, game.patch) = (0, 0, String::new()),
                    4 => game.augments = deck.iter().take(11).map(|c| c.0).collect(),
                    5 => (game.kills, game.deaths, game.assists) = (1, 1, 1),
                    6 => game.offers.iter_mut().for_each(|o| (o.recorded, o.picked) = (None, None)),
                    _ => {}
                }
            }
            game
        })
        .collect()
}

pub fn fights(id: u64) -> Log {
    let names = ["Annie", "Amumu", "Jinx", "Lux", "Janna", "Garen", "Caitlyn", "Taric", "Kai'Sa", "Malzahar"];
    let players = names.iter().enumerate().map(|(i, n)| Player { champion: n.to_string(), ours: i < 5 }).collect();
    let mut log = Log::default();
    (log.me, log.players, log.end) = (Some(0), players, 1_150.);
    for i in 0..46u32 {
        let r = |k: u32| made_up(id as u32 + i, k);
        // in bunches, so they count as fights
        let t = 90. + 118. * (i / 5) as f32 + 4. * (i % 5) as f32;
        let ours = r(1) < 0.5;
        let side = |ours: bool, k: u32| if ours { 0 } else { 5 } + (r(k) * 4.99) as usize;
        let (victim, killer) = (side(ours, 2), side(!ours, 3));
        let mine = (victim == 0).then(|| Mine { gold: (3_000. * r(4)) as u32, health: vec![(t - 6., 90), (t - 2.5, 85), (t, 0)], back: t + 25. });
        let seen = Seen { alive: [5 - (i % 5) as u8 / 2, 5 - (i % 5) as u8 / 3], levels: [30 + i, 32 + i], items: [9_000 + 700 * i, 9_500 + 690 * i], mine };
        log.kills.push(Kill { t, killer: (i % 11 != 7).then_some(killer), victim, helpers: vec![], seen: Some(seen) });
        if i % 9 == 4 {
            log.fallen.push(Fallen { t: t + 6., ours, inhibitor: i % 18 == 4 });
        }
    }
    log
}

fn goals(maxed: bool) -> Snapshot {
    let champs: Vec<_> = champions().into_iter().map(|c| c.0).collect();
    let groups = [(101_100, "ARAM Warrior"), (101_200, "ARAM Finesse"), (101_300, "ARAM Champion")];
    let levels = ["IRON", "BRONZE", "SILVER", "GOLD", "PLATINUM", "DIAMOND", "MASTER", "GRANDMASTER", "CHALLENGER"];
    let thresholds = |top: f64| levels.iter().enumerate().map(|(i, l)| (l.to_string(), (top * (i + 1) as f64 / 9.).round())).collect::<Vec<_>>();
    let one = |id: u64, parent: (u64, &str), name: &str, description: &str, top: f64, share: f64| {
        let all = thresholds(top);
        let value = if maxed { top } else { (top * share).round() };
        let at = all.iter().rposition(|t| t.1 <= value);
        Challenge {
            id,
            parent: parent.0,
            parent_name: parent.1.into(),
            name: name.into(),
            description: description.into(),
            level: at.map_or("NONE".into(), |i| all[i].0.clone()),
            value,
            current_threshold: at.map_or(0., |i| all[i].1),
            next_level: all.get(at.map_or(0, |i| i + 1)).map(|t| t.0.clone()).unwrap_or_default(),
            next_threshold: all.get(at.map_or(0, |i| i + 1)).map_or(0., |t| t.1),
            percentile: 100. * (1. - share),
            titles: if id % 3 == 0 { vec![Title { level: "GOLD".into(), name: format!("{name} Enjoyer") }, Title { level: "MASTER".into(), name: "God of the Howling Abyss".into() }] } else { vec![] },
            thresholds: all,
            ..Default::default()
        }
    };
    let root = Challenge { capstone: true, ..one(101_000, (0, ""), "ARAM Authority", "Earn points from challenges in the ARAM Warrior, ARAM Finesse, and ARAM Champion groups", 1_000., 0.4) };
    let mut challenges = vec![root];
    let words = ["Double Decimation", "It was a... Near-Hit", "Farm Champs Not Minions", "Pop Goes the Poro", "Snow Day", "Can't Touch This", "Another Day, Another Bullseye", "Free Money", "Active Participant"];
    for (g, group) in groups.iter().enumerate() {
        challenges.push(Challenge { capstone: true, ..one(group.0, (101_000, "ARAM Authority"), group.1, "Earn points from challenges in this group", 400., 0.3 + 0.2 * g as f64) });
        for (i, name) in words.iter().enumerate() {
            let id = group.0 + 1 + i as u64;
            let top = [9., 50., 1_200., 250_000.][i % 4];
            let mut c = one(id, *group, name, "Win games with at least 90% kill participation while your team has more than one champion with no deaths in the first ten minutes", top, made_up(id as u32, 1));
            if g == 2 && i < 4 {
                c.id_list_type = "CHAMPION".into();
                let n = if maxed { champs.len() } else { [0, 1, 70, champs.len()][i] };
                c.completed_ids = champs[..n].to_vec();
                c.value = n as f64;
                if i == 2 {
                    c.available_ids = champs[..90].to_vec();
                }
            }
            challenges.push(c);
        }
    }
    let other = one(602_001, (0, ""), "ARAM Champion Ocean 2026 Season Three Split Two", "Get an S- grade or higher on different champions", 150., 0.6);
    let any = vec![one(401_101, (0, ""), "Master Yourself", "Earn mastery 10 on any champion", 30., 0.2), Challenge { reverse: true, ..one(401_102, (0, ""), "Quick Learner", "Finish in fewer minutes", 40., 0.5) }];
    Snapshot { fetched_ms: crate::collection::now_ms() - 61_000, equipped_title: "Snow Day Enjoyer".into(), challenges, other_aram: vec![other], any_mode: any }
}

/// Everything the window would load, in a folder of its own.
pub fn write(home: &Path) {
    let put = |name: &str, v: &Value| {
        let path = home.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, v.to_string()).unwrap();
    };
    for (name, v) in stats::files() {
        put(&name, &v);
    }
    put("cache/tier-list.json", &tier_list());
    let mut all = Map::new();
    let deck: Vec<u32> = cards().iter().map(|c| c.0).collect();
    for (id, _) in champions() {
        let v = champion(id);
        put(&format!("cache/champions_{id}.json"), &v);
        // some with several builds, some that everybody plays the same way
        let list: [(&str, f64, &[u32]); 4] = [("ap", 0.6, &[6655, 4645]), ("bruiser", 0.2, &[3157, 3089]), ("on_hit", 0.08, &[6676, 4645]), ("lethality", 0.02, &[6676])];
        let few = if id % 4 == 3 { 1 } else { 4 };
        put(&format!("cache/builds_{id}.json"), &stats::builds(id, &deck, &list[..few]));
        all.insert(id.to_string(), v["top"].clone());
    }
    put("cache/augment-stats.json", &all.into());
    std::fs::write(home.join("cache/wiki-champion-data.lua"), LUA).unwrap();
    std::fs::write(home.join("cache/wiki-aram-mayhem.txt"), "").unwrap();
    let dir = home.join("history");
    for (who, games, snapshot) in [(FIRST, matches(1, false), None), (ODD, matches(300, true), Some(goals(true))), (USUAL, matches(60, false), Some(goals(false)))] {
        let key = account(who);
        crate::history::save(&dir, &key, &games).unwrap();
        std::fs::create_dir_all(dir.join(&key)).unwrap();
        for g in games.iter().take(12) {
            fights(g.game_id).save(&Log::file(&dir, &key, g.game_id)).unwrap();
        }
        if let Some(s) = snapshot {
            crate::challenges::save(&dir, &key, &s).unwrap();
        }
    }
    std::fs::write(dir.join(format!("{}.json", account(BROKEN))), "[{\"game_id\": 1").unwrap();
}
