use super::*;
use crate::facts::{Fact, Tone};
use crate::history::{self, Group, MatchRecord, Summary};
use live::pick_tile;
use shell::Hit;

pub(super) fn ago(created: u64) -> String {
    if created == 0 {
        return "Date unavailable".into();
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
    let age = now.saturating_sub(created / 1000);
    if age < 3600 {
        format!("{}m ago", age / 60)
    } else if age < 86400 {
        format!("{}h ago", age / 3600)
    } else {
        format!("{}d ago", age / 86400)
    }
}
pub(super) fn champion_name(meta: Option<&Meta>, id: u32) -> String {
    meta.and_then(|m| m.champs.get(&id.to_string()))
        .map(|c| c.name_en.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Champion #{id}"))
}
pub(super) fn augment_name(meta: Option<&Meta>, id: u32) -> String {
    meta.and_then(|m| m.augs.get(&id.to_string()))
        .map(|a| a.name_en.clone())
        .filter(|s| !s.is_empty())
        .or_else(|| crate::draft::known_name(id).map(String::from))
        .unwrap_or_else(|| format!("Augment #{id}"))
}

/// What stands out in these games, in as many columns as fit.
fn fact_cards(ui: &mut Ui, facts: &[Fact]) {
    champions::tiles(ui, facts, 250., 104., 10., |ui, r, fact| {
        let color = match fact.tone {
            Tone::Good => GOOD,
            Tone::Bad => BAD,
            Tone::Neutral => TEXT,
        };
        ui.painter().rect_filled(r, 10., PANEL);
        let inner = r.shrink2(vec2(14., 11.));
        clipped_text(ui, inner.min, &fact.title, semi(13.), DIM, inner.width());
        clipped_text(ui, inner.min + vec2(0., 20.), &fact.value, heavy(20.), color, inner.width());
        let detail = ui.painter().layout(fact.detail.clone(), reg(12.5), TEXT, inner.width());
        ui.painter().galley(inner.min + vec2(0., 48.), detail, TEXT);
        ui.interact(r, ui.id().with(("fact", &fact.title, &fact.value)), Sense::hover()).on_hover_text(&fact.detail);
    });
    ui.colored_label(FAINT, "Highlights need enough games behind them. They describe your games, not what causes wins.");
}

impl App {
    pub(super) fn load_history(&mut self, offline: bool) -> String {
        let (account, revision, status) = {
            let s = self.shared.read().unwrap();
            (s.history_account.clone(), s.history_revision, s.history_status.clone())
        };
        let dir = crate::config::data_dir().join("history");
        let account = if offline && account.is_empty() { history::last_account(&dir).unwrap_or_default() } else { account };
        if self.history_key != (account.clone(), revision) {
            if self.history_key.0 != account {
                self.open_latest();
            }
            if self.history_records.first().map(|g| g.game_id) == self.report_id {
                self.report_id = None;
            }
            self.history_key = (account.clone(), revision);
            self.history_records.clear();
            self.fight_logs.clear();
            self.history_error.clear();
            if !account.is_empty() {
                match history::load(&dir, &account) {
                    Ok(records) => self.history_records = records,
                    Err(e) => self.history_error = e,
                }
            }
        }
        status
    }

    pub(super) fn open_latest(&mut self) {
        self.report_id = None;
        self.results = Results { focus: true, ..Default::default() };
    }

    pub(super) fn open_report(&mut self, id: u64) {
        self.open_latest();
        self.report_id = Some(id);
        self.tab = Tab::History;
    }

    pub(super) fn tab_history(&mut self, ctx: &egui::Context, meta: Option<&Meta>) {
        let status = self.load_history(true);
        let mut go = None;
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
            let status = if status.is_empty() { "Open League to add new matches" } else { &status };
            if data_heading(ui, "Match history", status) {
                let _ = self.tx.send(Msg::Ui(UiCmd::SyncHistory));
            }
            if !self.history_error.is_empty() {
                ui.colored_label(BAD, &self.history_error);
            }
            if self.history_records.is_empty() {
                empty_state(
                    ui,
                    "\u{e81c}",
                    "No Mayhem matches yet",
                    "Open League to load your last 40 matches. New results are added after each game.",
                );
                return;
            }
            if self.results.controls(ui, &self.history_records) {
                self.report_id = None;
            }
            ui.add_space(6.);
            if self.results.view == View::Practice {
                match meta {
                    Some(meta) => page_scroll(ui, "practice", |ui| self.practice(ui, meta)),
                    None => {
                        ui.spinner();
                    }
                }
                return;
            }
            let games = self.results.filtered(&self.history_records, meta);
            if games.is_empty() {
                empty_state(ui, "\u{e721}", "No matching games", "Clear the filters to see all saved games.");
                return;
            }
            if let Some(id) = summary_strip(ui, &games, meta) {
                self.report_id = Some(id);
                self.results.view = View::Reports;
                self.results.focus = true;
            }
            ui.add_space(8.);
            if self.results.view == View::Insights {
                let games: Vec<_> = games.into_iter().cloned().collect();
                page_scroll(ui, "result-analysis", |ui| go = self.insights(ui, &games, meta));
                return;
            }
            let mut idx = games.iter().position(|g| Some(g.game_id) == self.report_id).unwrap_or(0);
            // arrow keys walk the list
            if ui.memory(|m| m.focused().is_none()) {
                let (down, up) = ui.input(|i| (i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::ArrowUp)));
                let old = idx;
                idx = if down { (idx + 1).min(games.len() - 1) } else if up { idx.saturating_sub(1) } else { idx };
                self.results.focus |= idx != old;
            }
            let shown = games[idx].game_id;
            self.load_fights(shown);
            let games = self.results.filtered(&self.history_records, meta);
            let size = ui.available_size();
            let left = (size.x * 0.3).clamp(290., 390.);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 18.;
                ui.allocate_ui_with_layout(vec2(left, size.y), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(left);
                    ui.spacing_mut().item_spacing.y = 4.;
                    let mut list = ScrollArea::vertical().id_salt("match-list").auto_shrink([false, false]);
                    if std::mem::take(&mut self.results.focus) {
                        // keep a couple of newer games in view above the chosen one
                        list = list.vertical_scroll_offset((idx as f32 - 2.).max(0.) * (64. + ui.spacing().item_spacing.y));
                    }
                    list.show_rows(ui, 64., games.len(), |ui, range| {
                        for i in range {
                            if match_row(ui, &mut self.images, games[i], meta, i == idx) {
                                idx = i;
                            }
                        }
                    });
                });
                let game = games[idx];
                let log = self.fight_logs.get(&game.game_id).and_then(|l| l.as_ref());
                self.report_id = (idx != 0).then_some(game.game_id);
                ui.allocate_ui_with_layout(ui.available_size(), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.;
                    page_scroll(ui, &format!("report-{}", game.game_id), |ui| {
                        go = report(ui, &mut self.images, game, log, &self.history_records, &games[idx + 1..], meta, &mut self.results.notice);
                    });
                });
            });
        });
        if let Some(hit) = go {
            self.open_hit(hit);
        }
    }

    fn insights(&mut self, ui: &mut Ui, games: &[MatchRecord], meta: Option<&Meta>) -> Option<Hit> {
        let mut go = None;
        ui.label(RichText::new("Highlights").font(heavy(18.)));
        let items = self.data.items_cached();
        if items.is_none() {
            self.data.load_async("items".into(), |d| d.items().map(|_| ()), repaint);
        }
        let facts = crate::facts::facts(games, meta, items.as_deref());
        if facts.is_empty() {
            ui.colored_label(DIM, "Play more games to reveal patterns for this selection.");
        } else {
            fact_cards(ui, &facts);
        }
        for g in games {
            self.load_fights(g.game_id);
        }
        let logs = games.iter().filter_map(|g| self.fight_logs.get(&g.game_id)?.as_ref());
        fights::habits(ui, &crate::fights::habits(logs));
        draft_habits(ui, games, meta);
        section_with(ui, "Most played", |ui| {
            segmented(ui, &mut self.history_group, &[(Group::Champion, "Champions"), (Group::Augment, "Augments"), (Group::Item, "Items")]);
        });
        let rows = history::summarize(games, self.history_group);
        if rows.is_empty() {
            ui.colored_label(DIM, "Nothing recorded for this selection.");
        }
        ui.spacing_mut().item_spacing.y = 3.;
        for (id, s) in rows.into_iter().take(20) {
            let (name, url) = entry(meta, self.history_group, id);
            let hit = match self.history_group {
                Group::Champion => Some(Hit::Champion(id)),
                Group::Augment => Some(Hit::Augment(id)),
                Group::Item => None,
            };
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), if hit.is_some() { Sense::click() } else { Sense::hover() });
            ui.painter().rect_filled(r, 8., if hit.is_some() && resp.hovered() { CARD_HI } else { PANEL });
            let mid = r.center().y;
            paint_icon(ui, Rect::from_center_size(pos2(r.left() + 24., mid), vec2(30., 30.)), self.images.get(ui.ctx(), &url), 6.);
            clipped_text(ui, pos2(r.left() + 50., mid - 10.), &name, semi(14.5), TEXT, r.width() * 0.43 - 60.);
            let count = format!("{}, {} won", count(s.games, "game"), s.wins);
            text_at(ui, pos2(r.left() + r.width() * 0.44, mid), Align2::LEFT_CENTER, &count, reg(13.5), DIM);
            split_bar(ui, Rect::from_center_size(pos2(r.right() - r.width() * 0.2, mid), vec2(r.width() * 0.2, 6.)), s.win_rate());
            text_at(ui, pos2(r.right() - 16., mid), Align2::RIGHT_CENTER, &pct(s.win_rate()), semi(14.5), wr_color(s.win_rate() - 0.5));
            if resp.clicked() {
                go = hit;
            }
        }
        ui.colored_label(FAINT, "The 20 you play most. Small samples can skew win rates.");
        ui.add_space(12.);
        go
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum View {
    #[default]
    Reports,
    Insights,
    Practice,
}

