use super::*;
use crate::facts::{Fact, Tone};
use crate::history::{self, Group, MatchRecord, Summary};

fn ago(created: u64) -> String {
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
fn champion_name(meta: Option<&Meta>, id: u32) -> String {
    meta.and_then(|m| m.champs.get(&id.to_string()))
        .map(|c| c.name_en.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Champion #{id}"))
}
fn augment_name(meta: Option<&Meta>, id: u32) -> String {
    meta.and_then(|m| m.augs.get(&id.to_string()))
        .map(|a| a.name_en.clone())
        .filter(|s| !s.is_empty())
        .or_else(|| crate::draft::known_name(id).map(String::from))
        .unwrap_or_else(|| format!("Augment #{id}"))
}

/// Highlight cards in as many equal columns as fit.
fn fact_cards(ui: &mut Ui, facts: &[Fact]) {
    let gap = 10.0;
    let avail = ui.available_width();
    let cols = ((avail + gap) / (250.0 + gap)).floor().max(1.0) as usize;
    let width = ((avail - gap * (cols - 1) as f32) / cols as f32).floor();
    for row in facts.chunks(cols) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for fact in row {
                let color = match fact.tone {
                    Tone::Good => GOOD,
                    Tone::Bad => BAD,
                    Tone::Neutral => ACCENT,
                };
                let resp = egui::Frame::none()
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(Margin { left: 16.0, right: 12.0, top: 10.0, bottom: 10.0 })
                    .show(ui, |ui| {
                        ui.set_width(width - 30.0);
                        ui.set_min_height(84.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.label(RichText::new(fact.title.to_uppercase()).font(semi(11.5)).color(DIM));
                            ui.label(RichText::new(&fact.value).font(bold(20.0)).color(color));
                            ui.label(RichText::new(&fact.detail).font(reg(12.5)));
                        });
                    })
                    .response;
                let r = resp.rect;
                ui.painter().rect_filled(
                    Rect::from_min_max(r.left_top() + vec2(1.0, 8.0), pos2(r.left() + 4.0, r.bottom() - 8.0)),
                    Rounding::same(1.5),
                    color,
                );
            }
        });
        ui.add_space(gap - ui.spacing().item_spacing.y);
    }
    ui.label(
        RichText::new(
            "Highlights only appear once a pattern has enough games behind it. They describe your games, not what causes wins.",
        )
        .font(reg(12.0))
        .color(FAINT),
    );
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

    pub(super) fn tab_history(&mut self, ctx: &egui::Context, meta: Option<&Meta>) {
        let status = self.load_history(true);
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
            let status = if status.is_empty() { "Local history   ·   Open League to sync" } else { &status };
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
                    "Open League to check your last 40 matches. New results sync after each game.",
                );
                return;
            }
            ui.add_space(6.);
            if self.results.controls(ui, &self.history_records) {
                self.report_id = None;
                self.results.notice.clear();
            }
            if self.results.view == View::Practice {
                ui.add_space(10.);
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
            ui.add_space(6.);
            if let Some(id) = summary_strip(ui, &games, meta) {
                self.report_id = Some(id);
                self.results.view = View::Reports;
                self.results.focus = true;
                self.results.notice.clear();
            }
            ui.add_space(8.);
            if self.results.view == View::Insights {
                let games: Vec<_> = games.into_iter().cloned().collect();
                page_scroll(ui, "result-analysis", |ui| {
                    ui.heading("Highlights");
                    let items = self.data.items_cached();
                    if items.is_none() {
                        self.data.load_async("items".into(), |d| d.items().map(|_| ()), repaint);
                    }
                    let facts = crate::facts::facts(&games, meta, items.as_deref());
                    if facts.is_empty() {
                        ui.colored_label(DIM, "Play more games to reveal patterns for this selection.");
                    } else {
                        fact_cards(ui, &facts);
                    }
                    draft_habits(ui, &games, meta);
                    ui.add_space(12.);
                    ui.horizontal(|ui| {
                        ui.heading("Most played");
                        for (group, label) in [(Group::Champion, "Champions"), (Group::Augment, "Augments"), (Group::Item, "Items")] {
                            ui.selectable_value(&mut self.history_group, group, label);
                        }
                    });
                    ui.small("Top 20 by games played. Small samples can skew win rates.");
                    let rows = history::summarize(&games, self.history_group);
                    if rows.is_empty() {
                        ui.label("No data recorded for this selection.");
                    }
                    for (id, s) in rows.into_iter().take(20) {
                        let (name, url) = entry(meta, self.history_group, id);
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::hover());
                        ui.painter().rect_filled(r, 8., CARD);
                        paint_icon(ui, Rect::from_min_size(r.min + vec2(8., 6.), vec2(32., 32.)), self.images.get(ctx, &url), 6.);
                        clipped_text(ui, r.min + vec2(52., 12.), &name, semi(15.), TEXT, r.width() * 0.43 - 60.);
                        let mid = r.center().y;
                        text_at(
                            ui,
                            pos2(r.left() + r.width() * 0.44, mid),
                            Align2::LEFT_CENTER,
                            &format!("{} games    ·    {}W   {}L", s.games, s.wins, s.games - s.wins),
                            reg(14.),
                            DIM,
                        );
                        split_bar(
                            ui,
                            Rect::from_center_size(pos2(r.right() - r.width() * 0.2, mid), vec2(r.width() * 0.2, 7.)),
                            s.win_rate(),
                        );
                        text_at(
                            ui,
                            pos2(r.right() - 16., mid),
                            Align2::RIGHT_CENTER,
                            &pct(s.win_rate()),
                            bold(15.),
                            wr_color(s.win_rate() - 0.5),
                        );
                    }
                });
                return;
            }
            let mut idx = games.iter().position(|g| Some(g.game_id) == self.report_id).unwrap_or(0);
            let size = ui.available_size();
            let left = (size.x * 0.32).clamp(310., 425.);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(vec2(left, size.y), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(left);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Matches").font(bold(18.)));
                        ui.small(format!("{} of {}", idx + 1, games.len()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let old = idx;
                            if ui.add_enabled(idx + 1 < games.len(), egui::Button::new("Older")).clicked() {
                                idx += 1;
                            }
                            if ui.add_enabled(idx > 0, egui::Button::new("Newer")).clicked() {
                                idx -= 1;
                            }
                            if idx != old {
                                self.results.focus = true;
                            }
                        });
                    });
                    let mut list = ScrollArea::vertical().id_salt("match-list").auto_shrink([false, false]);
                    if std::mem::take(&mut self.results.focus) {
                        list = list.vertical_scroll_offset(idx as f32 * (68. + ui.spacing().item_spacing.y));
                    }
                    list.show_rows(ui, 68., games.len(), |ui, range| {
                        for i in range {
                            if match_row(ui, &mut self.images, games[i], meta, i == idx) {
                                idx = i;
                            }
                        }
                    });
                });
                let game = games[idx];
                let selected = (idx != 0).then_some(game.game_id);
                if self.report_id != selected {
                    self.results.notice.clear();
                    self.report_id = selected;
                }
                ui.allocate_ui_with_layout(ui.available_size(), Layout::top_down(Align::Min), |ui| {
                    page_scroll(ui, &format!("report-{}", game.game_id), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if game.game_id == self.history_records[0].game_id {
                                    "Latest report"
                                } else {
                                    "Match report"
                                })
                                .font(bold(18.)),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("Save result card").clicked() {
                                    self.results.notice = save_card(game, meta);
                                }
                                if idx > 0 && ui.button("Latest").clicked() {
                                    self.report_id = None;
                                    self.results.focus = true;
                                    self.results.notice.clear();
                                }
                            });
                        });
                        if !self.results.notice.is_empty() {
                            ui.small(&self.results.notice);
                        }
                        report(ui, &mut self.images, game, &self.history_records, &games[idx + 1..], meta);
                    });
                });
            });
        });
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
    notice: String,
    focus: bool,
}

