use super::*;
use crate::art::Word;
use crate::face::{reacts, Face, AYE, FEET};
use crate::facts::{Fact, Subject, Tone};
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

/// "17 / 4 / 22"
pub(super) fn kda(g: &MatchRecord) -> String {
    format!("{} / {} / {}", g.kills, g.deaths, g.assists)
}

/// How it went in a word, and how wide that is when a victory is this wide.
fn result(g: &MatchRecord, wide: f32) -> (Word, f32) {
    if g.win { (Word::Victory, wide) } else { (Word::Defeat, wide * 0.9) }
}

/// The champion's name, large, with the result under it.
pub(super) fn match_title(ui: &mut Ui, g: &MatchRecord, meta: Option<&Meta>) {
    ui.add(egui::Label::new(RichText::new(champion_name(meta, g.champion)).font(heavy(46.))).truncate());
    ui.horizontal(|ui| {
        let (word, wide) = result(g, 168.);
        let (r, _) = ui.allocate_exact_size(vec2(wide, 42.), Sense::hover());
        ui.painter().add(art::word(ui.ctx(), word, r.min - vec2(2., 3.), wide));
        ui.add_space(6.);
        when(ui, g);
    });
}

/// When a match was and how long it took.
fn when(ui: &mut Ui, g: &MatchRecord) {
    let mut line = ago(g.created_ms);
    if g.duration_secs > 0 {
        line += &format!(", {}:{:02} long", g.duration_secs / 60, g.duration_secs % 60);
    }
    if !g.patch.is_empty() {
        line += &format!(", patch {}", g.patch);
    }
    let glow = ui.painter().add(egui::Shape::Noop);
    let said = ui.add(egui::Label::new(RichText::new(line).font(reg(14.5)).color(DIM)).truncate());
    ui.painter().set(glow, shade(said.rect));
}

/// What the creature makes of a match: on fire after a win with six kills and assists for each death.
pub(super) fn mood_after(g: &MatchRecord) -> f64 {
    let score = (g.kills + g.assists) as f64 / g.deaths.max(1) as f64;
    match g.win {
        true if score >= 6. => 1.,
        true => AYE,
        false if score >= 4. => 0.35,
        false => 0.03,
    }
}

/// How it went, as large as anything gets. It lands when the report opens, and the creature has seen it.
fn outcome(ui: &mut Ui, g: &MatchRecord) {
    let ctx = ui.ctx().clone();
    let whole = (ui.available_width() * 0.42).clamp(230., 340.);
    let (word, wide) = result(g, whole);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), whole * Word::Victory.shape() + 10.), Sense::hover());
    let age = age_of(&ctx, "report", g.game_id);
    if age < 1.4 {
        ctx.request_repaint();
    }
    let middle = r.min + vec2(wide, wide * word.shape()) / 2. + vec2(-2., 6.);
    let light = if g.win { ACCENT.gamma_multiply(0.36) } else { BAD.gamma_multiply(0.26) };
    shine(&ctx, burst(middle, whole * 1.7, light, 0.));
    // light goes over the gold once it's down
    let lit = if g.win { ((age - 0.5) / 0.8).clamp(0., 1.) } else { 0. };
    ui.painter().add(art::landing(art::lit_word(&ctx, word, middle, wide, lit), middle, done(age, 0.05, 0.22)));
    let (side, line) = (whole * 0.32, r.top() + 6. + whole * 0.243);
    let still = pace(&ctx, 1.) == 0.;
    let (mood, up) = if still { (mood_after(g), 0.) } else { reacts(mood_after(g), age as f64 - 0.1) };
    let place = Rect::from_min_size(pos2(r.left() + whole + side * 0.2, line - side * (1. - FEET + up as f32)), vec2(side, side));
    // its hair sticks out at the top, until that scrolls away
    let (mut above, mut clip) = (ui.painter().clone(), ui.clip_rect());
    clip.min.y -= (r.top() - clip.top() + side * 0.6).clamp(0., side * 0.6);
    above.set_clip_rect(clip);
    above.add(art::creature(&ctx, "report", place, Face { mood, gaze: [-0.8, 0.1], asleep: false }));
}

