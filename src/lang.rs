//! Card names in the language League is set to. The names come from the game's own files
//! (CommunityDragon); everything the app shows stays in English.
use serde::Deserialize;
use std::collections::HashMap;

pub struct Lang {
    /// As the League client names it.
    pub code: &'static str,
    pub name: &'static str,
    /// Windows text recognition that can read it, best first.
    pub ocr: &'static [&'static str],
    /// English text recognition still gets the letters right, if not the accents.
    pub latin: bool,
}

const fn lang(code: &'static str, name: &'static str, ocr: &'static [&'static str], latin: bool) -> Lang {
    Lang { code, name, ocr, latin }
}
/// Everything League translates its cards into, except Arabic: how Windows orders its words is untested.
pub const LANGS: [Lang; 18] = [
    lang("cs_cz", "Czech", &["cs-CZ"], true),
    lang("de_de", "German", &["de-DE"], true),
    lang("el_gr", "Greek", &["el-GR"], false),
    lang("es_es", "Spanish (Spain)", &["es-ES", "es-MX"], true),
    lang("es_mx", "Spanish (Latin America)", &["es-MX", "es-ES"], true),
    lang("fr_fr", "French", &["fr-FR", "fr-CA"], true),
    lang("hu_hu", "Hungarian", &["hu-HU"], true),
    lang("it_it", "Italian", &["it-IT"], true),
    lang("ja_jp", "Japanese", &["ja-JP"], false),
    lang("ko_kr", "Korean", &["ko-KR"], false),
    lang("pl_pl", "Polish", &["pl-PL"], true),
    lang("pt_br", "Portuguese", &["pt-BR", "pt-PT"], true),
    lang("ro_ro", "Romanian", &["ro-RO"], true),
    lang("ru_ru", "Russian", &["ru-RU"], false),
    lang("tr_tr", "Turkish", &["tr-TR"], true),
    lang("vi_vn", "Vietnamese", &[], true),
    lang("zh_cn", "Chinese (simplified)", &["zh-Hans-CN", "zh-CN"], false),
    lang("zh_tw", "Chinese (traditional)", &["zh-Hant-TW", "zh-TW", "zh-Hant-HK"], false),
];

/// The language to read cards in; `None` = English. `chosen` is the setting ("" = follow League).
pub fn pick(chosen: &str, league: &str) -> Option<&'static Lang> {
    let code = if chosen.is_empty() { league } else { chosen }.to_ascii_lowercase().replace('-', "_");
    LANGS.iter().find(|l| l.code == code)
}

pub fn url(l: &Lang) -> String {
    format!("https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/{}/v1/cherry-augments.json", l.code)
}

pub type Names = HashMap<u32, String>;

pub fn parse(bytes: &[u8]) -> Result<Names, String> {
    #[derive(Deserialize)]
    struct Card {
        id: u32,
        #[serde(rename = "nameTRA", default)]
        name: String,
    }
    let cards: Vec<Card> = serde_json::from_slice(bytes).map_err(|e| format!("translated card names: {e}"))?;
    let names: Names = cards.into_iter().filter(|c| !fold(&c.name).is_empty()).map(|c| (c.id, c.name)).collect();
    if names.len() < 50 { Err("translated card names: too few".into()) } else { Ok(names) }
}

const PLAIN: [(&str, &str); 26] = [
    ("àáâãäåāăąạảấầẩẫậắằẳẵặ", "a"),
    ("çćč", "c"),
    ("ďđ", "d"),
    ("èéêëēėęěẹẻẽếềểễệ", "e"),
    ("ğ", "g"),
    ("ìíîïīįıỉịĩ", "i"),
    ("łľĺ", "l"),
    ("ñńňņ", "n"),
    ("òóôõöøōőọỏốồổỗộớờởỡợơ", "o"),
    ("řŕ", "r"),
    ("śşšșß", "s"),
    ("ťţț", "t"),
    ("ùúûüūůűųưụủứừửữựũ", "u"),
    ("ýÿỳỵỷỹ", "y"),
    ("źżž", "z"),
    ("æ", "ae"),
    ("œ", "oe"),
    ("ά", "α"),
    ("έ", "ε"),
    ("ή", "η"),
    ("ίϊΐ", "ι"),
    ("ό", "ο"),
    ("ύϋΰ", "υ"),
    ("ώ", "ω"),
    ("ς", "σ"),
    ("ё", "е"),
];

/// Letters and digits only, lower case and without accents, which text recognition often drops.
/// The same as `norm` for plain English.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        // full-width letters and digits, as Chinese and Japanese text can have them
        let c = if ('！'..='～').contains(&c) { char::from_u32(c as u32 - 0xfee0).unwrap_or(c) } else { c };
        for c in c.to_lowercase().filter(|c| c.is_alphanumeric()) {
            match PLAIN.iter().find(|(from, _)| from.contains(c)) {
                Some((_, to)) => out += to,
                None => out.push(c),
            }
        }
    }
    out
}

/// Chinese, Japanese and Korean say as much in two or three characters as English in a word.
pub fn dense(text: &str) -> bool {
    text.chars().any(|c| matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x9fff | 0xac00..=0xd7af))
}

/// How alike two folded names have to be to count as the same one misread; `None` = exactly.
pub fn slack(key: &str) -> Option<f64> {
    let n = key.chars().count();
    match dense(key) {
        true if n >= 4 => Some(0.75),
        false if n >= 7 => Some(0.85),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding_forgives_accents_and_leaves_english_alone() {
        for s in ["Lil' Extra Help", "ADAPt", "BEES!!!", "It's Killing Time", "Flash 2"] {
            assert_eq!(fold(s), crate::model::norm(s));
        }
        assert_eq!(fold("Gestärkt"), fold("Gestarkt"));
        assert_eq!(fold("Maîtrise du Zèle"), "maitriseduzele");
        assert_eq!(fold("İkili Atış"), "ikiliatis");
        assert_eq!(fold("Ещё Бодрячком!"), "ещебодрячком");
        assert_eq!(fold("Πιο Γρήγορα"), "πιογρηγορα");
        assert_eq!(fold("Ｑ 강화"), "q강화");
        assert_eq!(fold("改造スコープ・装着"), "改造スコープ装着");
    }

    #[test]
    fn short_names_have_to_be_exact() {
        assert_eq!((slack("power"), slack("crimsoncobalt")), (None, Some(0.85)));
        assert_eq!((slack("강화"), slack("寶石手套")), (None, Some(0.75)));
    }

    #[test]
    fn follows_league_unless_told_otherwise() {
        assert_eq!(pick("", "de_DE").map(|l| l.code), Some("de_de"));
        assert_eq!(pick("ko_kr", "en_GB").map(|l| l.code), Some("ko_kr"));
        assert!(pick("en_us", "de_DE").is_none() && pick("", "en_GB").is_none() && pick("", "th_TH").is_none());
        assert!(LANGS.windows(2).all(|l| l[0].code < l[1].code));
    }

    #[test]
    fn a_page_that_is_not_the_card_list_is_refused() {
        assert!(parse(b"[]").is_err() && parse(b"<html>").is_err());
        let many: Vec<_> = (0..60).map(|i| serde_json::json!({"id":i,"nameTRA":format!("Karte {i}"),"rarity":"kGold"})).collect();
        assert_eq!(parse(&serde_json::to_vec(&many).unwrap()).unwrap()[&7], "Karte 7");
    }
}