impl Results {
    fn controls(&mut self, ui: &mut Ui, records: &[MatchRecord]) -> bool {
        let before = (self.search.clone(), self.patch.clone(), self.outcome);
        ui.horizontal_wrapped(|ui| {
            for (view, label) in [(View::Reports, "Reports"), (View::Insights, "Insights"), (View::Practice, "Practice")] {
                ui.selectable_value(&mut self.view, view, label);
            }
            if self.view == View::Practice {
                return;
            }
            ui.separator();
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Champion, item or augment").desired_width(215.));
            egui::ComboBox::from_id_salt("patch")
                .width(108.)
                .selected_text(if self.patch.is_empty() { "All patches" } else { &self.patch })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.patch, String::new(), "All patches");
                    let mut seen = std::collections::HashSet::new();
                    for g in records {
                        if !g.patch.is_empty() && seen.insert(&g.patch) {
                            ui.selectable_value(&mut self.patch, g.patch.clone(), &g.patch);
                        }
                    }
                });
            for (value, label) in [(None, "All"), (Some(true), "Wins"), (Some(false), "Losses")] {
                ui.selectable_value(&mut self.outcome, value, label);
            }
            if (!self.search.is_empty() || !self.patch.is_empty() || self.outcome.is_some()) && ui.small_button("Clear").clicked() {
                self.search.clear();
                self.patch.clear();
                self.outcome = None;
            }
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
    let mut selected = None;
    let mut total = Summary::default();
    for g in games {
        total.add(g);
    }
    let n = total.games as f64;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 82.), Sense::hover());
    ui.painter().rect_filled(r, 12., PANEL);
    let x = |frac: f32| r.left() + r.width() * frac;
    for (frac, label, value, color) in [
        (0., "Record", format!("{}W   {}L", total.wins, total.games - total.wins), TEXT),
        (0.18, "Win rate", pct(total.win_rate()), wr_color(total.win_rate() - 0.5)),
        (
            0.34,
            "Avg. K / D / A",
            format!("{:.1} / {:.1} / {:.1}", total.kills as f64 / n, total.deaths as f64 / n, total.assists as f64 / n),
            TEXT,
        ),
        (0.57, "Avg. damage", crate::facts::thousands((total.damage as f64 / n).round() as u64), PINK),
        (0.75, "Recent form", String::new(), DIM),
    ] {
        let left = x(frac) + 18.;
        if frac > 0. {
            ui.painter().vline(x(frac), r.top() + 16. ..=r.bottom() - 16., Stroke::new(1_f32, BORDER));
        }
        text_at(ui, pos2(left, r.top() + 13.), Align2::LEFT_TOP, label, semi(13.), DIM);
        text_at(ui, pos2(left, r.top() + 34.), Align2::LEFT_TOP, &value, bold(21.), color);
    }
    split_bar(ui, Rect::from_min_size(pos2(r.left() + 18., r.bottom() - 14.), vec2(r.width() * 0.18 - 36., 4.)), total.win_rate());
    let w = ((r.width() * 0.25 - 36.) / 10.).min(26.);
    for (i, g) in games.iter().take(10).enumerate() {
        let tile = Rect::from_min_size(pos2(x(0.75) + 18. + i as f32 * w, r.top() + 36.), vec2(w - 3., 24.));
        let ink = if g.win { GOOD } else { BAD };
        ui.painter().rect_filled(tile, 4., ink.linear_multiply(0.16));
        text_at(ui, tile.center(), Align2::CENTER_CENTER, if g.win { "W" } else { "L" }, bold(12.), ink);
        let resp =
            ui.interact(tile, ui.id().with(("form", g.game_id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            ui.painter().rect_stroke(tile, 4., Stroke::new(1_f32, ink));
        }
        if resp.on_hover_text(format!("{} · {} · Open report", champion_name(meta, g.champion), ago(g.created_ms))).clicked() {
            selected = Some(g.game_id);
        }
    }
    selected
}

fn match_row(ui: &mut Ui, images: &mut Images, g: &MatchRecord, meta: Option<&Meta>, selected: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6., 68.), Sense::click());
    let (name, url) = entry(meta, Group::Champion, g.champion);
    let ink = if g.win { GOOD } else { BAD };
    ui.painter().rect_filled(
        r,
        10.,
        if selected {
            CARD_HI
        } else if resp.hovered() {
            CARD
        } else {
            PANEL
        },
    );
    if selected {
        ui.painter().rect_stroke(r, 10., Stroke::new(1_f32, ACCENT));
    }
    let a = r.min;
    paint_icon(ui, Rect::from_min_size(a + vec2(12., 11.), vec2(46., 46.)), images.get(ui.ctx(), &url), 9.);
    clipped_text(ui, a + vec2(70., 11.), &name, bold(16.), TEXT, r.width() - 175.);
    text_at(ui, a + vec2(70., 37.), Align2::LEFT_TOP, if g.win { "Victory" } else { "Defeat" }, semi(13.), ink);
    text_at(
        ui,
        a + vec2(129., 37.),
        Align2::LEFT_TOP,
        &format!("{}:{:02}", g.duration_secs / 60, g.duration_secs % 60),
        reg(13.),
        DIM,
    );
    text_at(
        ui,
        r.right_top() + vec2(-14., 12.),
        Align2::RIGHT_TOP,
        &format!("{} / {} / {}", g.kills, g.deaths, g.assists),
        semi(14.),
        TEXT,
    );
    text_at(ui, r.right_top() + vec2(-14., 37.), Align2::RIGHT_TOP, &ago(g.created_ms), reg(13.), DIM);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{name} · Patch {}", g.patch)).clicked()
}

