//! Statistics for the made-up matches. Champions, cards and items are real; every number is
//! invented, and the same on every run.
use super::{Builds, Source};
use serde_json::{json, Map, Value};

pub const ANNIE: u32 = 1;
pub const GAREN: u32 = 86;
pub const WUKONG: u32 = 62;
/// The one with results for more than one build.
pub const KAISA: u32 = 145;

/// Id, name, the game's own name for it, and what it brings: physical, magic, front, poke, healing.
pub const CHAMPIONS: [(u32, &str, &str, [f64; 5]); 12] = [
    (ANNIE, "Annie", "Annie", [60., 1900., 0.5, 0.9, 0.]),
    (32, "Amumu", "Amumu", [90., 1300., 3., 0.2, 0.3]),
    (222, "Jinx", "Jinx", [1800., 90., 0., 1.4, 0.]),
    (99, "Lux", "Lux", [50., 2100., 0., 2.8, 0.2]),
    (40, "Janna", "Janna", [40., 700., 0., 0.8, 2.4]),
    (GAREN, "Garen", "Garen", [1500., 30., 2.6, 0., 0.9]),
    (51, "Caitlyn", "Caitlyn", [1900., 60., 0., 2.5, 0.]),
    (44, "Taric", "Taric", [300., 600., 2.7, 0., 2.8]),
    (KAISA, "Kai'Sa", "Kaisa", [1400., 700., 0., 1.1, 0.]),
    (90, "Malzahar", "Malzahar", [40., 1800., 0., 1.2, 0.]),
    (WUKONG, "Wukong", "MonkeyKing", [1600., 80., 2.2, 0., 0.6]),
    (22, "Ashe", "Ashe", [1500., 80., 0., 2.2, 0.]),
];

/// Id, rarity, English and German name.
pub const CARDS: [(u32, &str, &str, &str); 36] = [
    (1027, "kPrismatic", "Earthwake", "Erdschneise"),
    (1030, "kPrismatic", "Eureka", "Heureka"),
    (1041, "kPrismatic", "Goliath", "Goliath"),
    (1048, "kPrismatic", "Jeweled Gauntlet", "Juwelenbesetzter Handschuh"),
    (1053, "kPrismatic", "Mad Scientist", "Verrückter Wissenschaftler"),
    (1062, "kPrismatic", "Omni Soul", "Omniseele"),
    (1079, "kPrismatic", "Symphony of War", "Sinfonie des Krieges"),
    (1081, "kPrismatic", "Tap Dancer", "Stepptänzer"),
    (2062, "kPrismatic", "Echo Cast", "Echo-Aktivierung"),
    (1088, "kPrismatic", "Ultimate Revolution", "Ultimative Revolution"),
    (2098, "kPrismatic", "En Passant", "En Passant"),
    (2134, "kPrismatic", "Surge Field", "Wogenfeld"),
    (1029, "kGold", "Ethereal Weapon", "Ätherische Waffe"),
    (1036, "kGold", "Firebrand", "Feuerbrand"),
    (3086, "kGold", "BEES!!!", "BIENEN!!!"),
    (1047, "kGold", "It's Critical", "Es ist kritisch"),
    (2064, "kGold", "Quickstep", "Schneller Schritt"),
    (2065, "kGold", "Terror", "Terror"),
    (1061, "kGold", "Ok Boomerang", "O.K.-Bumerang"),
    (1063, "kGold", "Outlaw's Grit", "Mut des Gesetzlosen"),
    (1068, "kGold", "Recursion", "Rekursion"),
    (1072, "kGold", "Searing Dawn", "Sengender Morgen"),
    (1074, "kGold", "Shrink Ray", "Schrumpfstrahler"),
    (1077, "kGold", "Soul Siphon", "Seelenabzug"),
    (1025, "kSilver", "Dive Bomber", "Sturzbomber"),
    (1026, "kSilver", "Don't Blink", "Nicht blinzeln"),
    (1028, "kSilver", "Erosion", "Erosion"),
    (1044, "kSilver", "Ice Cold", "Eiskalt"),
    (1037, "kSilver", "First-Aid Kit", "Erste-Hilfe-Kasten"),
    (1046, "kSilver", "Infernal Soul", "Höllendrachenseele"),
    (1051, "kSilver", "Light 'Em Up!", "Macht sie platt!"),
    (1057, "kSilver", "Mountain Soul", "Bergdrachenseele"),
    (1060, "kSilver", "Ocean Soul", "Meeresdrachenseele"),
    (1073, "kSilver", "Shadow Runner", "Schattenläufer"),
    (1087, "kSilver", "Typhoon", "Taifun"),
    (1105, "kSilver", "Homeguard", "Heimwacht"),
];