#[derive(Default)]
pub(super) struct Results {
    search: String,
    patch: String,
    outcome: Option<bool>,
    view: View,
    /// Shown as a toast by the shell.
    pub(super) notice: String,
    focus: bool,
}

impl Results {
    /// Opens a sub-page: 0 reports, 1 insights, 2 practice.
    pub(super) fn show(&mut self, page: usize) {
        self.view = [View::Reports, View::Insights, View::Practice][page.min(2)];
    }

    fn controls(&mut self, ui: &mut Ui, records: &[MatchRecord]) -> bool {
        let before = (self.search.clone(), self.patch.clone(), self.outcome);
        ui.horizontal(|ui| {
            segmented(ui, &mut self.view, &[(View::Reports, "Reports"), (View::Insights, "Insights"), (View::Practice, "Practice")]);
            if self.view == View::Practice {
                return;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if self.patch.is_empty() { "All patches".to_string() } else { format!("Patch {}", self.patch) };
                dropdown(ui, "patch", &label, 124., |ui| {
                    ui.selectable_value(&mut self.patch, String::new(), "All patches");
                    let mut seen = std::collections::HashSet::new();
                    for g in records {
                        if !g.patch.is_empty() && seen.insert(&g.patch) {
                            ui.selectable_value(&mut self.patch, g.patch.clone(), &g.patch);
                        }
                    }
                });
                segmented(ui, &mut self.outcome, &[(None, "All"), (Some(true), "Wins"), (Some(false), "Losses")]);
                let w = ui.available_width().clamp(120., 250.);
                search_box(ui, &mut self.search, "Champion, item or augment", w);
            });
        });
        let changed = before != (self.search.clone(), self.patch.clone(), self.outcome);
        self.focus |= changed;
        changed
    }

    fn filtered<'a>(&self, records: &'a [MatchRecord], meta: Option<&Meta>) -> Vec<&'a MatchRecord> {
        let q = self.search.trim().to_lowercase();
        records
            .iter()
            .filter(|g| {
                (self.patch.is_empty() || g.patch == self.patch)
                    && self.outcome.is_none_or(|w| w == g.win)
                    && (q.is_empty()
                        || champion_name(meta, g.champion).to_lowercase().contains(&q)
                        || g.augments.iter().any(|id| augment_name(meta, *id).to_lowercase().contains(&q))
                        || g.items.iter().any(|id| item_name(meta, *id).to_lowercase().contains(&q)))
            })
            .collect()
    }
}