fn save_card(game: &MatchRecord, meta: Option<&Meta>) -> String {
    let lines = vec![
        format!("{} / {} / {} KDA    ·    {} damage", game.kills, game.deaths, game.assists, game.damage),
        format!("{}:{:02}   ·   Patch {}", game.duration_secs / 60, game.duration_secs % 60, game.patch),
        game.augments.iter().map(|id| augment_name(meta, *id)).collect::<Vec<_>>().join(" + "),
        if meta.is_some_and(|m| crate::collection::jackpot(m, &game.augments)) { "Jackpot".into() } else { String::new() },
    ];
    let title = format!("{}  /  {}", champion_name(meta, game.champion), if game.win { "Victory" } else { "Defeat" });

    crate::collection::share(&title, &lines).map(|p| format!("Saved {}", p.display())).unwrap_or_else(|e| e)
}
/// How you pick across the selected games.
fn draft_habits(ui: &mut Ui, games: &[MatchRecord], meta: Option<&Meta>) {
    let h = crate::draft::habits(games.iter());
    ui.add_space(12.);
    ui.heading("Your picks");
    if h.offers == 0 {
        ui.colored_label(DIM, "Offers are saved while the app runs in game. Play a match to start your record.");
        return;
    }
    ui.columns(4, |cols| {
        let score = match h.trend {
            Some((old, new)) => format!("{:.0}  ({:+.0})", h.score, new - old),
            None => format!("{:.0}", h.score),
        };
        for (col, (label, value, hint)) in cols.iter_mut().zip([
            ("Draft score", score, "100 = always the strongest card shown. The change compares the newer half of these games with the older half."),
            ("Took the strongest", format!("{} of {}", h.took_best, h.offers), "Ranked by win rate for your champion and round when it was offered."),
            ("Free rerolls used", format!("{} of {}", h.rerolls, h.offers * 2), "Two cards per offer can be rerolled at no cost: you keep the best one."),
            ("Games logged", h.games.to_string(), "Only games played with the app running have offers."),
        ]) {
            card(col, |ui| {
                ui.set_width(ui.available_width());
                ui.colored_label(DIM, label);
                ui.label(RichText::new(value).font(bold(20.)).color(ACCENT));
                ui.small(hint);
            });
        }
    });
    if h.matches.len() >= 2 {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.), Sense::hover());
        ui.painter().rect_filled(r, 8., CARD);
        // newest 40, oldest on the left; the scale starts at 50 because low scores are rare
        let shown = &h.matches[h.matches.len().saturating_sub(40)..];
        let step = (r.width() - 24.) / (shown.len() - 1) as f32;
        let at = |i: usize| pos2(r.left() + 12. + step * i as f32, r.bottom() - 10. - 44. * ((shown[i] as f32 - 50.) / 50.).clamp(0., 1.));
        ui.painter().add(egui::Shape::line((0..shown.len()).map(at).collect(), Stroke::new(2.0_f32, ACCENT)));
        for i in 0..shown.len() {
            ui.painter().circle_filled(at(i), 3., ACCENT);
        }
        ui.small("Draft score per game, oldest to newest");
    }
    if let Some((game, round, s)) = &h.worst {
        let champion = games.iter().find(|g| g.game_id == *game).map(|g| champion_name(meta, g.champion)).unwrap_or_default();
        ui.label(format!(
            "Biggest miss: {} over {} ({champion}, round {round}), {} places lower",
            augment_name(meta, s.took),
            augment_name(meta, s.best),
            s.behind
        ));
    }
    ui.small("Win rate isn't everything: a card that fits your build or completes a pair can be worth taking over a higher one.");
}

