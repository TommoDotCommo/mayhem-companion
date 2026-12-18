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
        RichText::new("Highlights only appear once a pattern has enough games behind it. They describe your games, not what causes wins.")
            .font(reg(12.0))
            .color(FAINT),
    );
}

impl App {
    pub(super) fn tab_history(&mut self, ctx: &egui::Context, meta: Option<&Meta>) {
        let (account, revision, status) = {
            let s = self.shared.read().unwrap();
            (s.history_account.clone(), s.history_revision, s.history_status.clone())
        };
        let dir = crate::config::data_dir().join("history");
        let account = if account.is_empty() { history::last_account(&dir).unwrap_or_default() } else { account };
        if self.history_key != (account.clone(), revision) {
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
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
            page_scroll(ui, "history-page", |ui| {
                self.page_header(ui, "Match history", "Your Mayhem results, saved on this PC for each League account.");
                ui.horizontal(|ui| {
                    if ui.button("Sync recent matches").clicked() {
                        let _ = self.tx.send(Msg::Ui(UiCmd::SyncHistory));
                    }
                    ui.label(if status.is_empty() {
                        "Open League to import recent Mayhem matches"
                    } else {
                        &status
                    });
                });
                if !self.history_error.is_empty() {
                    ui.colored_label(BAD, &self.history_error);
                }
                if self.history_records.is_empty() {
                    empty_state(ui, "\u{e81c}", "No Mayhem matches yet",
                        "Open League to check your last 40 matches. New results sync after each game.");
                    return;
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label("Champion:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.history_search)
                            .hint_text("Search your matches")
                            .desired_width(190.0),
                    );
                    let mut patches: Vec<_> = self.history_records.iter().map(|g| g.patch.clone()).filter(|s| !s.is_empty()).collect();
                    patches.sort();
                    patches.dedup();
                    patches.reverse();
                    egui::ComboBox::from_id_salt("history-patch")
                        .selected_text(if self.history_patch.is_empty() { "All patches" } else { &self.history_patch })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.history_patch, String::new(), "All patches");
                            for patch in patches {
                                ui.selectable_value(&mut self.history_patch, patch.clone(), patch);
                            }
                        });
                });
                let query = self.history_search.to_lowercase();
                let games: Vec<MatchRecord> = self
                    .history_records
                    .iter()
                    .filter(|g| {
                        (self.history_patch.is_empty() || g.patch == self.history_patch)
                            && (query.is_empty() || champion_name(meta, g.champion).to_lowercase().contains(&query))
                    })
                    .cloned()
                    .collect();
                if games.is_empty() {
                    ui.label("No matches match these filters.");
                    return;
                }
                let mut total = Summary::default();
                for game in &games {
                    total.add(game);
                }
                let n = total.games as f64;
                ui.add_space(12.0);
                ui.columns(4, |cols| {
                    let metrics = [
                        ("Games", format!("{}", total.games), TEXT),
                        ("Win rate", pct(total.win_rate()), wr_color(total.win_rate() - 0.5)),
                        ("Average K / D / A", format!("{:.1} / {:.1} / {:.1}",total.kills as f64/n,total.deaths as f64/n,total.assists as f64/n), ACCENT),
                        ("Damage per game", crate::facts::thousands((total.damage as f64/n).round() as u64), PINK),
                    ];
                    for (col, (title, value, color)) in cols.iter_mut().zip(metrics) {
                        card(col, |ui| {
                            ui.set_width(ui.available_width());
                            ui.colored_label(DIM, title);
                            ui.label(RichText::new(value).font(bold(21.)).color(color));
                        });
                    }
                });
                ui.colored_label(DIM, "Small samples can be misleading. Item and augment results reflect the whole match.");
                let items = self.data.items_cached();
                if items.is_none() {
                    self.data.load_async("items".into(), |d| d.items().map(|_| ()), repaint);
                }
                let highlights = crate::facts::facts(&games, meta, items.as_deref());
                ui.add_space(14.0);
                ui.heading("Highlights");
                if highlights.is_empty() {
                    ui.label(RichText::new("Play a few more Mayhem games with the companion open and highlights will appear here.").color(DIM));
                } else {
                    fact_cards(ui, &highlights);
                }
                ui.add_space(14.0);
                ui.heading("Breakdown");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.history_group, Group::Champion, "Champions");
                    ui.selectable_value(&mut self.history_group, Group::Augment, "Augments");
                    ui.selectable_value(&mut self.history_group, Group::Item, "Items");
                });
                let rows = history::summarize(&games, self.history_group);
                if rows.is_empty() {
                    ui.label("These matches contain no recorded data for this category.");
                }
                egui::Grid::new("personal-summary")
                    .num_columns(4)
                    .spacing([30.0, 6.0])
                    .striped(true)
                    .show(ui, |ui| {
                        for heading in ["Most played (top 20)", "Games", "Wins", "Win rate"] {
                            ui.strong(heading);
                        }
                        ui.end_row();
                        for (id, summary) in rows.into_iter().take(20) {
                            let name = match self.history_group {
                                Group::Champion => champion_name(meta, id),
                                Group::Augment => augment_name(meta, id),
                                Group::Item => meta.map(|m| m.item_name(id)).unwrap_or_else(|| format!("Item #{id}")),
                            };
                            ui.label(name);
                            ui.label(summary.games.to_string());
                            ui.label(summary.wins.to_string());
                            ui.label(format!("{:.1}%", summary.win_rate() * 100.0));
                            ui.end_row();
                        }
                    });
                ui.add_space(18.0);
                ui.heading("Matches");
                for (index, game) in games.iter().enumerate() {
                    let label = format!(
                        "{} · {} · {}/{}/{} · {} · {}:{:02} · Patch {}",
                        if game.win { "WIN" } else { "LOSS" },
                        champion_name(meta, game.champion),
                        game.kills,
                        game.deaths,
                        game.assists,
                        ago(game.created_ms),
                        game.duration_secs / 60,
                        game.duration_secs % 60,
                        game.patch
                    );
                    egui::CollapsingHeader::new(RichText::new(label).color(if game.win { GOOD } else { BAD }))
                        .id_salt(game.game_id)
                        .default_open(index == 0)
                        .show(ui, |ui| {
                            ui.label(format!("Damage to champions: {}", game.damage));
                            review(ui, game, &games[index + 1..], meta);
                            let augments: Vec<_> = game.augments.iter().map(|id| augment_name(meta, *id)).collect();
                            ui.label(format!(
                                "Augments: {}",
                                if augments.is_empty() { "Not recorded".into() } else { augments.join(" · ") }
                            ));
                            let items: Vec<_> = game
                                .items
                                .iter()
                                .map(|id| meta.map(|m| m.item_name(*id)).unwrap_or_else(|| format!("Item #{id}")))
                                .collect();
                            ui.label(format!(
                                "Final items: {}",
                                if items.is_empty() { "Not recorded".into() } else { items.join(" · ") }
                            ));
                        });
                }
            });
        });
    }
}