fn item_name(meta: Option<&Meta>, id: u32) -> String {
    meta.map(|m| m.item_name(id)).unwrap_or_else(|| format!("Item #{id}"))
}
fn entry(meta: Option<&Meta>, group: Group, id: u32) -> (String, String) {
    match group {
        Group::Champion => {
            (champion_name(meta, id), meta.and_then(|m| m.champs.get(&id.to_string())).map(|c| c.image.clone()).unwrap_or_default())
        }
        Group::Augment => (augment_name(meta, id), meta.and_then(|m| m.aug_icon(id)).unwrap_or_default()),
        Group::Item => (item_name(meta, id), meta.map(|m| m.item_icon(id)).unwrap_or_default()),
    }
}

fn split_bar(ui: &Ui, r: Rect, wr: f64) {
    let x = r.left() + r.width() * wr as f32;
    if wr > 0. {
        ui.painter().rect_filled(Rect::from_min_max(r.min, pos2(x, r.bottom())), 3., GOOD);
    }
    if wr < 1. {
        ui.painter().rect_filled(Rect::from_min_max(pos2(x, r.top()), r.max), 3., BAD);
    }
}

fn summary_strip(ui: &mut Ui, games: &[&MatchRecord], meta: Option<&Meta>) -> Option<u64> {
    let mut total = Summary::default();
    for g in games {
        total.add(g);
    }
    let n = total.games as f64;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 74.), Sense::hover());
    ui.painter().rect_filled(r, 10., PANEL);
    let x = |frac: f32| r.left() + r.width() * frac + 18.;
    for (frac, label, value, color) in [
        (0., "Record", format!("{}W {}L", total.wins, total.games - total.wins), TEXT),
        (0.17, "Win rate", pct(total.win_rate()), wr_color(total.win_rate() - 0.5)),
        (
            0.32,
            "Average K / D / A",
            format!("{:.1} / {:.1} / {:.1}", total.kills as f64 / n, total.deaths as f64 / n, total.assists as f64 / n),
            TEXT,
        ),
        (0.55, "Average damage", crate::facts::thousands((total.damage as f64 / n).round() as u64), TEXT),
        (0.73, "Last ten", String::new(), DIM),
    ] {
        text_at(ui, pos2(x(frac), r.top() + 13.), Align2::LEFT_TOP, label, reg(13.), DIM);
        text_at(ui, pos2(x(frac), r.top() + 33.), Align2::LEFT_TOP, &value, heavy(20.), color);
    }
    let tiles = Rect::from_min_max(pos2(x(0.73), r.top() + 35.), pos2(r.right() - 16., r.top() + 59.));
    form_tiles(ui, tiles, &games[..games.len().min(10)], meta)
}

