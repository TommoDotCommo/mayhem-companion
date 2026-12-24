//! Every augment on tier shelves, with the selected one shown as its in-game card.
use super::*;
use champions::tiles;

impl App {
    pub(super) fn reset_augments(&mut self) {
        self.aug_search.clear();
        self.aug_cat = None;
        self.aug_rarity = None;
        self.starred = false;
    }

    pub(super) fn tab_augments(&mut self, ctx: &egui::Context, meta: &Arc<Meta>) {
        if self.aug_selected.is_none() {
            self.aug_selected = self.aug_rows.first().map(|row| row.id);
        }
        egui::SidePanel::right("aug_detail")
            .exact_width(366.)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(PANEL).inner_margin(Margin { left: 20., right: 14., top: 22., bottom: 0. }))
            .show(ctx, |ui| {
                if let Some(id) = self.aug_selected {
                    ScrollArea::vertical().id_salt(("aug_side", id)).auto_shrink([false, false]).show(ui, |ui| self.augment_side(ui, meta, id));
                }
            });
        page(ctx, |ui| self.augment_wall(ui, meta));
    }

    fn augment_wall(&mut self, ui: &mut Ui, meta: &Meta) {
        let mut enter = false;
        ui.horizontal(|ui| {
            title(ui, "Augments");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.sample_filter(ui);
                let w = ui.available_width().clamp(120., 230.);
                let resp = search_box(ui, &mut self.aug_search, "Filter augments", w);
                enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            });
        });
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            let mut options = vec![(None, "All")];
            options.extend(RARITIES.iter().enumerate().map(|(i, r)| (Some(i), r.1)));
            segmented(ui, &mut self.aug_rarity, &options);
            let label = self.aug_cat.as_ref().map(|c| meta.cat_label(c)).unwrap_or_else(|| "All categories".into());
            dropdown(ui, "aug_cat", &label, 158., |ui| {
                ui.selectable_value(&mut self.aug_cat, None, "All categories");
                for c in meta.aug_categories.order.iter().filter(|c| *c != "new" && *c != "other") {
                    ui.selectable_value(&mut self.aug_cat, Some(c.clone()), meta.cat_label(c));
                }
            });
            if switch(ui, self.starred, "★ Rated").on_hover_text("Only augments you've given stars").clicked() {
                self.starred = !self.starred;
            }
        });
        if !self.cfg.augment_goal.is_empty() {
            ui.add_space(4.);
            self.my_set(ui, meta);
        }
        ui.add_space(8.);
        let q = norm(&self.aug_search);
        let rows: Vec<usize> = self
            .aug_rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.rating.games >= self.cfg.min_sample as f64 && r.key.contains(&q))
            .filter(|(_, r)| !self.starred || self.cfg.augment_stars.contains_key(&r.id))
            .filter(|(_, r)| self.aug_rarity.is_none_or(|i| i == r.rarity))
            .filter(|(_, r)| self.aug_cat.as_ref().is_none_or(|c| r.cats.contains(c)))
            .map(|(i, _)| i)
            .collect();
        if rows.is_empty() {
            if self.starred && self.cfg.augment_stars.is_empty() {
                empty_state(ui, Some(0.5), "Nothing rated yet", "Give augments stars in the panel on the right to collect them here.");
            } else {
                empty_state(ui, Some(0.1), "No augments match", "Try a shorter name, or widen the filters above.");
            }
            return;
        }
        if enter && !q.is_empty() {
            self.aug_selected = Some(self.aug_rows[rows[0]].id);
        }
        page_scroll(ui, "augment-wall", |ui| {
            const TILE: [f32; 3] = [168., 54., 6.];
            let tiers: Vec<Tier> = self.aug_rows.iter().map(|r| r.rating.tier).collect();
            let groups: Vec<&[usize]> = rows.chunk_by(|a, b| tiers[*a] == tiers[*b]).collect();
            let room = ui.available_width();
            let across = champions::fit(room - shelf::beside(room), TILE[0], TILE[2]).0;
            let moved = self.walk_augments(ui, &groups, across);
            for group in groups {
                let tier = tiers[group[0]];
                if let Some(at) = group.iter().position(|i| moved && Some(self.aug_rows[*i].id) == self.aug_selected) {
                    let top = ui.cursor().min + vec2(0., (at / across) as f32 * (TILE[1] + TILE[2]));
                    ui.scroll_to_rect(Rect::from_min_size(top, vec2(10., TILE[1])).expand(20.), None);
                }
                shelf::shelf(ui, tier, group.len(), |ui| tiles(ui, group, TILE[0], TILE[1], TILE[2], |ui, r, i| self.aug_tile(ui, r, *i)));
            }
            ui.colored_label(FAINT, "Tiers compare win rates across all champions with 50%.");
            ui.add_space(10.);
        });
    }

    /// Arrow keys go from tile to tile. Returns true when they did.
    fn walk_augments(&mut self, ui: &Ui, groups: &[&[usize]], across: usize) -> bool {
        use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp};
        if ui.memory(|m| m.focused().is_some()) {
            return false;
        }
        let Some(key) = ui.input(|i| [ArrowLeft, ArrowRight, ArrowUp, ArrowDown].into_iter().find(|k| i.key_pressed(*k))) else { return false };
        let lines: Vec<&[usize]> = groups.iter().flat_map(|g| g.chunks(across)).collect();
        let here = lines.iter().enumerate().find_map(|(y, l)| Some((y, l.iter().position(|i| Some(self.aug_rows[*i].id) == self.aug_selected)?)));
        let (y, x) = here.unwrap_or_default();
        let (y, x) = match key {
            _ if here.is_none() => (0, 0),
            ArrowLeft if x > 0 => (y, x - 1),
            ArrowLeft if y > 0 => (y - 1, usize::MAX),
            ArrowRight if x + 1 < lines[y].len() => (y, x + 1),
            ArrowRight if y + 1 < lines.len() => (y + 1, 0),
            ArrowUp if y > 0 => (y - 1, x),
            ArrowDown if y + 1 < lines.len() => (y + 1, x),
            _ => (y, x),
        };
        self.aug_selected = Some(self.aug_rows[lines[y][x.min(lines[y].len() - 1)]].id);
        true
    }

    fn aug_tile(&mut self, ui: &mut Ui, r: Rect, index: usize) {
        let row = &self.aug_rows[index];
        let (id, selected) = (row.id, self.aug_selected == Some(row.id));
        let resp = ui.interact(r, ui.id().with(("aug", id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, &row.name));
        if selected || resp.hovered() || resp.has_focus() {
            ui.painter().rect_filled(r, INNER, CARD_HI);
        }
        if resp.hovered() || resp.has_focus() {
            self.mark.over(row.rating.mood());
        }
        if selected {
            ui.painter().rect_stroke(r.shrink(1.), INNER, Stroke::new(2.0_f32, ACCENT));
        }
        let y = r.center().y;
        let art = Rect::from_center_size(pos2(r.left() + 27., y), vec2(42., 42.));
        let tex = self.images.get(ui.ctx(), &row.icon);
        aug_token(ui, art, tex, Some(row.rarity));
        let (x, w) = (art.right() + 9., r.right() - art.right() - 15.);
        let long = ui.painter().layout_no_wrap(row.name.clone(), semi(13.5), TEXT).size().x;
        let size = (13.3 * w / long).clamp(11.5, 13.5);
        clipped_text(ui, pos2(x, y - 1.8 - size * 1.2), &row.name, semi(size), TEXT, w);
        let wr = text_at(ui, pos2(x, y + 10.), Align2::LEFT_CENTER, &pct(row.rating.wr), reg(12.5), DIM);
        if let Some(n) = self.cfg.augment_stars.get(&id) {
            text_at(ui, pos2(wr.right() + 8., y + 9.), Align2::LEFT_CENTER, &"★".repeat(*n as usize), reg(11.), DIM);
        }
        if resp.on_hover_text(clean_desc(&row.desc)).clicked() {
            self.aug_selected = Some(id);
        }
    }

    /// The augments being tracked in game.
    fn my_set(&mut self, ui: &mut Ui, meta: &Meta) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("My set").font(semi(14.))).on_hover_text("Live and the in-game panel track how much of this set you've picked");
            for id in self.cfg.augment_goal.clone() {
                let name = crate::combos::name(meta, id);
                let w = ui.painter().layout_no_wrap(name.clone(), semi(13.), TEXT).size().x + 66.;
                let (r, resp) = ui.allocate_exact_size(vec2(w, CONTROL), Sense::click());
                ui.painter().rect_filled(r, INNER, if resp.hovered() { CARD_HI } else { CARD });
                let row = self.aug_rows.iter().find(|r| r.id == id);
                let tex = row.and_then(|row| self.images.get(ui.ctx(), &row.icon));
                aug_token(ui, Rect::from_center_size(pos2(r.left() + 17., r.center().y), vec2(24., 24.)), tex, row.map(|r| r.rarity));
                text_at(ui, pos2(r.left() + 36., r.center().y), Align2::LEFT_CENTER, &name, semi(13.), TEXT);
                let x = Rect::from_min_max(pos2(r.right() - 26., r.top()), r.max);
                let remove = ui.interact(x, ui.id().with(("remove", id)), Sense::click()).on_hover_text("Remove from my set");
                text_at(ui, x.center(), Align2::CENTER_CENTER, "\u{e711}", symbol(10.), if remove.hovered() { TEXT } else { FAINT });
                if remove.clicked() {
                    self.cfg.augment_goal.retain(|v| *v != id);
                    self.save_preferences();
                } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.aug_selected = Some(id);
                }
            }
        });
    }

    fn augment_side(&mut self, ui: &mut Ui, meta: &Arc<Meta>, id: u32) {
        let Some(row) = self.aug_rows.iter().find(|r| r.id == id) else {
            ui.colored_label(DIM, "This augment isn't in the current patch's data.");
            return;
        };
        let (name, url, desc, labels, rating, rarity) =
            (row.name.clone(), row.icon.clone(), row.desc.clone(), row.cat_labels.join(", "), row.rating, row.rarity);
        self.mark.about(rating.mood());
        let w = ui.available_width() - 8.;
        ui.set_max_width(w);

        // the card itself: laid out first, so the frame behind it knows its height
        let back = (ui.painter().add(egui::Shape::Noop), ui.painter().add(egui::Shape::Noop));
        let tex = self.tex(ui.ctx(), &url);
        let body = egui::Frame::none().inner_margin(Margin::symmetric(20., 20.)).show(ui, |ui| {
            ui.set_width(w - 40.);
            ui.vertical_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(76., 76.), Sense::hover());
                if let Some(tex) = tex {
                    paint_icon(ui, r, Some(tex), 0.);
                }
                ui.label(RichText::new(&name).font(heavy(23.)));
                let (_, rname, rcol) = RARITIES[rarity];
                ui.label(RichText::new(rname).font(semi(13.)).color(rgb(rcol)));
                ui.add_space(4.);
                ui.label(RichText::new(desc).font(reg(13.5)).color(DIM));
                if !labels.is_empty() {
                    ui.add_space(2.);
                    ui.label(RichText::new(labels).font(reg(12.5)).color(FAINT));
                }
            });
        });
        let card = body.response.rect.shrink(1.);
        let shapes = frame_shapes(card, 16., Some(rarity), CARD, 2.);
        ui.painter().set(back.0, shapes.0);
        ui.painter().set(back.1, shapes.1);
        let age = age_of(ui.ctx(), "augment", id);
        if age < 0.2 {
            ui.ctx().request_repaint();
        }
        emblem(ui, card.right_top() + vec2(-52., 50.), rating.tier, if rating.tier == Tier::SPlus { 56. } else { 72. }, done(age, 0., 0.16));

        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.label(RichText::new(pct(rating.wr)).font(heavy(24.)));
            ui.colored_label(DIM, format!("in {}", in_games(rating.games)));
        });
        ui.add_space(4.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            ui.label("My rating");
            ui.add_space(8.);
            let current = self.cfg.augment_stars.get(&id).copied().unwrap_or_default();
            for n in 1..=5 {
                let (r, resp) = ui.allocate_exact_size(vec2(26., CONTROL), Sense::click());
                let on = current >= n;
                let ink = if on || resp.hovered() { ACCENT } else { FAINT };
                text_at(ui, r.center(), Align2::CENTER_CENTER, if on { "★" } else { "☆" }, semi(18.), ink);
                let hint = if n == current { "Clear my rating".to_string() } else { format!("{n} out of 5") };
                if resp.on_hover_text(hint).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    if n == current {
                        self.cfg.augment_stars.remove(&id);
                    } else {
                        self.cfg.augment_stars.insert(id, n);
                    }
                    self.save_preferences();
                }
            }
        });
        let tracked = self.cfg.augment_goal.contains(&id);
        let room = tracked || self.cfg.augment_goal.len() < 4;
        if button_if(ui, room, if tracked { "Remove from my set" } else { "Add to my set" })
            .on_hover_text("Up to four augments to look out for in game")
            .on_disabled_hover_text("Your set already has four augments")
            .clicked()
        {
            if tracked {
                self.cfg.augment_goal.retain(|x| *x != id);
            } else {
                self.cfg.augment_goal.push(id);
            }
            self.save_preferences();
        }
        let partners = crate::combos::pairs(meta, &[id]);
        if !partners.is_empty() {
            section(ui, "Pairs with");
            ui.horizontal_wrapped(|ui| {
                for pair in partners {
                    if button(ui, crate::combos::name(meta, pair.partner)).on_hover_text(pair.kind).clicked() {
                        self.aug_selected = Some(pair.partner);
                    }
                }
            });
        }
        let Some(list) = self.best_on(meta, id) else {
            ui.add_space(12.);
            section(ui, "Best on");
            skeleton(ui, 3, 90.);
            return;
        };
        if list.is_empty() {
            return;
        }
        let mut open = None;
        let mut faces = |ui: &mut Ui, app: &mut Self, rows: &[(u32, Rating)]| {
            tiles(ui, rows, 74., 98., 5., |ui, r, (cid, rating)| {
                let (t, c) = delta_text(rating.delta);
                if app.champ_tile(ui, meta, r, *cid, (&t, c), None) {
                    open = Some(*cid);
                }
                if ui.rect_contains_pointer(r) {
                    app.mark.over(rating.mood()); // with this augment, not on their own
                }
            })
        };
        section(ui, "Best on");
        ui.label(RichText::new("Win rate compared with each champion's average").font(reg(12.5)).color(DIM));
        faces(ui, self, &list[..list.len().min(12)]);
        if list.len() > 16 {
            section(ui, "Worst on");
            let worst: Vec<_> = list.iter().rev().take(4).copied().collect();
            ui.push_id("worst", |ui| faces(ui, self, &worst));
        }
        ui.add_space(16.);
        if let Some(cid) = open {
            self.show_champion(cid);
        }
    }

    /// Champions ranked by how much this augment adds to their win rate; None while loading.
    fn best_on(&mut self, meta: &Meta, id: u32) -> Option<Vec<(u32, Rating)>> {
        let Some(stats) = self.data.aug_stats_cached() else {
            self.data.load_async("aug_stats".into(), |d| d.aug_stats().map(|_| ()), repaint);
            return None;
        };
        let priors = self.data.priors();
        let list = self.best_for_aug.entry(id).or_insert_with(|| {
            let mut out = vec![];
            for (cid, rarities) in stats.iter() {
                let Ok(cid) = cid.parse::<u32>() else { continue };
                let base = meta.champs.get(&cid.to_string()).map(|c| c.wr).unwrap_or(0.5);
                for a in rarities.values().flatten().filter(|a| a.id == id) {
                    out.push((cid, rate(a, base, priors.of(cid).get(&id), &self.cfg).overall));
                }
            }
            out.sort_by(|a, b| b.1.delta.total_cmp(&a.1.delta));
            out
        });
        Some(list.clone())
    }
}
