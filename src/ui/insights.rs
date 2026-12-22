//! What the current patch changed.
use super::*;

impl App {
    pub(super) fn tab_changes(&mut self, ctx: &egui::Context, meta: &Meta) {
        let c = &meta.patch_changes;
        let mut go = None;
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
            if c.current_patch.is_empty() || c.baseline_patch.is_empty() {
                empty_state(ui, "\u{e9d2}", "Nothing to compare yet", "Changes appear once this patch has enough games.");
                return;
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Patch {}", c.current_patch)).font(heavy(26.)));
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

    fn change_row(&mut self, ui: &mut Ui, meta: &Meta, row: &PatchChange, max: f64, color: Color32) -> bool {
        let name = if row.name_en.is_empty() { format!("#{}", row.id) } else { row.name_en.clone() };
        let url = match self.change_group {
            0 => meta.champs.get(&row.id.to_string()).map(|c| c.image.clone()),
            1 => meta.aug_icon(row.id),
            _ => Some(meta.item_icon(row.id)),
        };
        let tex = url.and_then(|url| self.tex(ui.ctx(), &url));
        let click = self.change_group != 2;
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.), if click { Sense::click() } else { Sense::hover() });
        ui.painter().rect_filled(r, 9., if click && resp.hovered() { CARD_HI } else { PANEL });
        let y = r.center().y;
        let art = Rect::from_center_size(pos2(r.left() + 29., y), vec2(38., 38.));
        if self.change_group == 1 {
            let rarity = meta.augs.get(&row.id.to_string()).and_then(|a| RARITIES.iter().position(|x| x.0 == a.rarity));
            aug_token(ui, art, tex, rarity);
        } else {
            paint_icon(ui, art, tex, 7.);
        }
        text_at(ui, pos2(r.right() - 14., y - 7.), Align2::RIGHT_CENTER, &format!("{:+.1} pts", row.delta * 100.), semi(15.), color);
        let track = Rect::from_min_size(pos2(r.right() - 84., y + 9.), vec2(70., 4.));
        progress_bar(ui, track, row.delta.abs() / max, color);
        let (x, w) = (art.right() + 12., track.left() - art.right() - 24.);
        clipped_text(ui, pos2(x, y - 20.), &name, semi(14.5), TEXT, w);
        let rates = format!("{} to {}", pct(row.baseline_wr), pct(row.current_wr));
        clipped_text(ui, pos2(x, y + 1.), &rates, reg(13.), DIM, w);
        let tip = format!("{name}\n{} games before, {} now", games(row.baseline_games), games(row.current_games));
        let resp = resp.on_hover_text(tip);
        click && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }
}