/// The augments taken and the items at the end. Returns the augment that was clicked.
pub(super) fn haul(ui: &mut Ui, images: &mut Images, g: &MatchRecord, meta: Option<&Meta>) -> Option<u32> {
    let mut open = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        for id in &g.augments {
            let (r, resp) = ui.allocate_exact_size(vec2(46., 46.), Sense::click());
            let rarity = meta.and_then(|m| m.augs.get(&id.to_string())).and_then(|a| RARITIES.iter().position(|x| x.0 == a.rarity));
            aug_token(ui, r, images.get(ui.ctx(), &meta.and_then(|m| m.aug_icon(*id)).unwrap_or_default()), rarity);
            if resp.on_hover_text(augment_name(meta, *id)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                open = Some(*id);
            }
        }
        if !g.augments.is_empty() {
            ui.add_space(10.);
        }
        for id in &g.items {
            let tex = images.get(ui.ctx(), &meta.map(|m| m.item_icon(*id)).unwrap_or_default());
            icon(ui, tex, 46., 6.).on_hover_text(item_name(meta, *id));
        }
    });
    open
}

/// Matches as a path, oldest first: a win takes it up, a loss down. On the left is how far ahead or
/// behind that gets you. Returns the one that was clicked.
pub(super) fn form_path(ui: &mut Ui, images: &mut Images, games: &[&MatchRecord], meta: Option<&Meta>, height: f32) -> Option<u64> {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    ui.painter().rect_filled(r, ROUND, CARD);
    let mut at = 0i32;
    let steps: Vec<(&MatchRecord, i32)> = games.iter().rev().map(|g| {
        at += if g.win { 1 } else { -1 };
        (*g, at)
    }).collect();
    let face = 32_f32.min((r.width() - 40.) / games.len().max(1) as f32 - 3.).max(14.);
    // room for the scale on the left and the line that explains it underneath
    const SCALE: f32 = 62.;
    let area = Rect::from_min_max(r.min + vec2(SCALE, 0.), r.max - vec2(0., 24.));
    let plot = area.shrink2(vec2(14. + face / 2., 12. + face / 2.));
    let (low, high) = steps.iter().fold((0, 0), |(a, b), s| (a.min(s.1), b.max(s.1)));
    // a few matches keep the same slope as many
    let rise = (plot.height() / (high - low).max(1) as f32).min(20.);
    let middle = (high + low) as f32 / 2.;
    let y = |v: i32| plot.center().y - (v as f32 - middle) * rise;
    let gap = if steps.len() > 1 { (plot.width() / (steps.len() - 1) as f32).min(90.) } else { 0. };
    let x = |i: usize| plot.right() - gap * (steps.len() - 1 - i) as f32;
    let grown = opening(ui.ctx(), 0.4);
    let place = |i: usize, v: i32| pos2(x(i), egui::lerp(y(0)..=y(v), grown));
    // not so close to the middle that the words run into each other
    let ends = [high, low].into_iter().filter(|v| (y(*v) - y(0)).abs() >= 16.);
    for v in ends.chain([0]) {
        let word = match v {
            0 => "Even".into(),
            1.. => format!("{v} up"),
            _ => format!("{} down", -v),
        };
        text_at(ui, pos2(area.left() - 6., y(v)), Align2::RIGHT_CENTER, &word, semi(12.5), DIM);
        ui.painter().extend(egui::Shape::dashed_line(&[pos2(area.left() + 4., y(v)), pos2(r.right() - 16., y(v))], Stroke::new(1_f32, if v == 0 { FAINT } else { BORDER }), 5., 5.));
    }
    clipped_text(ui, pos2(r.left() + 16., r.bottom() - 25.), "How many wins you're up or down, oldest match to latest.", reg(12.5), DIM, r.width() - 32.);
    for (i, pair) in steps.windows(2).enumerate() {
        let ink = if pair[1].0.win { GOOD } else { BAD };
        ui.painter().line_segment([place(i, pair[0].1), place(i + 1, pair[1].1)], Stroke::new(4_f32, ink));
    }
    let mut open = None;
    for (i, (g, v)) in steps.iter().enumerate() {
        let c = place(i, *v);
        let resp = ui.interact(Rect::from_center_size(c, vec2(face + 4., face + 4.)), ui.id().with(("path", g.game_id)), Sense::click());
        let size = face + if resp.hovered() { 6. } else { 0. };
        ui.painter().rect_filled(Rect::from_center_size(c, vec2(size + 6., size + 6.)), size * 0.2 + 2., if g.win { GOOD } else { BAD });
        let (name, url) = entry(meta, Group::Champion, g.champion);
        paint_icon(ui, Rect::from_center_size(c, vec2(size, size)), images.get(ui.ctx(), &url), size * 0.14);
        let result = if g.win { "Won" } else { "Lost" };
        let tip = format!("{result} on {name}, {}\n{}, {} damage\nOpen the report", ago(g.created_ms), kda(g), crate::facts::thousands(g.damage));
        if resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            open = Some(g.game_id);
        }
    }
    open
}

