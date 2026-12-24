//! What the current patch changed.
use super::*;

impl App {
    pub(super) fn tab_changes(&mut self, ctx: &egui::Context, meta: &Meta) {
        let c = &meta.patch_changes;
        let mut go = None;
        page(ctx, |ui| {
            if c.current_patch.is_empty() || c.baseline_patch.is_empty() {
                empty_state(ui, None, "Nothing to compare yet", "Changes appear once this patch has enough games.");
                return;
            }
            ui.horizontal(|ui| {
                title(ui, &format!("Patch {}", c.current_patch));
                ui.add_space(4.);
                let line = format!("{} games, against {} on patch {}", games(c.current_games), games(c.baseline_games), c.baseline_patch);
                ui.colored_label(DIM, line);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    segmented(ui, &mut self.change_group, &[(0, "Champions"), (1, "Augments"), (2, "Items")]);
                });
            });
            ui.add_space(6.);
            let (up, down) = match self.change_group {
                0 => (&c.hero_risers, &c.hero_fallers),
                1 => (&c.augment_risers, &c.augment_fallers),
                _ => (&c.item_risers, &c.item_fallers),
            };
            let known = |r: &&PatchChange| {
                r.current_wr.is_finite() && r.baseline_wr.is_finite() && r.delta.is_finite() && r.current_games > 0. && r.baseline_games > 0.
            };
            let max = up.iter().chain(down).filter(known).map(|row| row.delta.abs()).fold(0.001, f64::max);
            page_scroll(ui, "patch-changes", |ui| {
                if let Some(top) = up.iter().filter(known).max_by(|a, b| a.delta.total_cmp(&b.delta)) {
                    if self.biggest(ui, meta, top) {
                        go = Some(top.id);
                    }
                }
                halves(ui, |cols| {
                    for (ui, (label, rows, color)) in cols.iter_mut().zip([("Rising", up, GOOD), ("Falling", down, BAD)]) {
                        section(ui, label);
                        ui.spacing_mut().item_spacing.y = 4.;
                        if !rows.iter().any(|r| known(&r)) {
                            ui.colored_label(DIM, "Nothing with enough games.");
                        }
                        for row in rows.iter().filter(known) {
                            if self.change_row(ui, meta, row, max, color) {
                                go = Some(row.id);
                            }
                        }
                    }
                });
                ui.add_space(12.);
                ui.colored_label(FAINT, "Win rates from ARAMMeta. They also move with who picks what, so small shifts may not be balance changes.");
                ui.add_space(12.);
            });
        });
        match go {
            Some(id) if self.change_group == 0 => self.show_champion(id),
            Some(id) => self.show_augment(id),
            None => {}
        }
    }

    /// What went up the most, large, with its art behind the page. True when it was clicked.
    fn biggest(&mut self, ui: &mut Ui, meta: &Meta, row: &PatchChange) -> bool {
        let champion = self.change_group == 0;
        let art = champion && self.behind(meta, row.id, 0.8);
        if !champion {
            self.behind_bridge(0.5);
        }
        let mut clicked = false;
        ui.add_space(4.);
        ui.horizontal(|ui| {
            if !art {
                let (r, _) = ui.allocate_exact_size(vec2(84., 84.), Sense::hover());
                self.change_art(ui, meta, row.id, r);
                ui.add_space(8.);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                let name = RichText::new(name_of(row)).font(heavy(44.));
                let click = self.change_group != 2;
                let resp = ui.add(egui::Label::new(name).truncate().sense(if click { Sense::click() } else { Sense::hover() }));
                if click {
                    clicked = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open").clicked();
                }
                figures(
                    ui,
                    &[
                        (format!("{:+.1} pts", row.delta * 100.), GOOD, "the biggest rise this patch".into(), String::new()),
                        (pct(row.baseline_wr), TEXT, "win rate before".into(), format!("{} games", games(row.baseline_games))),
                        (pct(row.current_wr), TEXT, "win rate now".into(), format!("{} games", games(row.current_games))),
                    ],
                );
            });
        });
        clicked
    }

    fn change_art(&mut self, ui: &Ui, meta: &Meta, id: u32, r: Rect) {
        let url = match self.change_group {
            0 => meta.champs.get(&id.to_string()).map(|c| c.image.clone()),
            1 => meta.aug_icon(id),
            _ => Some(meta.item_icon(id)),
        };
        let tex = url.and_then(|url| self.tex(ui.ctx(), &url));
        if self.change_group == 1 {
            let rarity = meta.augs.get(&id.to_string()).and_then(|a| RARITIES.iter().position(|x| x.0 == a.rarity));
            aug_token(ui, r, tex, rarity);
        } else {
            paint_icon(ui, r, tex, INNER);
        }
    }

    fn change_row(&mut self, ui: &mut Ui, meta: &Meta, row: &PatchChange, max: f64, color: Color32) -> bool {
        let name = name_of(row);
        let click = self.change_group != 2;
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.), if click { Sense::click() } else { Sense::hover() });
        ui.painter().rect_filled(r, ROUND, if click && resp.hovered() { CARD_HI } else { CARD });
        if resp.hovered() {
            self.mark.over(crate::face::good(row.current_wr - 0.5));
        }
        let y = r.center().y;
        let art = Rect::from_center_size(pos2(r.left() + 29., y), vec2(38., 38.));
        self.change_art(ui, meta, row.id, art);
        text_at(ui, pos2(r.right() - 14., y), Align2::RIGHT_CENTER, &format!("{:+.1} pts", row.delta * 100.), semi(15.), color);
        // the bars start under each other, so their ends can be compared
        let x = art.right() + 12.;
        let w = ((r.right() - 90. - x) * 0.46).clamp(110., 230.);
        let room = r.right() - 96. - (x + w + 10.);
        if room > 24. {
            let long = room * (row.delta.abs() / max).clamp(0.02, 1.) as f32 * opening(ui.ctx(), 0.4);
            ui.painter().rect_filled(Rect::from_min_size(pos2(x + w + 10., y - 4.), vec2(long, 8.)), 2., color.gamma_multiply(0.85));
        }
        clipped_text(ui, pos2(x, y - 20.), &name, semi(14.5), TEXT, w);
        let rates = format!("{} to {}", pct(row.baseline_wr), pct(row.current_wr));
        clipped_text(ui, pos2(x, y + 1.), &rates, reg(13.), DIM, w);
        let tip = format!("{name}\n{} games before, {} now", games(row.baseline_games), games(row.current_games));
        let resp = resp.on_hover_text(tip);
        click && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }
}

fn name_of(row: &PatchChange) -> String {
    if row.name_en.is_empty() { format!("#{}", row.id) } else { row.name_en.clone() }
}