/// Win and loss tiles, newest first. Returns the match that was clicked.
pub(super) fn form_tiles(ui: &mut Ui, r: Rect, games: &[&MatchRecord], meta: Option<&Meta>) -> Option<u64> {
    let mut selected = None;
    let w = (r.width() / 10.).min(34.);
    for (i, g) in games.iter().enumerate() {
        let tile = Rect::from_min_size(pos2(r.left() + i as f32 * w, r.top()), vec2(w - 4., r.height()));
        let ink = if g.win { GOOD } else { BAD };
        let resp = ui.interact(tile, ui.id().with(("form", g.game_id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(tile, 4., ink.gamma_multiply(if resp.hovered() { 0.4 } else { 0.2 }));
        text_at(ui, tile.center(), Align2::CENTER_CENTER, if g.win { "W" } else { "L" }, bold(12.), ink);
        if resp.on_hover_text(format!("{}, {}\nOpen the report", champion_name(meta, g.champion), ago(g.created_ms))).clicked() {
            selected = Some(g.game_id);
        }
    }
    selected
}

fn match_row(ui: &mut Ui, images: &mut Images, g: &MatchRecord, meta: Option<&Meta>, selected: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6., 64.), Sense::click());
    let (name, url) = entry(meta, Group::Champion, g.champion);
    ui.painter().rect_filled(r, 9., if selected || resp.hovered() { CARD_HI } else { PANEL });
    if selected {
        ui.painter().rect_stroke(r.shrink(0.5), 9., Stroke::new(1_f32, ACCENT));
    }
    let a = r.min;
    paint_icon(ui, Rect::from_min_size(a + vec2(10., 9.), vec2(46., 46.)), images.get(ui.ctx(), &url), 7.);
    let kda = text_at(ui, r.right_top() + vec2(-14., 11.), Align2::RIGHT_TOP, &format!("{} / {} / {}", g.kills, g.deaths, g.assists), semi(14.), TEXT);
    clipped_text(ui, a + vec2(68., 9.), &name, semi(15.5), TEXT, kda.left() - a.x - 76.);
    let (word, ink) = if g.win { ("Victory", GOOD) } else { ("Defeat", BAD) };
    let word = text_at(ui, a + vec2(68., 35.), Align2::LEFT_TOP, word, semi(13.), ink);
    let time = format!("{}:{:02}", g.duration_secs / 60, g.duration_secs % 60);
    text_at(ui, pos2(word.right() + 10., a.y + 35.), Align2::LEFT_TOP, &time, reg(13.), DIM);
    text_at(ui, r.right_top() + vec2(-14., 35.), Align2::RIGHT_TOP, &ago(g.created_ms), reg(13.), DIM);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn save_card(game: &MatchRecord, meta: Option<&Meta>) -> String {
    let lines = vec![
        format!("{} / {} / {}, {} damage", game.kills, game.deaths, game.assists, game.damage),
        format!("{}:{:02}, patch {}", game.duration_secs / 60, game.duration_secs % 60, game.patch),
        game.augments.iter().map(|id| augment_name(meta, *id)).collect::<Vec<_>>().join(" + "),
        if meta.is_some_and(|m| crate::collection::jackpot(m, &game.augments)) { "Jackpot".into() } else { String::new() },
    ];
    let title = format!("{}  /  {}", champion_name(meta, game.champion), if game.win { "Victory" } else { "Defeat" });

    crate::collection::share(&title, &lines).map(|p| format!("Saved {}", p.display())).unwrap_or_else(|e| e)
}
/// How you pick across the selected games.
fn draft_habits(ui: &mut Ui, games: &[MatchRecord], meta: Option<&Meta>) {
    let h = crate::draft::habits(games.iter());
    section(ui, "Your picks");
    if h.offers == 0 {
        ui.colored_label(DIM, "Offers are saved while the app runs in game. Play a match to start your record.");
        return;
    }
    let score = match h.trend {
        Some((old, new)) => format!("{:.0} ({:+.0})", h.score, new - old),
        None => format!("{:.0}", h.score),
    };
    split(ui, 10., &[1.; 4], |cols| {
        for (ui, (label, value, hint)) in cols.iter_mut().zip([
            ("Draft score", score, "100 means always taking the strongest card shown. The change compares the newer half of these games with the older half."),
            ("Took the strongest", format!("{} of {}", h.took_best, h.offers), "Ranked by win rate for your champion and round when it was offered."),
            ("Free rerolls used", format!("{} of {}", h.rerolls, h.offers * 2), "Two cards per offer can be rerolled at no cost, because you keep the best one."),
            ("Games logged", h.games.to_string(), "Only games played with the app running have offers."),
        ]) {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 70.), Sense::hover());
            ui.painter().rect_filled(r, 10., PANEL);
            clipped_text(ui, r.min + vec2(14., 11.), label, reg(13.), DIM, r.width() - 24.);
            clipped_text(ui, r.min + vec2(14., 32.), &value, heavy(20.), TEXT, r.width() - 24.);
            resp.on_hover_text(hint);
        }
    });
    if h.matches.len() >= 2 {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.), Sense::hover());
        ui.painter().rect_filled(r, 10., PANEL);
        // newest 40, oldest on the left; the scale starts at 50 because low scores are rare
        let shown = &h.matches[h.matches.len().saturating_sub(40)..];
        let step = (r.width() - 24.) / (shown.len() - 1) as f32;
        let at = |i: usize| pos2(r.left() + 12. + step * i as f32, r.bottom() - 10. - 44. * ((shown[i] as f32 - 50.) / 50.).clamp(0., 1.));
        ui.painter().add(egui::Shape::line((0..shown.len()).map(at).collect(), Stroke::new(2.0_f32, ACCENT)));
        for i in 0..shown.len() {
            ui.painter().circle_filled(at(i), 3., ACCENT);
        }
        ui.colored_label(FAINT, "Draft score per game, oldest to newest");
    }
    if let Some((game, round, s)) = &h.worst {
        let champion = games.iter().find(|g| g.game_id == *game).map(|g| champion_name(meta, g.champion)).unwrap_or_default();
        ui.label(format!(
            "Biggest miss: {} over {} ({champion}, round {round}), {} lower",
            augment_name(meta, s.took),
            augment_name(meta, s.best),
            count(s.behind as u64, "place")
        ));
    }
    ui.colored_label(FAINT, "Win rate isn't everything: a card that completes a pair can be worth taking over a higher one.");
    advice_check(ui, &crate::draft::check(games.iter()));
}