/// What stands out in these games, in as many columns as fit.
fn fact_cards(ui: &mut Ui, images: &mut Images, facts: &[Fact], meta: Option<&Meta>) {
    champions::tiles(ui, facts, 250., 104., 10., |ui, r, fact| {
        let color = match fact.tone {
            Tone::Good => GOOD,
            Tone::Bad => BAD,
            Tone::Neutral => TEXT,
        };
        ui.painter().rect_filled(r, ROUND, CARD);
        let inner = r.shrink2(vec2(14., 11.));
        // who or what it's about, the first in front
        let (side, step) = (38., 30.);
        for (i, of) in fact.of.iter().enumerate().rev() {
            let at = Rect::from_min_size(pos2(inner.right() - side - step * i as f32, inner.top()), vec2(side, side));
            match of {
                Subject::Champion(id) => {
                    ui.painter().rect_filled(at.expand(2.), INNER + 2., CARD);
                    paint_icon(ui, at, images.get(ui.ctx(), &entry(meta, Group::Champion, *id).1), INNER);
                }
                Subject::Augment(id) => {
                    let rarity = meta.and_then(|m| m.augs.get(&id.to_string())).and_then(|a| RARITIES.iter().position(|x| x.0 == a.rarity));
                    aug_token(ui, at, images.get(ui.ctx(), &meta.and_then(|m| m.aug_icon(*id)).unwrap_or_default()), rarity);
                }
            }
        }
        let room = inner.width() - if fact.of.is_empty() { 0. } else { side + step * (fact.of.len() - 1) as f32 + 10. };
        clipped_text(ui, inner.min, &fact.title, semi(13.), DIM, room);
        clipped_text(ui, inner.min + vec2(0., 19.), &fact.value, heavy(22.), color, room);
        let detail = ui.painter().layout(fact.detail.clone(), reg(12.5), TEXT, inner.width());
        ui.painter().galley(inner.min + vec2(0., 50.), detail, TEXT);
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
        page(ctx, |ui| {
            let status = if status.is_empty() { "Open League to add new matches" } else { &status };
            ui.horizontal(|ui| {
                title(ui, "Match history");
                ui.add_space(12.);
                if !self.history_records.is_empty() {
                    segmented(ui, &mut self.results.view, &[(View::Reports, "Reports"), (View::Insights, "Insights")]);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, "Refresh").clicked() {
                        let _ = self.tx.send(Msg::Ui(UiCmd::SyncHistory));
                    }
                    let glow = ui.painter().add(egui::Shape::Noop);
                    let said = ui.add(egui::Label::new(RichText::new(status).font(reg(13.)).color(DIM)).truncate());
                    ui.painter().set(glow, shade(said.rect));
                    said.on_hover_text(status);
                });
            });
            if !self.history_error.is_empty() {
                ui.colored_label(BAD, &self.history_error);
            }
            if self.history_records.is_empty() {
                empty_state(ui, None, "No Mayhem matches yet", "Open League to load your last 40 matches. New results are added after each game.");
                return;
            }
            ui.add_space(8.);
            match self.results.view {
                View::Insights => {
                    self.results.filters(ui, &self.history_records, None);
                    ui.add_space(4.);
                    let games: Vec<_> = self.results.filtered(&self.history_records, meta).into_iter().cloned().collect();
                    if games.is_empty() {
                        empty_state(ui, Some(0.1), "No matching games", "Clear the filters to see all saved games.");
                        return;
                    }
                    page_scroll(ui, "result-analysis", |ui| go = self.insights(ui, &games, meta));
                }
                View::Reports => go = self.reports(ui, meta),
            }
        });
        if let Some(hit) = go {
            self.open_hit(hit);
        }
    }

    /// The matches on the left, the chosen one on the right.
    fn reports(&mut self, ui: &mut Ui, meta: Option<&Meta>) -> Option<Hit> {
        let mut go = None;
        let size = ui.available_size();
        let left = (size.x * 0.3).clamp(290., 390.);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 24.;
            let mut chosen = None;
            ui.allocate_ui_with_layout(vec2(left, size.y), Layout::top_down(Align::Min), |ui| {
                ui.set_width(left);
                ui.spacing_mut().item_spacing = vec2(8., 6.);
                if self.results.filters(ui, &self.history_records, Some(left - 6.)) {
                    self.report_id = None;
                }
                ui.add_space(4.);
                let games = self.results.filtered(&self.history_records, meta);
                if games.is_empty() {
                    ui.colored_label(DIM, "No match fits these filters.");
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
                let focus = std::mem::take(&mut self.results.focus);
                idx = match_list(ui, &mut self.images, &games, meta, idx, focus).unwrap_or(idx);
                self.report_id = (idx != 0).then_some(games[idx].game_id);
                chosen = Some((idx, games[idx].game_id, games[idx].champion));
            });
            ui.allocate_ui_with_layout(ui.available_size(), Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                let Some((idx, id, champion)) = chosen else {
                    empty_state(ui, Some(0.1), "No matching games", "Clear the filters to see all saved games.");
                    return;
                };
                self.load_fights(id);
                let art = meta.is_some_and(|m| self.behind(m, champion, 0.8));
                set_words(ui.ctx(), ui.max_rect().left());
                let games = self.results.filtered(&self.history_records, meta);
                self.mark.about(mood_after(games[idx]));
                let log = self.fight_logs.get(&id).and_then(|l| l.as_ref());
                let mut share = None;
                page_scroll(ui, &format!("report-{id}"), |ui| {
                    go = report(ui, &mut self.images, games[idx], log, &self.history_records, &games[idx + 1..], meta, art, &mut share);
                });
                if let Some(card) = share {
                    self.share(card);
                }
            });
        });
        go
    }

    fn insights(&mut self, ui: &mut Ui, games: &[MatchRecord], meta: Option<&Meta>) -> Option<Hit> {
        let mut go = None;
        if let Some((meta, main)) = meta.zip(history::summarize(games, Group::Champion).first().map(|r| r.0)) {
            self.behind(meta, main, 0.5);
        }
        ui.add_space(6.);
        let won = totals(ui, games);
        // ten points either way is all it takes
        self.mark.about((0.5 + (won - 0.5) * 5.).clamp(0.05, 1.));
        ui.add_space(8.);
        let latest: Vec<_> = games.iter().take(40).collect();
        if let Some(id) = form_path(ui, &mut self.images, &latest, meta, 170.) {
            self.report_id = Some(id);
            self.results.view = View::Reports;
            self.results.focus = true;
        }
        if games.len() > 1 {
            let which = if games.len() > 40 { "Your last 40 matches".to_string() } else { format!("All {} matches", games.len()) };
            ui.colored_label(FAINT, format!("{which}. Click one for its report."));
        }
        section(ui, "Highlights");
        let items = self.data.items_cached();
        if items.is_none() {
            self.data.load_async("items".into(), |d| d.items().map(|_| ()), repaint);
        }
        let facts = crate::facts::facts(games, meta, items.as_deref());
        if facts.is_empty() {
            ui.colored_label(DIM, "Play more games to reveal patterns for this selection.");
        } else {
            fact_cards(ui, &mut self.images, &facts, meta);
        }
        draft_habits(ui, games, meta);
        for g in games {
            self.load_fights(g.game_id);
        }
        let logs = games.iter().filter_map(|g| self.fight_logs.get(&g.game_id)?.as_ref());
        fights::habits(ui, &crate::fights::habits(logs));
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
            ui.painter().rect_filled(r, ROUND, if hit.is_some() && resp.hovered() { CARD_HI } else { CARD });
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
}