fn review(ui: &mut Ui, game: &MatchRecord, older: &[MatchRecord], meta: Option<&Meta>) {
    let prior: Vec<_> = older.iter().filter(|g| g.champion == game.champion).collect();
    if !prior.is_empty() {
        let avg = prior.iter().map(|g| g.damage as f64).sum::<f64>() / prior.len() as f64;
        ui.label(format!(
            "{:+.0} damage vs your previous {} filtered games on this champion",
            game.damage as f64 - avg,
            prior.len()
        ));
        if prior.iter().all(|g| g.damage < game.damage) {
            ui.colored_label(GOOD, "New champion damage record in this selection");
        }
    }
    if !game.offers.is_empty() {
        ui.strong("Offer review · ratings at the time of play");
        for offer in &game.offers {
            let recorded = offer.recorded;
            let name = |id| augment_name(meta, id);
            let choices = offer
                .choices
                .iter()
                .map(|(id, label)| format!("{}{} ({label})", if Some(*id) == recorded { "✓ " } else { "" }, name(*id)))
                .collect::<Vec<_>>();
            ui.label(format!("R{}   {}", offer.round, choices.join("   ·   ")));
            if !offer.rerolled.is_empty() {
                ui.small(format!(
                    "Earlier cards  {}",
                    offer.rerolled.iter().copied().map(name).collect::<Vec<_>>().join(" · ")
                ));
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
