use super::*;
use crate::{collection, combos, config::Plan};

#[derive(Default)]
pub(super) struct Lab {
    pub plan: Plan,
    odds: crate::odds::Scenario,
    pub query: String,
    pub category: usize,
    code: String,
    pub notice: String,
    pub page: usize,
    book_filter: String,
    missing: bool,
    period: usize,
    pub correction: String,
    pub keys: Option<Vec<String>>,
    pub wizard: usize,
    pub preview: Option<egui::TextureHandle>,
}

fn rarity_of(meta: &Meta, id: u32) -> Option<usize> {
    meta.augs.get(&id.to_string()).and_then(|a| RARITIES.iter().position(|r| r.0 == a.rarity))
}

/// A slot of the build being planned; click a filled one to take it out.
fn slot(ui: &mut Ui, size: f32, tex: Option<egui::TextureId>, name: Option<&str>, augment: Option<Option<usize>>) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), if name.is_some() { Sense::click() } else { Sense::hover() });
    match (name, augment) {
        (Some(_), Some(rarity)) => aug_token(ui, r, tex, rarity),
        (Some(_), None) => paint_icon(ui, r, tex, 7.),
        (None, Some(_)) => card_frame(ui, r.shrink(1.), size * 0.18, None, FIELD, 1.),
        (None, None) => {
            ui.painter().rect(r.shrink(0.5), 7., FIELD, Stroke::new(1.0_f32, BORDER));
        }
    }
    let Some(name) = name else { return false };
    if resp.hovered() {
        ui.painter().rect_filled(r, 7., Color32::from_black_alpha(150));
        text_at(ui, r.center(), Align2::CENTER_CENTER, "\u{e711}", symbol(14.), TEXT);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{name}\nClick to remove")).clicked()
}