/// Whether taking the advice goes together with winning. Says nothing until there are enough games.
fn advice_check(ui: &mut Ui, c: &crate::draft::Check) {
    use crate::draft::ENOUGH;
    section(ui, "Does the advice work for you?");
    let rate = |(n, won): (usize, usize)| if n > 0 { pct(won as f64 / n as f64) } else { "No games".into() };
    let gap = c.gap();
    split(ui, 10., &[1., 1.], |cols| {
        for (ui, (label, side)) in cols.iter_mut().zip([("Mostly took the strongest card", c.mostly), ("Often took something else", c.rarely)]) {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 74.), Sense::hover());
            ui.painter().rect_filled(r, 10., PANEL);
            clipped_text(ui, r.min + vec2(14., 11.), label, reg(13.), DIM, r.width() - 24.);
            let value = if gap.is_some() { rate(side) } else { format!("{} of {ENOUGH} games", side.0.min(ENOUGH)) };
            let at = clipped_text(ui, r.min + vec2(14., 32.), &value, heavy(20.), TEXT, r.width() - 24.);
            if gap.is_some() {
                clipped_text(ui, pos2(at.right() + 10., r.top() + 37.), &format!("won, {} games", side.0), reg(13.), DIM, r.right() - at.right() - 20.);
            } else {
                progress_bar(ui, Rect::from_min_max(pos2(r.left() + 14., r.bottom() - 13.), pos2(r.right() - 14., r.bottom() - 8.)), side.0 as f64 / ENOUGH as f64, FAINT);
            }
            resp.on_hover_text("Mostly means at least three offers in four. Games with fewer than two offers seen are left out.");
        }
    });
    let verdict = match gap {
        None => "There's an answer once you have enough games of both kinds.".into(),
        Some((d, luck)) if d.abs() <= luck => {
            format!("The difference is {:.0} points. Luck alone can make up to {:.0} with this many games, so it doesn't show anything yet.", d.abs() * 100., luck * 100.)
        }
        Some((d, _)) if d > 0. => format!("You win {:.0} points more often when you take the strongest cards. That's more than luck would explain.", d * 100.),
        Some((d, _)) => format!("You win {:.0} points less often when you take the strongest cards. Your own judgement is doing better than the list.", -d * 100.),
    };
    ui.label(verdict);
    let (n, expected, won) = c.drafts;
    if n > 0 {
        ui.label(format!("Going by the champions alone you'd win {expected:.1} of {}. You won {won}.", count(n as u64, "match")))
            .on_hover_text("Adds up the chance shown while each match loaded");
    }
}