#[derive(Default)]
pub(super) struct Results {
    search: String,
    patch: String,
    outcome: Option<bool>,
    view: View,
    focus: bool,
}

impl Results {
    /// Opens a sub-page: 0 reports, 1 insights.
    pub(super) fn show(&mut self, page: usize) {
        self.view = [View::Reports, View::Insights][page.min(1)];
    }

    /// Only matches with this in them.
    pub(super) fn find(&mut self, text: &str) {
        self.search = text.into();
    }

    /// The sub-page that's open, numbered the same way.
    pub(super) fn page(&self) -> usize {
        self.view as usize
    }

    /// Search, result and patch: in a row, or stacked when `narrow` says how wide they may be.
    fn filters(&mut self, ui: &mut Ui, records: &[MatchRecord], narrow: Option<f32>) -> bool {
        let before = (self.search.clone(), self.patch.clone(), self.outcome);
        const HINT: &str = "Champion, item or augment";
        if let Some(w) = narrow {
            search_box(ui, &mut self.search, HINT, w);
        }
        ui.horizontal(|ui| {
            if narrow.is_none() {
                search_box(ui, &mut self.search, HINT, 260.);
            }
            let start = ui.cursor().left();
            segmented(ui, &mut self.outcome, &[(None, "All"), (Some(true), "Wins"), (Some(false), "Losses")]);
            let label = if self.patch.is_empty() { "All patches".to_string() } else { format!("Patch {}", self.patch) };
            let w = narrow.map_or(130., |w| w - (ui.cursor().left() - start));
            dropdown(ui, "patch", &label, w, |ui| {
                ui.selectable_value(&mut self.patch, String::new(), "All patches");
                let mut seen = std::collections::HashSet::new();
                for g in records {
                    if !g.patch.is_empty() && seen.insert(&g.patch) {
                        ui.selectable_value(&mut self.patch, g.patch.clone(), &g.patch);
                    }
                }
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
        ui.painter().rect_filled(Rect::from_min_max(r.min, pos2(x, r.bottom())), 2., GOOD);
    }
    if wr < 1. {
        ui.painter().rect_filled(Rect::from_min_max(pos2(x, r.top()), r.max), 2., BAD);
    }
}

/// How these games went, in four numbers.
/// Returns the part of them that was won.
fn totals(ui: &mut Ui, games: &[MatchRecord]) -> f64 {
    let mut t = Summary::default();
    for g in games {
        t.add(g);
    }
    let n = t.games.max(1) as f64;
    let mean = |v: u64| format!("{:.1}", v as f64 / n);
    figures(
        ui,
        &[
            (champions::won_lost(t), TEXT, "record".into(), String::new()),
            (pct(t.win_rate()), wr_color(t.win_rate() - 0.5), "win rate".into(), String::new()),
            (format!("{} / {} / {}", mean(t.kills), mean(t.deaths), mean(t.assists)), TEXT, "kills, deaths, assists a game".into(), String::new()),
            (crate::facts::thousands((t.damage as f64 / n).round() as u64), TEXT, "damage a game".into(), String::new()),
        ],
    );
    t.win_rate()
}

/// Games played one after another, as ranges; `games` is newest first.
fn sessions(games: &[&MatchRecord]) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = vec![];
    for (i, g) in games.iter().enumerate() {
        let ended = g.created_ms + g.duration_secs * 1000;
        match out.last_mut() {
            Some(s) if games[i - 1].created_ms.saturating_sub(ended) <= crate::collection::BREAK_MS => s.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

/// Every match under the session it was played in. Returns the one that was clicked.
fn match_list(ui: &mut Ui, images: &mut Images, games: &[&MatchRecord], meta: Option<&Meta>, idx: usize, focus: bool) -> Option<usize> {
    const HEAD: f32 = 34.;
    const ROW: f32 = 66.;
    let groups = sessions(games);
    let place = |i: usize| groups.iter().take_while(|s| s.start <= i).count() as f32 * HEAD + i as f32 * ROW;
    let mut list = ScrollArea::vertical().id_salt("match-list").auto_shrink([false, false]);
    if focus {
        // keep a couple of newer games in view above the chosen one
        list = list.vertical_scroll_offset((place(idx) - 2. * ROW - HEAD).max(0.));
    }
    let mut clicked = None;
    list.show_viewport(ui, |ui, view| {
        ui.set_height(groups.len() as f32 * HEAD + games.len() as f32 * ROW + 16.);
        let area = ui.max_rect();
        let row = |y: f32, h: f32| Rect::from_min_size(area.min + vec2(0., y), vec2(area.width() - 6., h));
        let seen = |y: f32, h: f32| y + h > view.top() && y < view.bottom();
        for s in &groups {
            let y = place(s.start) - HEAD;
            if seen(y, HEAD) {
                let r = row(y, HEAD);
                let won = games[s.clone()].iter().filter(|g| g.win).count();
                text_at(ui, r.left_bottom() + vec2(2., -8.), Align2::LEFT_BOTTOM, &ago(games[s.start].created_ms), semi(14.), TEXT);
                text_at(ui, r.right_bottom() + vec2(-2., -8.), Align2::RIGHT_BOTTOM, &format!("{won} won, {} lost", s.len() - won), reg(13.), DIM);
            }
            for i in s.clone() {
                let y = place(i);
                if seen(y, ROW) && match_row(ui, images, row(y, ROW - 4.), games[i], meta, i == idx) {
                    clicked = Some(i);
                }
            }
        }
    });
    clicked
}

fn match_row(ui: &mut Ui, images: &mut Images, r: Rect, g: &MatchRecord, meta: Option<&Meta>, selected: bool) -> bool {
    let resp = ui.interact(r, ui.id().with(("match", g.game_id)), Sense::click());
    let (name, url) = entry(meta, Group::Champion, g.champion);
    let (word, ink) = if g.win { ("Won", GOOD) } else { ("Lost", BAD) };
    ui.painter().rect_filled(r, ROUND, if selected || resp.hovered() { CARD_HI } else { CARD });
    let edge = egui::Rounding { nw: ROUND, sw: ROUND, ..Default::default() };
    ui.painter().rect_filled(r.with_max_x(r.left() + if selected { 6. } else { 4. }), edge, ink);
    paint_icon(ui, Rect::from_center_size(pos2(r.left() + 37., r.center().y), vec2(44., 44.)), images.get(ui.ctx(), &url), INNER);
    let (x, right) = (r.left() + 69., r.right() - 12.);
    let score = text_at(ui, pos2(right, r.top() + 10.), Align2::RIGHT_TOP, &kda(g), semi(14.), TEXT);
    clipped_text(ui, pos2(x, r.top() + 8.), &name, semi(15.5), TEXT, score.left() - x - 8.);
    let word = text_at(ui, pos2(x, r.top() + 34.), Align2::LEFT_TOP, word, semi(13.), ink);
    let time = format!("{}:{:02}", g.duration_secs / 60, g.duration_secs % 60);
    let time = text_at(ui, pos2(word.right() + 8., r.top() + 34.), Align2::LEFT_TOP, &time, reg(13.), DIM);
    let fit = ((right - time.right() - 8.) / 24.).max(0.) as usize;
    for (i, id) in g.augments.iter().take(fit.min(6)).rev().enumerate() {
        if let Some(tex) = images.get(ui.ctx(), &meta.and_then(|m| m.aug_icon(*id)).unwrap_or_default()) {
            paint_icon(ui, Rect::from_center_size(pos2(right - 11. - 24. * i as f32, r.top() + 43.), vec2(22., 22.)), Some(tex), 0.);
        }
    }
    let tip = format!("{}, {} damage", ago(g.created_ms), crate::facts::thousands(g.damage));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked()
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
    figures(
        ui,
        &[
            (score, TEXT, "draft score".into(), "100 means always taking the strongest card shown. The change compares the newer half of these games with the older half.".into()),
            (format!("{} of {}", h.took_best, h.offers), TEXT, "took the strongest".into(), "Ranked by win rate for your champion and round when it was offered.".into()),
            (format!("{} of {}", h.rerolls, h.offers * 2), TEXT, "free rerolls used".into(), "Two cards per offer can be rerolled at no cost, because you keep the best one.".into()),
            (h.games.to_string(), TEXT, if h.games == 1 { "game logged".into() } else { "games logged".into() }, "Only games played with the app running have offers.".into()),
        ],
    );
    if h.matches.len() >= 2 {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.), Sense::hover());
        ui.painter().rect_filled(r, ROUND, CARD);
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
            ui.painter().rect_filled(r, ROUND, CARD);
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

/// The letter and place an augment had when it was offered: "S 3/160".
pub(super) fn had(g: &MatchRecord, id: u32) -> &str {
    g.offers.iter().rev().flat_map(|o| &o.choices).find(|c| c.0 == id).map_or("", |c| &c.1)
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
                let round = if offer.build.is_empty() { round } else { format!("{round}, {}", crate::builds::name(&offer.build)) };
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
    art: bool,
    share: &mut Option<share::Card>,
) -> Option<Hit> {
    let mut go = None;
    let (name, url) = entry(meta, Group::Champion, game.champion);
    ui.add_space(4.);
    outcome(ui, game);
    ui.horizontal(|ui| {
        if !art {
            icon(ui, images.get(ui.ctx(), &url), 62., ROUND);
            ui.add_space(6.);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            ui.add(egui::Label::new(RichText::new(&name).font(heavy(40.))).truncate());
            when(ui, game);
        });
    });
    ui.add_space(8.);
    let minute = |v: f64| crate::facts::thousands(v.abs().round() as u64);
    let dpm = game.dpm();
    let mut list = vec![
        (kda(game), TEXT, "kills, deaths, assists".to_string(), String::new()),
        (crate::facts::thousands(game.damage), TEXT, "damage".into(), dpm.map_or(String::new(), |v| format!("{} a minute", minute(v)))),
    ];
    if let Some((now, (n, avg))) = dpm.zip(game.prior_dpm(all)) {
        let sign = if now >= avg { "+" } else { "\u{2212}" };
        let what = if n == 1 { "damage a minute, against your last game".into() } else { format!("damage a minute, against your last {n}") };
        list.push((format!("{sign}{}", minute(now - avg)), if now >= avg { GOOD } else { BAD }, what, String::new()));
    }
    if let Some(c) = game.chance {
        list.push((format!("{:.0}%", c * 100.), TEXT, "chance from the draft".into(), "Going by both teams' champions alone".into()));
    }
    figures(ui, &list);
    ui.add_space(6.);
    ui.horizontal(|ui| {
        if button(ui, "Champion page").on_hover_text(format!("Open {name}")).clicked() {
            go = Some(Hit::Champion(game.champion));
        }
        if button(ui, "Share").on_hover_text("A picture of this match, to paste anywhere").clicked() {
            *share = Some(share::Card::of_match(game, meta, art));
        }
    });

    section(ui, "Augments");
    if game.augments.is_empty() {
        ui.colored_label(DIM, "League didn't record any for this match.");
    } else {
        champions::tiles(ui, &game.augments, 190., 50., 8., |ui, r, id| {
            let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(r));
            if pick_tile(&mut cell, images, meta, *id, true, had(game, *id)) {
                go = Some(Hit::Augment(*id));
            }
        });
        if let Some(m) = meta {
            for pair in crate::combos::pairs(m, &game.augments).into_iter().filter(|p| p.complete) {
                ui.label(format!("Completed pair: {} + {} ({})", augment_name(meta, pair.have), augment_name(meta, pair.partner), pair.kind));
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
    if let Some(log) = log {
        fights::review(ui, images, log, game.duration_secs, meta);
    }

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

#[test]
fn a_long_break_starts_a_new_session() {
    let game = |minute: u64| MatchRecord { created_ms: minute * 60_000, duration_secs: 1200, ..Default::default() };
    // 90 minutes after a game of 20 is the same evening, 91 isn't
    let games = [game(1_000), game(890), game(860), game(749), game(20)];
    assert_eq!(sessions(&games.iter().collect::<Vec<_>>()), [0..3, 3..4, 4..5]);
    assert!(sessions(&[]).is_empty());
}