impl App {
    pub(super) fn tab_lab(&mut self, ctx: &egui::Context, meta: &Meta) {
        self.load_history(true);
        let before = (self.cfg.plans.clone(), self.cfg.augment_goal.clone());
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Lab").font(heavy(26.)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let pages = [(0, "Planner"), (1, "Presets"), (2, "Collection"), (3, "Records"), (4, "Odds")];
                    segmented(ui, &mut self.lab.page, &pages);
                });
            });
            ui.add_space(8.);
            if self.lab.page == 0 {
                self.planner(ui, meta);
                return;
            }
            page_scroll(ui, &format!("lab-{}", self.lab.page), |ui| {
                match self.lab.page {
                    1 => self.presets(ui, meta),
                    4 => self.odds(ui, meta),
                    _ => self.collection(ui, meta),
                }
                ui.add_space(16.);
            })
        });
        if before.0 != self.cfg.plans || before.1 != self.cfg.augment_goal {
            self.save_preferences();
        }
    }

    fn odds(&mut self, ui: &mut Ui, meta: &Meta) {
        let p = &self.lab.plan;
        let detail = self.data.champ_cached(p.champion);
        let targets = p.augments.clone();
        if targets.is_empty() {
            empty_state(ui, "\u{e8b1}", "Which augments do you want?", "Pick up to four in the planner to see how likely a match is to offer them.");
            ui.vertical_centered(|ui| {
                ui.add_space(6.);
                if primary(ui, "Choose augments").clicked() {
                    self.lab.category = 2;
                    self.lab.query.clear();
                    self.lab.page = 0;
                }
            });
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Chance of being offered").font(semi(15.)));
            for id in &targets {
                let (r, _) = ui.allocate_exact_size(vec2(30., 30.), Sense::hover());
                let tex = self.images.get(ui.ctx(), &meta.aug_icon(*id).unwrap_or_default());
                aug_token(ui, r, tex, rarity_of(meta, *id));
                ui.label(combos::name(meta, *id));
                ui.add_space(6.);
            }
            let scope = if p.champion == 0 { "on any champion".into() } else { format!("on {}", meta.champ_name(p.champion)) };
            ui.colored_label(DIM, scope);
            if link(ui, "Change").clicked() {
                self.lab.page = 0;
            }
        });
        if p.champion != 0 && detail.is_none() {
            let id = p.champion;
            self.data.load_async(format!("champ{id}"), move |d| d.champ(id).map(|_| ()), repaint);
            ui.spinner();
            return;
        }
        let Some(odds) = self.data.rarity_cached() else {
            let online = self.cfg.aramkit;
            self.data.load_async("rarity".into(), move |d| d.rarity(online), repaint);
            ui.spinner();
            return;
        };
        let s = &mut self.lab.odds;
        let mut cards: Vec<_> = meta.augs.iter().filter_map(|(key,a)| {
            let id = key.parse::<u32>().ok()?;
            if p.champion != 0 && !detail.as_ref()?.pool.iter().any(|x| x.id == id) { return None; }
            Some((id, &a.name_en, RARITIES.iter().position(|r| r.0 == a.rarity)?))
        }).collect();
        cards.sort_by_key(|c| c.1);
        let mut pool = [0; 3];
        let mut goals = [0; 3];
        for (id, _, i) in &cards {
            if !s.excluded.contains(id) {
                pool[*i] += 1;
                goals[*i] += usize::from(targets.contains(id));
            }
        }
        let missing = goals.iter().sum::<usize>() != targets.len();
        let rows = if missing { None } else { s.project(&odds, pool, goals, true) };
        let base = if missing { None } else { s.project(&odds, pool, goals, false) };
        ui.add_space(6.);
        match rows.as_ref().zip(base) {
            Some((rows, base)) => {
                split(ui, 10., &vec![1.; rows.len()], |cols| {
                    for (r, (ui, (row, base))) in cols.iter_mut().zip(rows.iter().zip(base)).enumerate() {
                        card(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 2.;
                            ui.colored_label(DIM, if r == 0 { "In round 1".into() } else { format!("By round {}", r + 1) });
                            ui.label(RichText::new(pct(row.any)).font(heavy(28.)));
                            ui.label(if targets.len() == 1 { "to see it" } else { "to see any of them" });
                            ui.add_space(6.);
                            if targets.len() > 1 {
                                ui.label(RichText::new(format!("{} for all {}", chance(row.all), targets.len())).font(semi(14.)));
                            }
                            ui.colored_label(DIM, format!("{} without rerolls", chance(base.all)));
                            ui.add_space(6.);
                            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.), Sense::hover());
                            let mut x = bar.left();
                            for (i, v) in row.rarity.iter().enumerate() {
                                let w = bar.width() * *v as f32;
                                ui.painter().rect_filled(Rect::from_min_size(pos2(x, bar.top()), vec2((w - 1.).max(0.), 7.)), 2., rgb(RARITIES[i].2));
                                x += w;
                            }
                            let tip = RARITIES.iter().zip(row.rarity).map(|(r, v)| format!("{} {}", r.1, pct(v))).collect::<Vec<_>>();
                            ui.interact(bar.expand(4.), ui.id().with("rarity-bar"), Sense::hover()).on_hover_text(tip.join("\n"));
                        });
                    }
                });
                ui.colored_label(FAINT, "The bar shows how likely each rarity is in that round: prismatic, gold, silver.");
            }
            None if missing => {
                ui.colored_label(WARN, "One of these augments is left out below, or has no games on this champion. Put it back or change champion.");
            }
            None => {
                ui.colored_label(WARN, "Those rarities can't follow each other, or one of them has no cards left. Change the rounds below.");
            }
        }

        section_with(ui, "Your match", |ui| {
            if ui.button("Reset").clicked() {
                *s = Default::default();
            }
        });
        ui.colored_label(DIM, "Mid-game, set the rarities you've already had: each round's odds depend on the one before.");
        split(ui, 10., &[1.; 4], |cols| {
            for (r, ui) in cols.iter_mut().enumerate() {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let mut played = r < s.rounds;
                    if ui.add_enabled(r > 0, egui::Checkbox::new(&mut played, format!("Round {}", r + 1))).changed() {
                        s.rounds = if played { r + 1 } else { r };
                    }
                    ui.add_enabled_ui(r < s.rounds, |ui| {
                        let name = |k: Option<usize>| k.map_or("Rarity unknown", |i| RARITIES[i].1);
                        let w = ui.available_width();
                        dropdown(ui, "rarity", name(s.known[r]), w, |ui| {
                            for k in [None, Some(0), Some(1), Some(2)] {
                                ui.selectable_value(&mut s.known[r], k, name(k));
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.colored_label(DIM, "Rerolls");
                            let options = [(0, "0"), (1, "1"), (2, "2"), (3, "3")];
                            if w > 190. {
                                segmented(ui, &mut s.rolls[r], &options);
                            } else {
                                ui.add(egui::DragValue::new(&mut s.rolls[r]).range(0..=3));
                            }
                        });
                    });
                });
            }
        });
        ui.add_space(8.);
        ui.collapsing(format!("Cards in the pool: {} prismatic, {} gold, {} silver", pool[0], pool[1], pool[2]), |ui| {
            ui.colored_label(DIM, "Untick augments you've already been shown.");
            search_box(ui, &mut s.query, "Find an augment", 260.);
            let q = norm(&s.query);
            ScrollArea::vertical().max_height(220.).show(ui, |ui| {
                for &(id, name, i) in &cards {
                    if !norm(name).contains(&q) {
                        continue;
                    }
                    let mut included = !s.excluded.contains(&id);
                    if ui.checkbox(&mut included, RichText::new(name).color(rgb(RARITIES[i].2))).changed() {
                        if included {
                            s.excluded.remove(&id);
                        } else {
                            s.excluded.insert(id);
                        }
                    }
                }
            });
        });
        ui.collapsing("How this works", |ui| {
            ui.label("Each round shows three cards of one rarity. Every card can be rerolled, and a card you've seen never comes back, so two wanted cards on one screen cost you one. Rerolling stops at the first card you want.");
            ui.label("Every card of a rarity is assumed equally likely. For a single champion, only cards with recorded games count, so a few may be missing.");
            ui.horizontal(|ui| {
                ui.label(format!("Rarity odds for patch {} are from", odds.patch));
                ui.hyperlink_to("ARAMKit", "https://aramkit.com/en-US/augment-rarity");
            });
        });
    }

    /// Catalogue on the left, the build on the right; each scrolls by itself.
    fn planner(&mut self, ui: &mut Ui, meta: &Meta) {
        let h = ui.available_height();
        split(ui, 20., &[1., 1.25], |cols| {
            cols[0].set_height(h);
            self.catalogue(&mut cols[0], meta);
            let ui = &mut cols[1];
            page_scroll(ui, "plan", |ui| self.plan(ui, meta));
        });
    }

    fn catalogue(&mut self, ui: &mut Ui, meta: &Meta) {
        let lab = &mut self.lab;
        let p = &mut lab.plan;
        if segmented(ui, &mut lab.category, &[(0, "Champion"), (1, "Items"), (2, "Augments")]) {
            lab.query.clear();
        }
        let w = ui.available_width();
        search_box(ui, &mut lab.query, "Search this patch", w);
        let q = norm(&lab.query);
        let mut list: Vec<(u32, &str, String)> = match lab.category {
            0 => meta.champs.iter().filter_map(|(id, c)| Some((id.parse().ok()?, c.name_en.as_str(), c.tags.join(", ")))).collect(),
            1 => meta.item_lut.iter().filter_map(|(id, c)| Some((id.parse().ok()?, c.e.as_str(), format!("{:.0} gold", c.p)))).collect(),
            _ => meta.augs.iter().filter_map(|(id, c)| Some((id.parse().ok()?, c.name_en.as_str(), String::new()))).collect(),
        };
        list.retain(|(_, n, _)| norm(n).contains(&q));
        list.sort_by_key(|(_, n, _)| *n);
        if list.is_empty() {
            ui.colored_label(DIM, "Nothing by that name in this patch.");
        }
        ui.spacing_mut().item_spacing.y = 2.;
        ScrollArea::vertical().id_salt(("catalog", lab.category, &lab.query)).auto_shrink([false, false]).show_rows(ui, 42., list.len(), |ui, range| {
            for &(id, name, ref detail) in &list[range] {
                let (on, full) = match lab.category {
                    0 => (p.champion == id, false),
                    1 => (p.items.contains(&id), p.items.len() >= 6),
                    _ => (p.augments.contains(&id), p.augments.len() >= 4),
                };
                let can = on || !full;
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6., 42.), if can { Sense::click() } else { Sense::hover() });
                resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, can, on, name));
                if on || can && (resp.hovered() || resp.has_focus()) {
                    ui.painter().rect_filled(r, 7., CARD_HI);
                }
                let y = r.center().y;
                let art = Rect::from_center_size(pos2(r.left() + 23., y), vec2(32., 32.));
                let url = match lab.category {
                    0 => meta.champs[&id.to_string()].image.clone(),
                    1 => meta.item_icon(id),
                    _ => meta.aug_icon(id).unwrap_or_default(),
                };
                let tex = self.images.get(ui.ctx(), &url);
                if lab.category == 2 {
                    aug_token(ui, art, tex, rarity_of(meta, id));
                } else {
                    paint_icon(ui, art, tex, 6.);
                }
                let mark = if on { "\u{e73e}" } else { "" };
                text_at(ui, pos2(r.right() - 16., y), Align2::CENTER_CENTER, mark, symbol(13.), ACCENT);
                let d = text_at(ui, pos2(r.right() - 32., y), Align2::RIGHT_CENTER, detail, reg(12.5), DIM);
                clipped_text(ui, pos2(art.right() + 10., y - 10.), name, semi(14.), if can { TEXT } else { FAINT }, d.left() - art.right() - 18.);
                if can && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    if lab.category == 0 {
                        p.champion = if on { 0 } else { id };
                    } else {
                        let v = if lab.category == 1 { &mut p.items } else { &mut p.augments };
                        if on {
                            v.retain(|x| *x != id);
                        } else {
                            v.push(id);
                        }
                    }
                }
            }
        });
    }

    fn plan(&mut self, ui: &mut Ui, meta: &Meta) {
        let dd = self.data.items_cached();
        if dd.is_none() {
            self.data.load_async("items".into(), |d| d.items().map(|_| ()), repaint);
        }
        let detail = self.data.champ_cached(self.lab.plan.champion);
        if self.lab.plan.champion != 0 && detail.is_none() {
            let id = self.lab.plan.champion;
            self.data.load_async(format!("champ{id}"), move |d| d.champ(id).map(|_| ()), repaint);
        }
        let lab = &mut self.lab;
        let p = &mut lab.plan;
        let empty = p.items.is_empty() && p.augments.is_empty();
        ui.horizontal(|ui| {
            if let Some(c) = meta.champs.get(&p.champion.to_string()) {
                icon(ui, self.images.get(ui.ctx(), &c.image), 52., 8.);
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(if p.champion == 0 { "Any champion" } else { meta.champ_name(p.champion) }).font(heavy(22.)));
                ui.horizontal(|ui| {
                    let label = if p.role.is_empty() { "Any role" } else { &p.role }.to_string();
                    dropdown(ui, "role", &label, 122., |ui| {
                        for role in std::iter::once("").chain(champions::ROLES) {
                            ui.selectable_value(&mut p.role, role.to_string(), if role.is_empty() { "Any role" } else { role });
                        }
                    });
                    let w = ui.available_width() - 10.;
                    field(ui, "name", &mut p.name, "Name this build", w, 48);
                });
            });
        });

        let cost: f64 = p.items.iter().filter_map(|id| meta.item_lut.get(&id.to_string())).fold(0., |sum, i| sum + i.p);
        section_with(ui, "Items", |ui| {
            if !p.items.is_empty() {
                ui.colored_label(DIM, format!("{} gold", crate::facts::thousands(cost as u64)));
            }
        });
        ui.horizontal(|ui| {
            for i in 0..6 {
                let id = p.items.get(i).copied();
                let tex = id.and_then(|id| self.images.get(ui.ctx(), &meta.item_icon(id)));
                if slot(ui, 48., tex, id.map(|id| meta.item_name(id)).as_deref(), None) {
                    p.items.remove(i);
                }
            }
        });
        let profile = dd.as_ref().map(|d| build_profile(d, &p.items));
        if let (Some(profile), Some(dd), false) = (&profile, &dd, p.items.is_empty()) {
            let mut parts = profile.labels(meta);
            for (stat, title) in [
                ("FlatMagicDamageMod", "ability power"),
                ("FlatPhysicalDamageMod", "attack damage"),
                ("FlatHPPoolMod", "health"),
                ("FlatArmorMod", "armor"),
                ("FlatSpellBlockMod", "magic resist"),
            ] {
                let sum: f64 = p.items.iter().filter_map(|id| dd.get(&id.to_string())?.stats.get(stat)).sum();
                if sum > 0. {
                    parts.push(format!("{sum:.0} {title}"));
                }
            }
            ui.colored_label(DIM, parts.join(", ")).on_hover_text("From listed item stats. Passives and ability scaling aren't counted.");
        }

        section_with(ui, "Augments", |ui| {
            if !self.cfg.augment_goal.is_empty() && p.augments != self.cfg.augment_goal && link(ui, "Use my set").clicked() {
                p.augments = self.cfg.augment_goal.clone();
            }
        });
        ui.horizontal(|ui| {
            for i in 0..4 {
                let id = p.augments.get(i).copied();
                let tex = id.and_then(|id| self.images.get(ui.ctx(), &meta.aug_icon(id).unwrap_or_default()));
                if slot(ui, 56., tex, id.map(|id| combos::name(meta, id)).as_deref(), Some(id.and_then(|id| rarity_of(meta, id)))) {
                    p.augments.remove(i);
                }
            }
        });
        for &id in &p.augments {
            let Some(a) = meta.augs.get(&id.to_string()) else { continue };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&a.name_en).font(semi(14.)));
                ui.colored_label(DIM, meta.kinds(a).join(", "));
                if let Some(d) = &detail {
                    if let Some(stat) = d.pool.iter().find(|s| s.id == id) {
                        ui.colored_label(DIM, format!("{} in {}", pct(stat.wr), in_games(stat.g)));
                    } else if !d.pool.is_empty() {
                        ui.colored_label(WARN, "no games on this champion");
                    }
                }
            });
            let mut notes = crate::advisor::interactions(meta, p.champion, &p.augments, id, &p.items);
            notes.retain(|n| !n.starts_with("Shared tags"));
            if !notes.is_empty() {
                ui.label(RichText::new(in_words(&notes)).font(reg(13.)).color(DIM)).on_hover_text("Possible links. Check the exact trigger in game.");
            }
        }
        for (k, v) in combos::tracker(meta, &p.augments, &[], detail.as_ref().map(|d| d.pool.as_slice()).unwrap_or_default()) {
            let (state, kind) = k.split_once(" · ").unwrap_or((&k, ""));
            let state = if state == "Possible" { "Possible pair" } else { "Completed pair" };
            ui.colored_label(DIM, format!("{state}: {v} ({})", kind.to_lowercase()));
        }
        if collection::jackpot(meta, &p.augments) {
            ui.colored_label(GOOD, "Jackpot: two or more completed pairs");
        }
        if empty {
            ui.add_space(6.);
            ui.colored_label(DIM, "Pick a champion, up to six items and up to four augments from the list. Click a slot to empty it.");
        }
        ui.add_space(12.);
        ui.horizontal_wrapped(|ui| {
            let named = !p.name.trim().is_empty();
            let save = ui.add_enabled_ui(named && !empty, |ui| primary(ui, "Save preset")).inner;
            if save.on_disabled_hover_text("Name the build and add something to it first").clicked() {
                match self.cfg.plans.iter_mut().find(|v| v.name == p.name) {
                    Some(old) => *old = p.clone(),
                    None => self.cfg.plans.push(p.clone()),
                }
                lab.notice = format!("Saved {}", p.name);
            }
            if ui
                .add_enabled(!p.augments.is_empty(), egui::Button::new("Track augments"))
                .on_hover_text("Make these your set, so Live and the in-game panel follow them")
                .clicked()
            {
                self.cfg.augment_goal = p.augments.clone();
                lab.notice = "Now tracking these augments in game".into();
            }
            if ui.add_enabled(!p.augments.is_empty(), egui::Button::new("Odds")).on_hover_text("How likely a match is to offer these").clicked() {
                lab.page = 4;
            }
            if ui.add_enabled(!empty, egui::Button::new("Copy code")).clicked() {
                ui.ctx().copy_text(p.code());
                lab.notice = "Copied the build code".into();
            }
            if ui.button("Clear").clicked() {
                *p = Plan::default();
            }
        });
        if let (Some(detail), Some(dd)) = (&detail, dd.as_ref()) {
            let paths = crate::advisor::paths(detail, meta, dd, &p.items, &p.augments);
            if !paths.is_empty() {
                section(ui, "Proven builds to compare");
            }
            for path in paths {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&path.group.name_en).font(semi(15.)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let new = path.core.len() <= 6 && path.core != p.items;
                            if ui.add_enabled(new, egui::Button::new("Use these items")).clicked() {
                                p.items = path.core.clone();
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        for id in &path.core {
                            icon(ui, self.images.get(ui.ctx(), &meta.item_icon(*id)), 34., 6.).on_hover_text(meta.item_name(*id));
                        }
                        let left = path.cost.map(|n| format!(", {} gold to go", crate::facts::thousands(n.into()))).unwrap_or_default();
                        let line = format!("{} of {} core items{left}", path.matches, path.core.len());
                        ui.add(egui::Label::new(RichText::new(line).color(DIM)).wrap());
                    });
                    if !path.links.is_empty() {
                        ui.colored_label(GOOD, path.links.join(" + "));
                    }
                    if !path.changes.is_empty() {
                        ui.label(RichText::new(format!("Compared with your items: {}", path.changes.join(", "))).font(reg(12.5)).color(DIM));
                    }
                });
            }
        }
        ui.add_space(16.);
    }

    fn presets(&mut self, ui: &mut Ui, meta: &Meta) {
        ui.horizontal(|ui| {
            field(ui, "code", &mut self.lab.code, "Paste a build code from a friend", 360., usize::MAX);
            if ui.add_enabled(!self.lab.code.trim().is_empty(), egui::Button::new("Open code")).clicked() {
                match Plan::decode(&self.lab.code, meta) {
                    Ok(plan) => {
                        self.lab.plan = plan;
                        self.lab.page = 0;
                        self.lab.notice = "Opened in the planner. Save it to keep it.".into();
                    }
                    Err(e) => self.lab.notice = e,
                }
            }
        });
        if self.cfg.plans.is_empty() && self.cfg.saved_builds.is_empty() {
            empty_state(ui, "\u{e74e}", "No presets yet", "Plan a build and give it a name to keep it here.");
            ui.vertical_centered(|ui| {
                ui.add_space(6.);
                if primary(ui, "Open the planner").clicked() {
                    self.lab.page = 0;
                }
            });
            return;
        }
        ui.add_space(8.);
        for (idx, p) in self.cfg.plans.clone().into_iter().enumerate() {
            ui.push_id(idx, |ui| {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if let Some(c) = meta.champs.get(&p.champion.to_string()) {
                            icon(ui, self.images.get(ui.ctx(), &c.image), 44., 7.);
                        }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.;
                            ui.label(RichText::new(&p.name).font(heavy(18.)));
                            let who = if p.champion == 0 { "Any champion" } else { meta.champ_name(p.champion) };
                            ui.colored_label(DIM, if p.role.is_empty() { who.to_string() } else { format!("{who}, {}", p.role.to_lowercase()) });
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Delete").clicked() {
                                self.cfg.plans.remove(idx);
                                self.lab.notice = format!("Deleted {}", p.name);
                            }
                            if ui.button("Copy code").clicked() {
                                ui.ctx().copy_text(p.code());
                                self.lab.notice = "Copied the build code".into();
                            }
                            if ui.add_enabled(!p.augments.is_empty(), egui::Button::new("Track")).on_hover_text("Follow these augments in game").clicked() {
                                self.cfg.augment_goal = p.augments.clone();
                                self.lab.notice = format!("Now tracking {}", p.name);
                            }
                            if ui.button("Edit").clicked() {
                                self.lab.plan = p.clone();
                                self.lab.page = 0;
                            }
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        for id in &p.augments {
                            let (r, resp) = ui.allocate_exact_size(vec2(38., 38.), Sense::hover());
                            aug_token(ui, r, self.images.get(ui.ctx(), &meta.aug_icon(*id).unwrap_or_default()), rarity_of(meta, *id));
                            resp.on_hover_text(combos::name(meta, *id));
                        }
                        if !p.augments.is_empty() && !p.items.is_empty() {
                            ui.add_space(8.);
                        }
                        for id in &p.items {
                            icon(ui, self.images.get(ui.ctx(), &meta.item_icon(*id)), 36., 6.).on_hover_text(meta.item_name(*id));
                        }
                    });
                })
            });
        }
        if !self.cfg.saved_builds.is_empty() {
            section(ui, "Saved from matches");
            for (index, (champion, items)) in self.cfg.saved_builds.iter().enumerate() {
                ui.horizontal(|ui| {
                    let name = meta.champ_name(*champion);
                    ui.add_sized([130., CONTROL], egui::Label::new(RichText::new(name).font(semi(14.))).truncate());
                    for id in items {
                        icon(ui, self.images.get(ui.ctx(), &meta.item_icon(*id)), 32., 5.).on_hover_text(meta.item_name(*id));
                    }
                    if ui.button("Edit").clicked() {
                        let known: Vec<_> =
                            items.iter().copied().filter(|id| meta.item_lut.contains_key(&id.to_string())).take(6).collect();
                        if known.len() < items.len() {
                            self.lab.notice = format!("{} of {} items are in this patch's data", known.len(), items.len());
                        }
                        self.lab.plan =
                            Plan { name: format!("{name} #{}", index + 1), champion: *champion, items: known, ..Default::default() };
                        self.lab.page = 0;
                    }
                });
            }
        }
    }

    fn collection(&mut self, ui: &mut Ui, meta: &Meta) {
        let records = self.lab.page == 3;
        let all = &self.history_records;
        let now = collection::now_ms();
        let periods = [(0, "All matches"), (1, "This session"), (2, "7 days"), (3, "30 days")];
        let mut save = false;
        ui.horizontal(|ui| {
            if records {
                segmented(ui, &mut self.lab.period, &periods);
            } else {
                search_box(ui, &mut self.lab.book_filter, "Find an augment", 240.);
                segmented(ui, &mut self.lab.missing, &[(false, "All"), (true, "Missing")]);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                save = ui.add_enabled(!all.is_empty(), egui::Button::new("Save image")).on_hover_text("A card of these totals to share").clicked();
            });
        });
        let games = match self.lab.period {
            _ if !records => all.as_slice(),
            1 => collection::session(all, now),
            n @ (2 | 3) => {
                let age = if n == 2 { 7 } else { 30 };
                &all[..all.partition_point(|g| now.saturating_sub(g.created_ms) <= age * 86_400_000)]
            }
            _ => all.as_slice(),
        };
        let book = collection::book(meta, games);
        let found = meta.augs.keys().filter(|id| id.parse::<u32>().ok().is_some_and(|id| book.cards.contains_key(&id))).count();
        let complete = book.pairs.values().filter(|v| **v > 0).count();
        let metrics = [
            ("Augments played", format!("{found} of {}", meta.augs.len()), Some(found as f64 / meta.augs.len().max(1) as f64), ""),
            ("Pairs completed", format!("{complete} of {}", book.pairs.len()), Some(complete as f64 / book.pairs.len().max(1) as f64), ""),
            ("Jackpots", book.jackpots.to_string(), None, "Matches with two or more completed pairs"),
            ("Sets completed", book.sets.to_string(), None, "Matches where you picked everything in your tracked set of two or more"),
        ];
        ui.add_space(6.);
        split(ui, 10., &[1.; 4], |cols| {
            for (ui, (label, value, frac, hint)) in cols.iter_mut().zip(&metrics) {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 80.), Sense::hover());
                ui.painter().rect_filled(r, 10., PANEL);
                text_at(ui, r.min + vec2(14., 11.), Align2::LEFT_TOP, label, reg(13.), DIM);
                text_at(ui, r.min + vec2(14., 31.), Align2::LEFT_TOP, value, heavy(22.), TEXT);
                if let Some(frac) = frac {
                    progress_bar(ui, Rect::from_min_size(r.min + vec2(14., 66.), vec2(r.width() - 28., 4.)), *frac, GOOD);
                }
                if !hint.is_empty() {
                    resp.on_hover_text(*hint);
                }
            }
        });
        if save {
            let mut lines = vec![collection::record(games)];
            lines.extend(metrics.iter().map(|(k, v, ..)| format!("{k}    {v}")));
            let title = if records { periods[self.lab.period].1 } else { "My collection" };
            self.lab.notice = collection::share(title, &lines).map(|p| format!("Saved {}", p.display())).unwrap_or_else(|e| e);
        }
        let mut go = None;
        if records {
            if games.is_empty() {
                empty_state(ui, "\u{e735}", "No matches in this period", "Pick a longer period, or play one.");
                return;
            }
            section_with(ui, "Best game on each champion", |ui| {
                ui.colored_label(DIM, collection::record(games));
            });
            let mut rows: Vec<_> = book.champions.iter().collect();
            rows.sort_by_key(|(_, r)| std::cmp::Reverse(r.0));
            ui.spacing_mut().item_spacing.y = 3.;
            for (id, (damage, kills, assists)) in rows {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
                ui.painter().rect_filled(r, 8., if resp.hovered() { CARD_HI } else { PANEL });
                let y = r.center().y;
                let tex = self.images.get(ui.ctx(), &meta.champs.get(&id.to_string()).map(|c| c.image.clone()).unwrap_or_default());
                paint_icon(ui, Rect::from_center_size(pos2(r.left() + 24., y), vec2(30., 30.)), tex, 6.);
                clipped_text(ui, pos2(r.left() + 50., y - 10.), meta.champ_name(*id), semi(14.5), TEXT, r.width() * 0.4 - 60.);
                for (at, value) in [
                    (0.4, format!("{} damage", crate::facts::thousands(*damage))),
                    (0.63, count(*kills, "kill")),
                    (0.8, count(*assists, "assist")),
                ] {
                    text_at(ui, pos2(r.left() + r.width() * at, y), Align2::LEFT_CENTER, &value, reg(14.), TEXT);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    go = Some(shell::Hit::Champion(*id));
                }
            }
            if !book.rare.is_empty() {
                section(ui, "Seen together only once");
                ui.colored_label(DIM, "Groups of three or more augments you've had in just one match.");
                for (ids, _) in &book.rare {
                    ui.horizontal(|ui| {
                        for id in ids {
                            let (r, resp) = ui.allocate_exact_size(vec2(34., 34.), Sense::hover());
                            aug_token(ui, r, self.images.get(ui.ctx(), &meta.aug_icon(*id).unwrap_or_default()), rarity_of(meta, *id));
                            resp.on_hover_text(combos::name(meta, *id));
                        }
                        ui.add(egui::Label::new(ids.iter().map(|id| combos::name(meta, *id)).collect::<Vec<_>>().join(", ")).truncate());
                    });
                }
            }
        } else {
            let q = norm(&self.lab.book_filter);
            let show = |count: usize, name: &str| (count == 0 || !self.lab.missing) && norm(name).contains(&q);
            let mut plan = None;
            section(ui, "Pairs");
            let pairs: Vec<_> = combos::catalog(meta)
                .into_iter()
                .map(|(a, b, kind)| (a, b, kind, book.pairs[&(a, b)], format!("{} + {}", combos::name(meta, a), combos::name(meta, b))))
                .filter(|(.., count, label)| show(*count, label))
                .collect();
            champions::tiles(ui, &pairs, 300., 46., 6., |ui, r, (a, b, kind, done, label)| {
                let resp = ui.interact(r, ui.id().with(("pair", a, b)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.painter().rect_filled(r, 8., if resp.hovered() { CARD_HI } else { PANEL });
                for (i, id) in [a, b].into_iter().enumerate() {
                    let at = pos2(r.left() + 24. + 34. * i as f32, r.center().y);
                    let tex = self.images.get(ui.ctx(), &meta.aug_icon(*id).unwrap_or_default());
                    aug_token(ui, Rect::from_center_size(at, vec2(30., 30.)), tex, rarity_of(meta, *id).filter(|_| *done > 0));
                }
                let n = if *done > 0 { done.to_string() } else { String::new() };
                let n = text_at(ui, pos2(r.right() - 14., r.center().y), Align2::RIGHT_CENTER, &n, semi(14.), GOOD);
                let ink = if *done > 0 { TEXT } else { DIM };
                clipped_text(ui, pos2(r.left() + 82., r.center().y - 9.), label, semi(13.), ink, n.left() - r.left() - 90.);
                if resp.on_hover_text(format!("{label}\n{kind}\nCompleted in {}. Click to plan it.", count(*done as u64, "match"))).clicked() {
                    plan = Some(Plan { name: kind.to_string(), augments: vec![*a, *b], ..Default::default() });
                }
            });
            section(ui, "Augments");
            let cards: Vec<_> = self
                .aug_rows
                .iter()
                .map(|r| (r, book.cards.get(&r.id).copied().unwrap_or(0)))
                .filter(|(r, n)| show(*n, &r.name))
                .collect();
            champions::tiles(ui, &cards, 190., 46., 6., |ui, r, (row, count)| {
                let resp = ui.interact(r, ui.id().with(("book", row.id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.painter().rect_filled(r, 8., if resp.hovered() { CARD_HI } else { PANEL });
                let y = r.center().y;
                let tex = self.images.get(ui.ctx(), &row.icon);
                aug_token(ui, Rect::from_center_size(pos2(r.left() + 25., y), vec2(32., 32.)), tex, Some(row.rarity).filter(|_| *count > 0));
                let n = if *count > 0 { count.to_string() } else { String::new() };
                let n = text_at(ui, pos2(r.right() - 12., y), Align2::RIGHT_CENTER, &n, semi(14.), GOOD);
                let ink = if *count > 0 { TEXT } else { DIM };
                clipped_text(ui, pos2(r.left() + 50., y - 9.), &row.name, semi(13.), ink, n.left() - r.left() - 58.);
                if resp.clicked() {
                    go = Some(shell::Hit::Augment(row.id));
                }
            });
            ui.colored_label(FAINT, "Numbers are how many of your matches each one was in.");
            if let Some(plan) = plan {
                self.lab.plan = plan;
                self.lab.page = 0;
            }
        }
        if let Some(hit) = go {
            self.open_hit(hit);
        }
    }
}

/// Small chances aren't none.
fn chance(v: f64) -> String {
    if v > 0. && v < 0.001 { "Under 0.1%".into() } else { pct(v) }
}

/// How a card goes with the others, from the short notes that fit on a badge.
fn in_words(notes: &[String]) -> String {
    let mut out: Vec<String> = vec![];
    for n in notes {
        if let (Some(kind), Some(last)) = (n.strip_prefix("Pair / "), out.last_mut()) {
            *last += &format!(" ({})", kind.to_lowercase());
        } else if let Some(cards) = n.strip_prefix("Chain of ") {
            out.push(format!("Links {cards}"));
        } else {
            out.push(match (n.strip_prefix("Pair? "), n.strip_prefix("Trigger? ")) {
                (Some(card), _) => format!("May go with {card}"),
                (_, Some(what)) if what.starts_with("Needs") => what.into(),
                (_, Some(what)) => format!("Set off by: {what}"),
                _ => n.replace("Pair with", "Goes with"),
            });
        }
    }
    out.join(". ")
}