/// Every offer of the match: the cards, what was taken and how good that was.
fn offers(ui: &mut Ui, images: &mut Images, game: &MatchRecord, meta: Option<&Meta>) -> Option<Hit> {
    if game.offers.is_empty() {
        return None;
    }
    let mut go = None;
    section_with(ui, "Offers", |ui| {
        if let Some(s) = crate::draft::match_score(game) {
            ui.label(RichText::new(format!("Draft score {s:.0}")).font(semi(14.)))
                .on_hover_text("100 means you always took the strongest card shown");
        }
    });
    let name = |id| augment_name(meta, id);
    for (index, offer) in game.offers.iter().enumerate() {
        let taken = offer.recorded.or(offer.picked);
        ui.push_id(index, |ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(20.);
                let round = if offer.round == 0 { "Bonus".into() } else { format!("Round {}", offer.round) };
                ui.label(RichText::new(round).font(semi(13.5)).color(DIM));
                match crate::draft::score(offer) {
                    Some(s) if s.behind == 0 => ui.colored_label(GOOD, "You took the strongest card"),
                    Some(s) => ui.colored_label(WARN, format!("{} was {} higher", name(s.best), count(s.behind as u64, "place"))),
                    None if taken.is_none() => ui.colored_label(FAINT, "Your pick wasn't seen"),
                    None => ui.label(""),
                };
            });
            let extra = taken.filter(|id| !offer.choices.iter().any(|c| c.0 == *id)).map(|id| (id, String::new()));
            let cards: Vec<_> = offer.choices.iter().cloned().chain(extra).collect();
            split(ui, 8., &vec![1.; cards.len().max(3)], |cols| {
                for (ui, (id, label)) in cols.iter_mut().zip(&cards) {
                    if pick_tile(ui, images, meta, *id, taken == Some(*id), label) {
                        go = Some(Hit::Augment(*id));
                    }
                }
            });
            let mut notes = vec![];
            if !offer.rerolled.is_empty() {
                notes.push(format!("Rerolled away: {}", offer.rerolled.iter().copied().map(name).collect::<Vec<_>>().join(", ")));
            }
            match (offer.picked, offer.recorded) {
                (Some(a), Some(b)) if a != b => notes.push(format!("The scanner read {}, League recorded {}", name(a), name(b))),
                (Some(_), None) => notes.push("League hasn't confirmed this pick".into()),
                _ => {}
            }
            if !notes.is_empty() {
                ui.label(RichText::new(notes.join(". ")).font(reg(12.5)).color(FAINT));
            }
            ui.add_space(4.);
        });
    }
    ui.colored_label(FAINT, "Places are from the statistics at the time you played.");
    go
}