pub const ITEMS: [(u32, &str, u32, &[&str], &[&str], f64); 15] = [
    (6655, "Luden's Echo", 2750, &["3802", "1026"], &["SpellDamage", "Mana"], 100.),
    (3020, "Sorcerer's Shoes", 1100, &["1001"], &["Boots", "MagicPenetration"], 0.),
    (4645, "Shadowflame", 3200, &["1058", "1026"], &["SpellDamage"], 110.),
    (3089, "Rabadon's Deathcap", 3500, &["1058", "1058"], &["SpellDamage"], 130.),
    (3157, "Zhonya's Hourglass", 3250, &["1058", "2420"], &["Armor", "SpellDamage"], 105.),
    (1058, "Needlessly Large Rod", 1200, &[], &["SpellDamage"], 65.),
    (1026, "Blasting Wand", 850, &[], &["SpellDamage"], 45.),
    (1052, "Amplifying Tome", 400, &[], &["SpellDamage"], 20.),
    (3802, "Lost Chapter", 1200, &["1052", "1027"], &["SpellDamage", "Mana"], 40.),
    (2420, "Seeker's Armguard", 1600, &["1052", "1052"], &["Armor", "SpellDamage"], 40.),
    (1001, "Boots", 300, &[], &["Boots"], 0.),
    (1027, "Sapphire Crystal", 300, &[], &["Mana"], 0.),
    (6676, "The Collector", 3000, &["3134"], &["Damage", "CriticalStrike"], 0.),
    (3031, "Infinity Edge", 3500, &[], &["Damage", "CriticalStrike"], 0.),
    (3134, "Serrated Dirk", 1000, &[], &["Damage"], 0.),
];
/// Two of Kai'Sa's cards, games and win rate together: one pair is far better than its cards are
/// alone, one far worse, and one has too few games to say.
const PAIRS: [(&str, &str, f64, f64); 3] = [("Typhoon", "Terror", 20_000., 0.62), ("Typhoon", "Firebrand", 20_000., 0.42), ("Typhoon", "Soul Siphon", 600., 0.9)];
/// What everyone buys, in order.
pub const BUILD: [u32; 5] = [6655, 3020, 4645, 3089, 3157];
/// Kai'Sa's other build.
pub const CRIT: [u32; 2] = [6676, 3031];

/// A number from 0 to 1 that only depends on what it's for.
pub fn made_up(a: u32, b: u32) -> f64 {
    let mut x = a.wrapping_mul(0x9e37_79b9) ^ b.wrapping_mul(0x85eb_ca6b) ^ 0x2545_f491;
    for _ in 0..3 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
    }
    x as f64 / u32::MAX as f64
}

/// The game's own name for a champion.
pub fn alias(id: u32) -> &'static str {
    CHAMPIONS.iter().find(|c| c.0 == id).expect("a champion with statistics").2
}

fn tier_list() -> Value {
    let mut champs = Map::new();
    let mut profiles = Map::new();
    let (mut names, mut coef) = (vec!["ad_share".to_string(), "front_count".into()], vec![0.3, 0.12]);
    for (id, name, alias, [physical, magic, front, poke, heal]) in CHAMPIONS {
        champs.insert(id.to_string(), json!({"name_en": name, "alias": alias, "wr": 0.47 + 0.06 * made_up(id, 1), "g": 20_000}));
        profiles.insert(id.to_string(), json!({"physical_dpm": physical, "magic_dpm": magic, "true_dpm": 0,
            "scores": {"frontline_score": front, "poke_score": poke, "sustain_score": heal, "damage_score": 1., "engage_score": front / 2., "wave_clear_score": 1.}}));
        names.push(format!("champion:{id}"));
        coef.push(0.3 * made_up(id, 2) - 0.15);
    }
    let augs: Map<_, _> = CARDS
        .iter()
        .map(|(id, rarity, name, _)| (id.to_string(), json!({"name_en": name, "rarity": rarity, "wr": 0.46 + 0.08 * made_up(*id, 3), "g": 30_000})))
        .collect();
    let items: Map<_, _> = ITEMS.iter().map(|i| (i.0.to_string(), json!({"e": i.1, "p": i.2}))).collect();
    json!({"patch_prefix": "1.1", "ddv": "1.1.1", "min_games_per_pair": 15, "champs": champs, "augs": augs, "itemLut": items,
        "draftModel": {"kind": "composition_lr", "intercept": 0.05, "coef": coef, "feature_names": names, "profiles": profiles,
            "meta": {"core_columns": [], "lack_thresholds": {},
                "ad_bins": ["a", "b", "c", "d", "e"], "front_groups": ["0", "1", "2"], "wave_groups": ["lack", "ok"],
                "engage_groups": ["lack", "ok"], "poke_groups": ["lack", "ok"]}}})
}