fn review(ui: &mut Ui, game: &MatchRecord, older: &[&MatchRecord], meta: Option<&Meta>) {
    let prior: Vec<_> = older.iter().filter(|g| g.champion == game.champion).collect();
    if !prior.is_empty() {
        let avg = prior.iter().map(|g| g.damage as f64).sum::<f64>() / prior.len() as f64;
        ui.label(format!("{:+.0} damage vs your previous {} filtered games on this champion", game.damage as f64 - avg, prior.len()));
        if prior.iter().all(|g| g.damage < game.damage) {
            ui.colored_label(GOOD, "New champion damage record in this selection");
        }
    }
    if !game.offers.is_empty() {
        let score = crate::draft::match_score(game).map(|s| format!(" · draft score {s:.0}")).unwrap_or_default();
        ui.strong(format!("Offer review · ratings at the time of play{score}"));
        for offer in &game.offers {
            let recorded = offer.recorded;
            let name = |id| augment_name(meta, id);
            let choices = offer
                .choices
                .iter()
                .map(|(id, label)| format!("{}{} ({label})", if Some(*id) == recorded { "✓ " } else { "" }, name(*id)))
                .collect::<Vec<_>>();
            let round = if offer.round == 0 { "Bonus".into() } else { format!("R{}", offer.round) };
            ui.label(format!("{round}   {}", choices.join("   ·   ")));
            if let Some(s) = crate::draft::score(offer) {
                if s.behind == 0 {
                    ui.colored_label(GOOD, "Took the strongest card shown");
                } else {
                    ui.colored_label(WARN, format!("{} was {} places higher", name(s.best), s.behind));
                }
            }
            if !offer.rerolled.is_empty() {
                ui.small(format!("Earlier cards  {}", offer.rerolled.iter().copied().map(name).collect::<Vec<_>>().join(" · ")));
            }
            match (offer.picked, recorded) {
                (Some(a), Some(b)) if a == b => {
                    ui.colored_label(GOOD, "Pick matched League history");
                }
                (Some(a), Some(b)) => {
                    ui.colored_label(WARN, format!("Inferred {} · League recorded {}", name(a), name(b)));
                }
                (Some(a), None) => {
                    ui.label(format!("Inferred {} · unverified", name(a)));
                }
                (None, _) => {
                    ui.small("Click not detected");
                }
            }
        }
    }

    if !game.suggested_core.is_empty() {
        let core = game
            .suggested_core
            .iter()
            .map(|id| {
                let name = meta.map(|m| m.item_name(*id)).unwrap_or_else(|| id.to_string());
                if game.items.contains(id) {
                    format!("✓ {name}")
                } else {
                    name
                }
            })
            .collect::<Vec<_>>();
        ui.label(format!("Last suggested core · {}   (✓ in final inventory)", core.join(" · ")));
    }
}