fn report(
    ui: &mut Ui,
    images: &mut Images,
    game: &MatchRecord,
    log: Option<&crate::fights::Log>,
    all: &[MatchRecord],
    older: &[&MatchRecord],
    meta: Option<&Meta>,
    notice: &mut String,
) -> Option<Hit> {
    let mut go = None;
    let (result, ink) = if game.win { ("Victory", GOOD) } else { ("Defeat", BAD) };
    let (name, url) = entry(meta, Group::Champion, game.champion);
    ui.horizontal(|ui| {
        let resp = icon(ui, images.get(ui.ctx(), &url), 72., 9.).interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.on_hover_text(format!("Open {name}")).clicked() {
            go = Some(Hit::Champion(game.champion));
        }
        ui.add_space(6.);
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(RichText::new(&name).font(heavy(28.))).truncate());
                ui.label(RichText::new(result).font(heavy(22.)).color(ink));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Save image").on_hover_text("A result card to share").clicked() {
                        *notice = save_card(game, meta);
                    }
                });
            });
            let mut line = ago(game.created_ms);
            if game.duration_secs > 0 {
                line += &format!(", {}:{:02} long", game.duration_secs / 60, game.duration_secs % 60);
            }
            if !game.patch.is_empty() {
                line += &format!(", patch {}", game.patch);
            }
            ui.colored_label(DIM, line);
            if let Some(c) = game.chance {
                ui.colored_label(DIM, format!("The draft gave you a {:.0}% chance", c * 100.)).on_hover_text("Going by both teams' champions alone");
            }
        });
    });
    ui.add_space(6.);
    let dpm = game.dpm();
    let (label, delta, color) = match dpm.zip(game.prior_dpm(all)) {
        Some((now, (n, avg))) => {
            let title = if n == 1 { "Against your last game".into() } else { format!("Against your last {n}") };
            let sign = if now >= avg { "+" } else { "\u{2212}" };
            (title, format!("{sign}{} a minute", crate::facts::thousands((now - avg).abs().round() as u64)), if now >= avg { GOOD } else { BAD })
        }
        None => ("Against your average".into(), "First game".into(), DIM),
    };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 4., 66.), Sense::hover());
    ui.painter().rect_filled(r, 10., PANEL);
    for (frac, title, value, ink) in [
        (0., "K / D / A", format!("{} / {} / {}", game.kills, game.deaths, game.assists), TEXT),
        (0.24, "Damage", crate::facts::thousands(game.damage), TEXT),
        (0.45, "Damage a minute", dpm.map(|v| crate::facts::thousands(v.round() as u64)).unwrap_or_else(|| "Unknown".into()), TEXT),
        (0.68, label.as_str(), delta, color),
    ] {
        let at = pos2(r.left() + 14. + r.width() * frac, r.top() + 10.);
        let room = r.width() * 0.22;
        clipped_text(ui, at, title, reg(13.), DIM, room);
        clipped_text(ui, at + vec2(0., 20.), &value, heavy(18.), ink, room.max(r.right() - at.x - 200.));
    }

    if let Some(log) = log {
        fights::review(ui, images, log, game.duration_secs, meta);
    }

    section(ui, "Augments");
    if game.augments.is_empty() {
        ui.colored_label(DIM, "League didn't record any for this match.");
    } else {
        champions::tiles(ui, &game.augments, 170., 50., 8., |ui, r, id| {
            let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(r));
            if pick_tile(&mut cell, images, meta, *id, true, "") {
                go = Some(Hit::Augment(*id));
            }
        });
        if let Some(m) = meta {
            for pair in crate::combos::pairs(m, &game.augments).into_iter().filter(|p| p.complete) {
                ui.label(format!("Completed pair: {} + {} ({})", augment_name(meta, pair.have), augment_name(meta, pair.partner), pair.kind));
            }
            if crate::collection::jackpot(m, &game.augments) {
                ui.colored_label(GOOD, "Jackpot: two or more completed pairs");
            }
        }
        if !game.goal.is_empty() {
            let (n, missing) = crate::combos::progress(&game.goal, &game.augments);
            let missing: Vec<_> = missing.into_iter().map(|id| augment_name(meta, id)).collect();
            let rest = if missing.is_empty() { "complete".into() } else { format!("missing {}", missing.join(", ")) };
            ui.colored_label(DIM, format!("My set: {n} of {}, {rest}", game.goal.len()));
        }
    }

    section(ui, "Final items");
    if game.items.is_empty() {
        ui.colored_label(DIM, "League didn't record any for this match.");
    }
    item_strip(ui, images, meta, &game.items, 42.);
    if !game.suggested_core.is_empty() {
        ui.horizontal(|ui| {
            let bought = game.suggested_core.iter().filter(|id| game.items.contains(id)).count();
            ui.colored_label(DIM, format!("Suggested core, {bought} of {} bought", game.suggested_core.len()));
            item_strip(ui, images, meta, &game.suggested_core, 26.);
        });
    }

    go = offers(ui, images, game, meta).or(go);

    let prior: Vec<_> = older.iter().filter(|g| g.champion == game.champion).collect();
    if !prior.is_empty() || !game.challenge_gains.is_empty() {
        section(ui, "Also");
        if !prior.is_empty() {
            let avg = prior.iter().map(|g| g.damage as f64).sum::<f64>() / prior.len() as f64;
            let diff = game.damage as f64 - avg;
            let (word, n) = (if diff >= 0. { "more" } else { "less" }, crate::facts::thousands(diff.abs() as u64));
            let games = if prior.len() == 1 { "earlier game".into() } else { format!("{} earlier games", prior.len()) };
            ui.label(format!("{n} {word} damage than the average of your {games} on {name}"));
            if prior.iter().all(|g| g.damage < game.damage) {
                ui.colored_label(GOOD, format!("Your most damage on {name} so far"));
            }
        }
        for gain in &game.challenge_gains {
            ui.colored_label(GOOD, format!("Challenge progress: {gain}"));
        }
    }
    if !game.inventory.is_empty() {
        ui.add_space(10.);
        ui.push_id(("report", game.game_id), |ui| {
            ui.collapsing("Item timeline", |ui| {
                for (sec, items) in &game.inventory {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{:02}:{:02}", sec / 60, sec % 60)).font(semi(13.)).color(DIM));
                        item_strip(ui, images, meta, items, 28.);
                    });
                }
            });
        });
    }
    ui.add_space(16.);
    go
}