fn champion(id: u32) -> Value {
    let stat = |card: u32| {
        let gain = 0.12 * made_up(id, card) - 0.06;
        let slot = |n: u32| json!({"g": 2_000, "wr": 0.5 + gain + 0.02 * made_up(card, n), "lift": gain});
        json!({"id": card, "g": 9_000, "wr": 0.5 + gain, "lift": gain, "slots": [slot(1), slot(2), slot(3), slot(4)]})
    };
    let of = |rarity: &str| CARDS.iter().filter(|c| c.1 == rarity).map(|c| stat(c.0)).collect::<Vec<_>>();
    let item = |id: &u32| json!({"id": id});
    // the site lists boots last, whenever people buy them
    let whole: Vec<_> = BUILD.iter().filter(|i| **i != BUILD[1]).chain(&BUILD[1..2]).map(item).collect();
    let mut pages = vec![json!({"name_en": "AP burst", "core": BUILD[..1].iter().chain(&BUILD[2..3]).map(item).collect::<Vec<_>>(),
        "completion": whole, "g": 9_000, "wr": 0.52})];
    if id == KAISA {
        pages.push(json!({"name_en": "Crit", "core": CRIT.iter().map(item).collect::<Vec<_>>(), "g": 3_000, "wr": 0.5}));
    }
    json!({"top": {"kPrismatic": of("kPrismatic"), "kGold": of("kGold"), "kSilver": of("kSilver")},
        "spells": {"top": [{"name_en": "Flash + Ghost", "items": [{"id": 4}, {"id": 6}]}]}, "itemClusters": {"groups": pages}})
}

/// Results for each build, boiled down from files like ARAMKit's. Most cards do something else on
/// one build than on another. `list`: a build's name, share and core.
pub fn builds(id: u32, cards: &[u32], list: &[(&str, f64, &[u32])]) -> Value {
    let wr = |card: u32, build: usize| 0.44 + 0.12 * made_up(id + 1000 * (build as u32 + 1), card);
    let build = |(key, share, items): &(&str, f64, &[u32]), wr: f64, games: f64| {
        let core: Vec<_> = items.iter().map(|id| json!({"id": id})).collect();
        json!({"key": key, "sampleCount": games, "pickRate": share, "winRate": wr, "profiles": [{"sampleCount": games, "itemSet": core}]})
    };
    let whole = |card: u32| list.iter().enumerate().map(|(i, b)| b.1 * wr(card, i)).sum::<f64>() / list.iter().map(|b| b.1).sum::<f64>();
    let all = |n: f64| cards.iter().map(|c| json!({"id": c, "sampleCount": n, "winRate": whole(*c)})).collect::<Vec<_>>();
    let stages: Map<_, _> = (1..=4).map(|n| (n.to_string(), all(50_000.).into())).collect();
    let main: Vec<_> = list.iter().enumerate().map(|(i, b)| build(b, 0.5 - 0.01 * i as f64, 1e6 * b.1)).collect();
    let card = |name: &str| CARDS.iter().find(|c| c.2 == name).unwrap().0;
    let pairs: Vec<_> = PAIRS.iter().map(|p| json!({"augmentIds": [card(p.0), card(p.1)], "sampleCount": p.2, "winRate": p.3})).collect();
    let champion = json!({"champion": {"stats": {"sampleCount": 1e6, "winRate": 0.5}}, "skills": [{"order": "Q>E>W", "sampleCount": 1e5}],
        "augments": {"all": all(200_000.), "stages": stages}, "augmentCombinations": pairs, "builds": {"unfiltered": {"archetypes": main}}});
    let with = |c: u32| json!({"augmentId": c, "archetypes": list.iter().enumerate().map(|(i, b)| build(b, wr(c, i), 1e5 * b.1)).collect::<Vec<_>>()});
    let by_card = json!({"builds": cards.iter().map(|c| with(*c)).collect::<Vec<_>>()});
    let source = Source { path: "data/made-up".into(), patch: "1.1".into() };
    let kit = Builds::parse(&source, champion.to_string().as_bytes(), by_card.to_string().as_bytes()).unwrap();
    serde_json::to_value(kit).unwrap()
}

fn item_file() -> Value {
    let one = |(id, name, gold, from, tags, power): &(u32, &str, u32, &[&str], &[&str], f64)| {
        (id.to_string(), json!({"name": name, "gold": {"total": gold}, "from": from, "tags": tags, "stats": {"FlatMagicDamageMod": power}}))
    };
    json!({"data": ITEMS.iter().map(one).collect::<Map<_, _>>()})
}

/// League's own list of card names in another language. The app wants at least fifty.
fn german() -> Value {
    let cards = CARDS.iter().map(|c| json!({"id": c.0, "nameTRA": c.3}));
    cards.chain((1..=20).map(|n| json!({"id": 90_000 + n, "nameTRA": format!("Platzhalter Nummer {n}")}))).collect()
}

/// Everything the app would otherwise download, by its name in the data folder.
pub fn files() -> Vec<(String, Value)> {
    let kaisa = builds(KAISA, &CARDS.map(|c| c.0), &[("ap", 0.65, &[BUILD[0], BUILD[2]]), ("crit", 0.25, &CRIT)]);
    let mut out = vec![
        ("cache/tier-list.json".to_string(), tier_list()),
        ("cache/ddragon-items-1.1.1.json".into(), item_file()),
        ("cache/cards-de_de.json".into(), german()),
        ("cache/aramkit-versions.json".into(), json!({"versions": [{"version": "1.1", "dataPath": "data/made-up", "allMatches": 9e6}]})),
        (format!("cache/builds_{KAISA}.json"), kaisa),
    ];
    out.extend(CHAMPIONS.iter().map(|c| (format!("cache/champions_{}.json", c.0), champion(c.0))));
    out
}