fn report(ui: &mut Ui, images: &mut Images, game: &MatchRecord, all: &[MatchRecord], older: &[&MatchRecord], meta: Option<&Meta>) {
    let result = if game.win { "VICTORY" } else { "DEFEAT" };
    let ink = if game.win { GOOD } else { BAD };
    let item = |id| meta.map(|m| m.item_name(id)).unwrap_or_else(|| format!("#{id}"));
    let names = |ids: &[u32], f: &dyn Fn(u32) -> String| {
        if ids.is_empty() {
            "Unavailable".to_owned()
        } else {
            ids.iter().copied().map(f).collect::<Vec<_>>().join("  ·  ")
        }
    };
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        let (name, url) = entry(meta, Group::Champion, game.champion);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 74.), Sense::hover());
        paint_icon(ui, Rect::from_min_size(r.min, vec2(70., 70.)), images.get(ui.ctx(), &url), 12.);
        let x = r.left() + 86.;
        text_at(ui, pos2(x, r.top() + 4.), Align2::LEFT_TOP, &name, heavy(24.), TEXT);
        text_at(
            ui,
            pos2(x, r.top() + 42.),
            Align2::LEFT_TOP,
            &format!(
                "{}    ·    {}:{:02}    ·    Patch {}",
                ago(game.created_ms),
                game.duration_secs / 60,
                game.duration_secs % 60,
                game.patch
            ),
            reg(14.),
            DIM,
        );
        text_at(ui, r.right_top() + vec2(-10., 16.), Align2::RIGHT_TOP, result, heavy(25.), ink);
        ui.separator();
        ui.columns(4, |cols| {
            let dpm = game.dpm();
            let comparison = dpm.zip(game.prior_dpm(all));
            let (label, delta, color) = if let Some((now, (n, avg))) = comparison {
                (format!("vs prior {n}"), format!("{:+.0} / min", now - avg), if now >= avg { GOOD } else { WARN })
            } else {
                ("Prior average".into(), "—".into(), DIM)
            };
            for (col, (title, value, ink)) in cols.iter_mut().zip([
                ("K / D / A", format!("{} / {} / {}", game.kills, game.deaths, game.assists), TEXT),
                ("Champion damage", crate::facts::thousands(game.damage), TEXT),
                ("Damage / min", dpm.map(|v| format!("{v:.0}")).unwrap_or("—".into()), ACCENT),
                (&label, delta, color),
            ]) {
                col.colored_label(DIM, title);
                col.label(RichText::new(value).font(bold(18.)).color(ink));
            }
        });
        ui.separator();
        let aug = |id| augment_name(meta, id);
        for (title, group, ids) in [("Augments", Group::Augment, &game.augments), ("Final items", Group::Item, &game.items)] {
            ui.label(RichText::new(title).font(semi(14.)).color(DIM));
            if ids.is_empty() {
                ui.small("Unavailable");
                continue;
            }
            ui.horizontal_wrapped(|ui| {
                for &id in ids {
                    let (name, url) = entry(meta, group, id);
                    let text = ui.painter().layout_no_wrap(name, semi(13.), TEXT);
                    let left = if url.is_empty() { 8. } else { 40. };
                    let (r, _) = ui.allocate_exact_size(vec2(left + text.size().x + 8., 37.), Sense::hover());
                    ui.painter().rect_filled(r, 7., PANEL);
                    if !url.is_empty() {
                        paint_icon(ui, Rect::from_min_size(r.min + vec2(5., 5.), vec2(27., 27.)), images.get(ui.ctx(), &url), 5.);
                    }
                    ui.painter().galley(pos2(r.left() + left, r.center().y - text.size().y / 2.), text, TEXT);
                }
            });
        }
        ui.add_space(3.);
        if let Some(m) = meta {
            if crate::collection::jackpot(m, &game.augments) {
                ui.colored_label(PINK, "Jackpot · two or more completed pairs");
            }
            for pair in crate::combos::pairs(m, &game.augments).into_iter().filter(|p| p.complete) {
                ui.colored_label(ACCENT, format!("Pair · {}    {} + {}", pair.kind, aug(pair.have), aug(pair.partner)));
            }
        }
        if !game.goal.is_empty() && !game.augments.is_empty() {
            let (n, missing) = crate::combos::progress(&game.goal, &game.augments);
            let label = if missing.is_empty() { "Complete".to_string() } else { format!("Missing  {}", names(&missing, &aug)) };
            ui.colored_label(PINK, format!("My set  {n}/{}   {label}", game.goal.len()));
        }
        if !game.challenge_gains.is_empty() {
            ui.colored_label(GOOD, format!("Challenges since prior sync   {}", game.challenge_gains.join("  ·  ")));
        }
        ui.push_id(("report", game.game_id), |ui| {
            if !game.inventory.is_empty() {
                ui.collapsing("Build timeline", |ui| {
                    ui.small("Observed inventory changes, in game time");
                    for (sec, items) in &game.inventory {
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(ACCENT, format!("{:02}:{:02}", sec / 60, sec % 60));
                            ui.label(if items.is_empty() { "Empty".into() } else { names(items, &item) });
                        });
                    }
                });
            }
            if !game.offers.is_empty() || !game.suggested_core.is_empty() || older.iter().any(|g| g.champion == game.champion) {
                ui.collapsing("Performance, offers and build review", |ui| review(ui, game, older, meta));
            }
        });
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