fn item_strip(ui: &mut Ui, images: &mut Images, meta: Option<&Meta>, items: &[u32], size: f32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        for id in items {
            let tex = images.get(ui.ctx(), &meta.map(|m| m.item_icon(*id)).unwrap_or_default());
            icon(ui, tex, size, 5.).on_hover_text(item_name(meta, *id));
        }
    });
}

#[test]
fn reports_and_insights_filter_the_same_games() {
    let mut meta = Meta::default();
    meta.champs.entry("1".into()).or_default().name_en = "Annie".into();
    meta.augs.entry("77".into()).or_default().name_en = "Eureka".into();
    let game:MatchRecord=serde_json::from_value(serde_json::json!({"game_id":10,"champion":1,"patch":"16.1","created_ms":10,"duration_secs":840,"win":true,"kills":4,"deaths":2,"assists":5,"damage":16000,"items":[],"augments":[77]})).unwrap();
    let records = [game.clone(), MatchRecord { game_id: 9, win: false, ..game }];
    let mut filter = Results { search: "EUREKA".into(), outcome: Some(true), ..Default::default() };
    assert_eq!(filter.filtered(&records, Some(&meta)), vec![&records[0]]);
    filter.view = View::Insights;
    filter.search = "  ann  ".into();
    assert_eq!(filter.filtered(&records, Some(&meta)), vec![&records[0]]);
    filter.patch = "16.2".into();
    assert!(filter.filtered(&records, Some(&meta)).is_empty());
    filter.patch.clear();
    filter.search = "Augment #77".into();
    assert_eq!(filter.filtered(&records, None).len(), 1);
}
