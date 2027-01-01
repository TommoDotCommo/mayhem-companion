use super::*;
use crate::{collection, combos, config::Plan};

/// Where a search result leads.
pub(super) const PLANNER: usize = 0;
pub(super) const PRESETS: usize = 1;
pub(super) const ODDS: usize = 2;
pub(super) const COLLECTION: usize = 3;
pub(super) const PRACTICE: usize = 4;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum View {
    #[default]
    Planner,
    Collection,
    Practice,
}

#[derive(Default)]
pub(super) struct Lab {
    pub plan: Plan,
    odds: crate::odds::Scenario,
    /// Unfold the rounds under the odds, once.
    unfold: bool,
    pub query: String,
    /// The planner's list: champions, items, augments or presets.
    pub category: usize,
    code: String,
    pub notice: String,
    pub view: View,
    book_filter: String,
    missing: bool,
    pub period: usize,
    all_bests: bool,
    pub correction: String,
    pub keys: Option<Vec<String>>,
    pub wizard: usize,
    pub preview: Option<egui::TextureHandle>,
    /// The badge in the settings, and the settings it was drawn for.
    pub badge: Option<(String, Option<egui::TextureHandle>)>,
}

impl Lab {
    pub fn show(&mut self, place: usize) {
        self.view = match place {
            COLLECTION => View::Collection,
            PRACTICE => View::Practice,
            _ => View::Planner,
        };
        self.unfold = place == ODDS;
        let list = match place {
            PLANNER => 0,
            PRESETS => 3,
            ODDS => 2,
            _ => return,
        };
        self.category = list;
        self.query.clear();
    }
}

fn rarity_of(meta: &Meta, id: u32) -> Option<usize> {
    meta.augs.get(&id.to_string()).and_then(|a| RARITIES.iter().position(|r| r.0 == a.rarity))
}

/// A slot of the build being planned: a click takes out what's in it, or shows what could go there.
fn slot(ui: &mut Ui, size: f32, tex: Option<egui::TextureId>, name: Option<&str>, augment: Option<Option<usize>>) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let ink = if resp.hovered() { ACCENT } else { BORDER };
    match (name, augment) {
        (Some(_), Some(rarity)) => aug_token(ui, r, tex, rarity),
        (Some(_), None) => paint_icon(ui, r, tex, INNER),
        (None, Some(_)) => card_frame(ui, r.shrink(1.), size * 0.18, None, FIELD, 1.),
        (None, None) => {
            ui.painter().rect(r.shrink(0.5), INNER, FIELD, Stroke::new(1.0_f32, ink));
        }
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let Some(name) = name else {
        text_at(ui, r.center(), Align2::CENTER_CENTER, "\u{e710}", symbol(13.), if resp.hovered() { ACCENT } else { FAINT });
        return resp.on_hover_text(if augment.is_some() { "Choose an augment" } else { "Choose an item" }).clicked();
    };
    if resp.hovered() {
        ui.painter().rect_filled(r, INNER, Color32::from_black_alpha(150));
        text_at(ui, r.center(), Align2::CENTER_CENTER, "\u{e711}", symbol(14.), TEXT);
    }
    resp.on_hover_text(format!("{name}\nClick to remove")).clicked()
}

impl App {
    pub(super) fn tab_lab(&mut self, ctx: &egui::Context, meta: &Meta) {
        self.load_history(true);
        let before = (self.cfg.plans.clone(), self.cfg.augment_goal.clone());
        page(ctx, |ui| {
            ui.horizontal(|ui| {
                title(ui, "Lab");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    segmented(ui, &mut self.lab.view, &[(View::Planner, "Planner"), (View::Practice, "Practice"), (View::Collection, "Collection")]);
                });
            });
            ui.add_space(8.);
            match self.lab.view {
                View::Planner => self.planner(ui, meta),
                View::Practice => page_scroll(ui, "practice", |ui| self.practice(ui, meta)),
                View::Collection => page_scroll(ui, "collection", |ui| self.collection(ui, meta)),
            }
        });
        if before.0 != self.cfg.plans || before.1 != self.cfg.augment_goal {
            self.save_preferences();
        }
    }

    /// Open a build in the planner, without what this patch doesn't have.
    pub(super) fn open_plan(&mut self, meta: &Meta, mut plan: Plan) {
        let all = plan.items.len() + plan.augments.len();
        plan.items.retain(|id| meta.item_lut.contains_key(&id.to_string()));
        plan.augments.retain(|id| meta.augs.contains_key(&id.to_string()));
        let left = plan.items.len() + plan.augments.len();
        if left < all {
            self.lab.notice = format!("{left} of {all} items and augments are in this patch");
        }
        self.lab.plan = plan;
        self.lab.view = View::Planner;
        self.tab = Tab::Lab;
    }

    /// How likely a match is to offer the plan's augments.
    fn odds(&mut self, ui: &mut Ui, meta: &Meta) {
        if self.lab.unfold {
            ui.scroll_to_cursor(Some(Align::Min));
        }
        section(ui, "Chance of being offered");
        let p = &self.lab.plan;
        let detail = self.data.champ_cached(p.champion);
        let targets = p.augments.clone();
        if targets.is_empty() {
            self.lab.unfold = false;
            ui.colored_label(DIM, "Add augments to see how likely a match is to offer them.");
            return;
        }
        if p.champion != 0 && detail.is_none() {
            ui.spinner(); // the plan above loads it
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
        match rows.zip(base) {
            Some((rows, base)) => card(ui, |ui| {
                let w = ui.available_width();
                ui.set_width(w);
                let n = targets.len();
                let mut lines: Vec<(String, Vec<String>)> = vec![];
                if n > 1 {
                    lines.push(("Any of them".into(), rows.iter().map(|r| chance(r.any)).collect()));
                }
                lines.push((if n > 1 { format!("All {n}") } else { "To see it".into() }, rows.iter().map(|r| chance(r.all)).collect()));
                lines.push((if n > 1 { format!("All {n}, no rerolls") } else { "Without rerolls".into() }, base.iter().map(|r| chance(r.all)).collect()));
                let first = (w * 0.27).min(150.);
                let col = (w - first) / rows.len() as f32;
                let (r, _) = ui.allocate_exact_size(vec2(w, 30. + 28. * lines.len() as f32 + 14.), Sense::hover());
                let x = |c: usize| r.left() + first + col * c as f32;
                for (c, row) in rows.iter().enumerate() {
                    let head = if c == 0 { "Round 1".into() } else { format!("By round {}", c + 1) };
                    clipped_text(ui, pos2(x(c), r.top()), &head, reg(13.), DIM, col - 6.);
                    let bar = Rect::from_min_size(pos2(x(c), r.bottom() - 7.), vec2(col - 14., 7.));
                    let mut left = bar.left();
                    for (i, v) in row.rarity.iter().enumerate() {
                        let w = bar.width() * *v as f32;
                        ui.painter().rect_filled(Rect::from_min_size(pos2(left, bar.top()), vec2((w - 1.).max(0.), 7.)), 2., rgb(RARITIES[i].2));
                        left += w;
                    }
                    let tip = RARITIES.iter().zip(row.rarity).map(|(r, v)| format!("{} {}", r.1, pct(v))).collect::<Vec<_>>();
                    ui.interact(bar.expand(4.), ui.id().with(("rarity-bar", c)), Sense::hover()).on_hover_text(tip.join("\n"));
                }
                for (i, (label, values)) in lines.iter().enumerate() {
                    let y = r.top() + 24. + 28. * i as f32;
                    clipped_text(ui, pos2(r.left(), y + 2.), label, reg(13.5), DIM, first - 8.);
                    for (c, v) in values.iter().enumerate() {
                        let (font, ink) = if i == 0 { (heavy(18.), TEXT) } else { (semi(14.), DIM) };
                        clipped_text(ui, pos2(x(c), y + if i == 0 { 0. } else { 2. }), v, font, ink, col - 6.);
                    }
                }
                clipped_text(ui, pos2(r.left(), r.bottom() - 13.), "Rarity", reg(13.5), DIM, first - 8.);
            }),
            None if missing => {
                ui.colored_label(WARN, "One of these augments is left out below, or has no games on this champion. Put it back or change champion.");
            }
            None => {
                ui.colored_label(WARN, "Those rarities can't follow each other, or one of them has no cards left. Change the rounds below.");
            }
        }

        egui::CollapsingHeader::new("Rounds and rerolls").open(std::mem::take(&mut self.lab.unfold).then_some(true)).show(ui, |ui| {
            ui.colored_label(DIM, "In a match, set the rarities you've already had. Each round's odds depend on the one before.");
            for r in 0..4 {
                ui.push_id(r, |ui| {
                    ui.horizontal(|ui| {
                        let mut played = r < s.rounds;
                        if ui.add_enabled(r > 0, egui::Checkbox::new(&mut played, format!("Round {}", r + 1))).changed() {
                            s.rounds = if played { r + 1 } else { r };
                        }
                        ui.add_enabled_ui(r < s.rounds, |ui| {
                            let name = |k: Option<usize>| k.map_or("Rarity unknown", |i| RARITIES[i].1);
                            dropdown(ui, "rarity", name(s.known[r]), 142., |ui| {
                                for k in [None, Some(0), Some(1), Some(2)] {
                                    ui.selectable_value(&mut s.known[r], k, name(k));
                                }
                            });
                            ui.colored_label(DIM, "Rerolls");
                            ui.add(egui::DragValue::new(&mut s.rolls[r]).range(0..=3)).on_hover_text("Drag, or click to type");
                        });
                    });
                });
            }
            if button(ui, "Reset").clicked() {
                *s = Default::default();
            }
        });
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
        split(ui, 24., &[1., 2.], |cols| {
            cols[0].set_height(h);
            self.catalogue(&mut cols[0], meta);
            let ui = &mut cols[1];
            let art = self.behind(meta, self.lab.plan.champion, 0.7);
            set_words(ui.ctx(), ui.max_rect().left());
            page_scroll(ui, "plan", |ui| {
                self.plan(ui, meta, art);
                self.odds(ui, meta);
                self.proven(ui, meta);
                ui.add_space(16.);
            });
        });
    }

    fn catalogue(&mut self, ui: &mut Ui, meta: &Meta) {
        if segmented(ui, &mut self.lab.category, &[(0, "Champion"), (1, "Items"), (2, "Augments"), (3, "Presets")]) {
            self.lab.query.clear();
        }
        if self.lab.category == 3 {
            return self.presets(ui, meta);
        }
        let rated = if self.lab.category == 2 { self.plan_ratings(meta) } else { None };
        let lab = &mut self.lab;
        let p = &mut lab.plan;
        let w = ui.available_width();
        search_box(ui, &mut lab.query, "Search this patch", w);
        if let Some((_, build)) = &rated {
            let with = if build.is_empty() { String::new() } else { format!(" with {build}") };
            ui.label(RichText::new(format!("Strongest first for {}{with}", meta.champ_name(p.champion))).font(reg(12.5)).color(DIM));
        }
        let q = norm(&lab.query);
        let mut list: Vec<(u32, &str, String)> = match lab.category {
            0 => meta.champs.iter().filter_map(|(id, c)| Some((id.parse().ok()?, c.name_en.as_str(), c.tags.join(", ")))).collect(),
            1 => meta.item_lut.iter().filter_map(|(id, c)| Some((id.parse().ok()?, c.e.as_str(), format!("{:.0} gold", c.p)))).collect(),
            _ => meta.augs.iter().filter_map(|(id, c)| Some((id.parse().ok()?, c.name_en.as_str(), String::new()))).collect(),
        };
        list.retain(|(_, n, _)| norm(n).contains(&q));
        list.sort_by_key(|(_, n, _)| *n);
        let gain = |id: u32| rated.as_ref().and_then(|(r, _)| r.get(&id)).filter(|r| !r.global).map(|r| r.overall.delta);
        if rated.is_some() {
            let last = f64::NEG_INFINITY;
            list.sort_by(|a, b| gain(b.0).unwrap_or(last).total_cmp(&gain(a.0).unwrap_or(last)));
            list.iter_mut().for_each(|l| l.2 = gain(l.0).map_or("no games".into(), |g| format!("{:+.1}", (g * 1000.).round() / 10. + 0.)));
        }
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
                    ui.painter().rect_filled(r, INNER, CARD_HI);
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
                let d = text_at(ui, pos2(r.right() - 32., y), Align2::RIGHT_CENTER, detail, reg(12.5), gain(id).map_or(DIM, wr_color));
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

    /// Every card for the champion and items being planned, and the name of the build they make.
    fn plan_ratings(&mut self, meta: &Meta) -> Option<(Arc<HashMap<u32, AugRating>>, String)> {
        let cid = self.lab.plan.champion;
        let detail = self.data.champ_cached(cid)?;
        let kit = self.kit(cid);
        let build = kit.as_ref().and_then(|k| k.guess(&self.lab.plan.items)).filter(|g| g.1 > 0).map(|g| g.0);
        let name = build.zip(kit).map(|(b, k)| crate::builds::name(&k.list[b].key)).unwrap_or_default();
        Some((self.ratings_for(meta, &detail, cid, build), name))
    }

    fn plan(&mut self, ui: &mut Ui, meta: &Meta, art: bool) {
        let dd = self.data.items_cached();
        if dd.is_none() {
            self.data.load_async("items".into(), |d| d.items().map(|_| ()), repaint);
        }
        let detail = self.data.champ_cached(self.lab.plan.champion);
        if self.lab.plan.champion != 0 && detail.is_none() {
            let id = self.lab.plan.champion;
            self.data.load_async(format!("champ{id}"), move |d| d.champ(id).map(|_| ()), repaint);
        }
        let rated = self.plan_ratings(meta);
        let kit = self.kit(self.lab.plan.champion);
        let lab = &mut self.lab;
        let p = &mut lab.plan;
        let empty = p.items.is_empty() && p.augments.is_empty();
        ui.horizontal(|ui| {
            if let Some(c) = meta.champs.get(&p.champion.to_string()).filter(|_| !art) {
                icon(ui, self.images.get(ui.ctx(), &c.image), 66., ROUND);
                ui.add_space(4.);
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(if p.champion == 0 { "Any champion" } else { meta.champ_name(p.champion) }).font(heavy(34.)));
                ui.horizontal(|ui| {
                    let label = if p.role.is_empty() { "Any role" } else { &p.role }.to_string();
                    dropdown(ui, "role", &label, 122., |ui| {
                        for role in std::iter::once("").chain(champions::ROLES) {
                            ui.selectable_value(&mut p.role, role.to_string(), if role.is_empty() { "Any role" } else { role });
                        }
                    });
                    let w = ui.available_width() - 118.;
                    field(ui, "name", &mut p.name, "Name this build", w, 48);
                    let named = !p.name.trim().is_empty();
                    let save = ui.add_enabled_ui(named && !empty, |ui| primary(ui, "Save preset")).inner;
                    if save.on_disabled_hover_text("Name the build and add something to it first").clicked() {
                        match self.cfg.plans.iter_mut().find(|v| v.name == p.name) {
                            Some(old) => *old = p.clone(),
                            None => self.cfg.plans.push(p.clone()),
                        }
                        lab.notice = format!("Saved {}", p.name);
                    }
                });
            });
        });

        let cost: f64 = p.items.iter().filter_map(|id| meta.item_lut.get(&id.to_string())).fold(0., |sum, i| sum + i.p);
        section_with(ui, "Items", |ui| {
            if !p.items.is_empty() {
                ui.label(RichText::new(format!("{} gold", crate::facts::thousands(cost as u64))).font(semi(14.)));
            }
        });
        ui.horizontal(|ui| {
            for i in 0..6 {
                let id = p.items.get(i).copied();
                let tex = id.and_then(|id| self.images.get(ui.ctx(), &meta.item_icon(id)));
                if slot(ui, 60., tex, id.map(|id| meta.item_name(id)).as_deref(), None) {
                    match id {
                        Some(_) => drop(p.items.remove(i)),
                        None => lab.category = 1,
                    }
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
            if let Some((_, build)) = rated.as_ref().filter(|(_, build)| !build.is_empty()) {
                ui.colored_label(DIM, format!("Win rates with {build}"));
            }
            if !self.cfg.augment_goal.is_empty() && p.augments != self.cfg.augment_goal && link(ui, "Use my set").clicked() {
                p.augments = self.cfg.augment_goal.clone();
            }
        });
        // two by two, each on a card of its own
        const HIGH: f32 = 84.;
        let chosen = p.augments.clone();
        for row in 0..2 {
            split(ui, 10., &[1., 1.], |cols| {
                for (i, ui) in cols.iter_mut().enumerate() {
                    let at = row * 2 + i;
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), HIGH), Sense::hover());
                    ui.painter().rect_filled(r, ROUND, CARD);
                    let token = Rect::from_center_size(pos2(r.left() + 42., r.center().y), vec2(56., 56.));
                    let mut spot = ui.new_child(egui::UiBuilder::new().max_rect(token).id_salt(at));
                    let (x, room) = (token.right() + 12., r.right() - token.right() - 24.);
                    let Some((id, a)) = chosen.get(at).and_then(|id| Some((*id, meta.augs.get(&id.to_string())?))) else {
                        if slot(&mut spot, 56., None, None, Some(None)) {
                            lab.category = 2;
                        }
                        text_at(ui, pos2(x, r.center().y), Align2::LEFT_CENTER, &format!("{} augment", ordinal(at as u32 + 1)), semi(14.), FAINT);
                        continue;
                    };
                    let tex = self.images.get(ui.ctx(), &meta.aug_icon(id).unwrap_or_default());
                    if slot(&mut spot, 56., tex, Some(&a.name_en), Some(rarity_of(meta, id))) {
                        p.augments.retain(|x| *x != id);
                    }
                    clipped_text(ui, pos2(x, r.top() + 11.), &a.name_en, semi(15.), TEXT, room);
                    let rating = rated.as_ref().and_then(|(ratings, _)| ratings.get(&id)).filter(|r| !r.global).map(|r| r.overall);
                    if let Some(o) = rating {
                        let wr = text_at(ui, pos2(x, r.top() + 42.), Align2::LEFT_CENTER, &pct(o.wr), semi(15.), wr_color(o.delta));
                        clipped_text(ui, pos2(wr.right() + 7., r.top() + 33.), &format!("in {}", in_games(o.games)), reg(13.), DIM, r.right() - wr.right() - 19.);
                    } else if detail.as_ref().is_some_and(|d| !d.pool.is_empty()) {
                        clipped_text(ui, pos2(x, r.top() + 33.), "no games on this champion", reg(13.), WARN, room);
                    }
                    // what it needs says more than what it gives
                    let notes = in_words(&crate::advisor::interactions(meta, kit.as_deref(), p.champion, &p.augments, id, &p.items));
                    let kinds = meta.kinds(a).join(", ");
                    let line = if notes.is_empty() { &kinds } else { &notes };
                    let line = clipped_text(ui, pos2(x, r.top() + 54.), line, reg(13.), DIM, room);
                    if !notes.is_empty() {
                        let tip = format!("{kinds}\n{notes}\nPossible links. Check the exact trigger in game.");
                        ui.interact(line, ui.id().with(("notes", at)), Sense::hover()).on_hover_text(tip);
                    }
                }
            });
            ui.add_space(4.);
        }
        for (k, v) in combos::tracker(meta, kit.as_deref(), &p.augments, &[], &[], detail.as_ref().map(|d| d.pool.as_slice()).unwrap_or_default()) {
            let (state, kind) = k.split_once(" · ").unwrap_or((&k, ""));
            let state = if state == "Possible" { "Possible pair" } else { "Completed pair" };
            ui.colored_label(DIM, format!("{state}: {v} ({})", kind.to_lowercase()));
        }
        if empty {
            ui.add_space(6.);
            ui.colored_label(DIM, "Pick a champion, up to six items and up to four augments from the list, or open a preset. Click a slot to empty it.");
        }
        ui.add_space(12.);
        ui.horizontal_wrapped(|ui| {
            if button_if(ui, !p.augments.is_empty(), "Track augments")
                .on_hover_text("Make these your set, so Live and the in-game panel follow them")
                .clicked()
            {
                self.cfg.augment_goal = p.augments.clone();
                lab.notice = "Now tracking these augments in game".into();
            }
            if button_if(ui, !empty, "Copy code").clicked() {
                ui.ctx().copy_text(p.code());
                lab.notice = "Copied the build code".into();
            }
            if button(ui, "Clear").clicked() {
                *p = Plan::default();
            }
        });
    }

    fn proven(&mut self, ui: &mut Ui, meta: &Meta) {
        let p = &mut self.lab.plan;
        if let (Some(detail), Some(dd)) = (self.data.champ_cached(p.champion), self.data.items_cached()) {
            let paths = crate::advisor::paths(&detail, meta, &dd, &p.items, &p.augments, |_| 0);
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
                            if button_if(ui, new, "Use these items").clicked() {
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
    }

    fn presets(&mut self, ui: &mut Ui, meta: &Meta) {
        ui.horizontal(|ui| {
            let w = ui.available_width() - 68.;
            field(ui, "code", &mut self.lab.code, "Paste a build code from a friend", w, usize::MAX);
            if button_if(ui, !self.lab.code.trim().is_empty(), "Open").clicked() {
                match Plan::decode(&self.lab.code, meta) {
                    Ok(plan) => {
                        self.lab.plan = plan;
                        self.lab.code.clear();
                        self.lab.notice = "Opened the build. Save it to keep it.".into();
                    }
                    Err(e) => self.lab.notice = e,
                }
            }
        });
        ui.add_space(4.);
        if self.cfg.plans.is_empty() {
            ui.colored_label(DIM, "No presets yet. Plan a build, give it a name and save it to keep it here. Builds you save from a match come here too.");
            return;
        }
        let (mut open, mut gone) = (None, None);
        ScrollArea::vertical().id_salt("presets").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.;
            for (i, plan) in self.cfg.plans.iter().enumerate() {
                let on = plan.name == self.lab.plan.name;
                let (clicked, delete) = ui.push_id(i, |ui| preset_row(ui, &mut self.images, meta, plan, on, true)).inner;
                open = clicked.then(|| plan.clone()).or(open.take());
                gone = delete.then_some(i).or(gone);
            }
        });
        if let Some(plan) = open {
            self.open_plan(meta, plan);
        }
        if let Some(i) = gone {
            self.lab.notice = format!("Deleted {}", self.cfg.plans.remove(i).name);
        }
    }

    fn collection(&mut self, ui: &mut Ui, meta: &Meta) {
        let all = &self.history_records;
        let now = collection::now_ms();
        let periods = [(0, "All matches"), (1, "This session"), (2, "7 days"), (3, "30 days")];
        let (mut save, mut card, mut go) = (false, None, None);
        ui.horizontal(|ui| {
            segmented(ui, &mut self.lab.period, &periods);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                save = button_if(ui, !all.is_empty(), "Share").on_hover_text("A picture of these totals, to paste anywhere").clicked();
            });
        });
        let games = match self.lab.period {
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
        let totals = [
            (format!("{found} of {}", meta.augs.len()), TEXT, "augments played".to_string(), String::new()),
            (format!("{complete} of {}", book.pairs.len()), TEXT, "pairs completed".into(), String::new()),
            (book.sets.to_string(), TEXT, "sets completed".into(), "Matches where you picked everything in your tracked set of two or more".into()),
        ];
        ui.add_space(6.);
        figures(ui, &totals);
        if save {
            let title = ["My Mayhem so far", "My last session", "My last 7 days", "My last 30 days"][self.lab.period];
            let more = totals.iter().map(|(value, _, what, _)| (value.clone(), what.clone())).collect();
            card = Some(share::Card::of_all(title, games, meta, more));
        }
        section_with(ui, "Augments", |ui| {
            segmented(ui, &mut self.lab.missing, &[(false, "All"), (true, "Missing")]);
            search_box(ui, &mut self.lab.book_filter, "Find an augment", 220.);
        });
        let (q, missing) = (norm(&self.lab.book_filter), self.lab.missing);
        let show = |count: usize, name: &str| (count == 0 || !missing) && norm(name).contains(&q);
        let mut cards: Vec<_> = self.aug_rows.iter().map(|r| (r, book.cards.get(&r.id).copied().unwrap_or(0))).filter(|(r, n)| show(*n, &r.name)).collect();
        if missing || !q.is_empty() {
            // somebody looks for one, so they go by name
            champions::tiles(ui, &cards, 190., 46., 6., |ui, r, (row, count)| {
                let resp = ui.interact(r, ui.id().with(("book", row.id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.painter().rect_filled(r, ROUND, if resp.hovered() { CARD_HI } else { CARD });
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
        } else {
            // a wall of all of them, which lights up as they're played
            cards.sort_by_key(|(row, n)| (row.rarity, std::cmp::Reverse(*n)));
            for some in cards.chunk_by(|a, b| a.0.rarity == b.0.rarity) {
                let found = some.iter().filter(|(_, n)| *n > 0).count();
                shelf::collected(ui, some[0].0.rarity, found, some.len(), |ui| champions::tiles(ui, some, 42., 42., 6., |ui, r, (row, count)| {
                    let resp = ui.interact(r, ui.id().with(("wall", row.id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                    let near = resp.hovered() || resp.has_focus();
                    let token = Rect::from_center_size(r.center(), egui::Vec2::splat(if near { 46. } else { 42. }));
                    let mut dark = ui.new_child(egui::UiBuilder::new().max_rect(r));
                    dark.multiply_opacity(if *count > 0 || near { 1. } else { 0.26 });
                    aug_token(&dark, token, self.images.get(ui.ctx(), &row.icon), Some(row.rarity));
                    if *count > 1 {
                        // as many as there are of something in a bag
                        let n = ui.painter().layout_no_wrap(count.to_string(), semi(11.5), TEXT);
                        let at = Rect::from_min_size(token.max - n.size() - vec2(5., 0.), n.size() + vec2(7., 0.));
                        ui.painter().rect_filled(at, 3., INK);
                        ui.painter().galley(at.min + vec2(3.5, 0.), n, TEXT);
                    }
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &row.name));
                    let had = if *count > 0 { format!("In {} of yours", crate::ui::count(*count as u64, "match")) } else { "Not played yet".into() };
                    if resp.on_hover_text(format!("{}\n{had}", row.name)).clicked() {
                        go = Some(shell::Hit::Augment(row.id));
                    }
                }));
            }
        }
        section_with(ui, "Your best on each champion", |ui| {
            if !games.is_empty() {
                ui.colored_label(DIM, collection::record(games));
            }
        });
        if games.is_empty() {
            ui.colored_label(DIM, if self.lab.period > 0 { "No matches in this period." } else { "Your best damage, kills and assists appear here." });
        }
        let mut rows: Vec<_> = book.champions.iter().collect();
        rows.sort_by_key(|(_, r)| std::cmp::Reverse(r.0));
        ui.spacing_mut().item_spacing.y = 3.;
        const FEW: usize = 5;
        let many = rows.len();
        if !self.lab.all_bests {
            rows.truncate(FEW);
        }
        for (id, (damage, kills, assists)) in rows {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
            ui.painter().rect_filled(r, ROUND, if resp.hovered() { CARD_HI } else { CARD });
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
        if many > FEW {
            let label = if self.lab.all_bests { "Show fewer".into() } else { format!("Show all {many} champions") };
            if link(ui, &label).clicked() {
                self.lab.all_bests = !self.lab.all_bests;
            }
        }
        let mut plan = None;
        section(ui, "Pairs");
        let pairs: Vec<_> = combos::catalog(meta)
            .into_iter()
            .map(|(a, b, kind)| (a, b, kind, book.pairs[&(a, b)], format!("{} + {}", combos::name(meta, a), combos::name(meta, b))))
            .filter(|(.., count, label)| show(*count, label))
            .collect();
        champions::tiles(ui, &pairs, 300., 46., 6., |ui, r, (a, b, kind, done, label)| {
            let resp = ui.interact(r, ui.id().with(("pair", a, b)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            ui.painter().rect_filled(r, ROUND, if resp.hovered() { CARD_HI } else { CARD });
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
        ui.colored_label(FAINT, "Numbers are how many of your matches each one was in.");
        if let Some(plan) = plan {
            self.open_plan(meta, plan);
        }
        ui.add_space(16.);
        if let Some(hit) = go {
            self.open_hit(hit);
        }
        if let Some(card) = card {
            self.share(card);
        }
    }
}

/// A saved build: who it's for, its cards and its items. Returns whether it was clicked, and whether to delete it.
pub(super) fn preset_row(ui: &mut Ui, images: &mut Images, meta: &Meta, p: &Plan, on: bool, delete: bool) -> (bool, bool) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6., 62.), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, &p.name));
    ui.painter().rect_filled(r, ROUND, if on || resp.hovered() || resp.has_focus() { CARD_HI } else { CARD });
    let mut left = r.left() + 14.;
    if let Some(c) = meta.champs.get(&p.champion.to_string()) {
        paint_icon(ui, Rect::from_min_size(pos2(r.left() + 10., r.top() + 9.), vec2(44., 44.)), images.get(ui.ctx(), &c.image), INNER);
        left += 50.;
    }
    let mut right = r.right() - 12.;
    let mut gone = false;
    if delete {
        let at = Rect::from_center_size(pos2(r.right() - 20., r.center().y), vec2(28., 28.));
        let bin = ui.interact(at, ui.id().with("delete"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        text_at(ui, at.center(), Align2::CENTER_CENTER, "\u{e74d}", symbol(14.), if bin.hovered() { BAD } else { FAINT });
        gone = bin.on_hover_text("Delete this preset").clicked();
        right = at.left() - 6.;
    }
    clipped_text(ui, pos2(left, r.top() + 8.), &p.name, semi(14.5), TEXT, right - left);
    let mut x = left;
    let y = r.top() + 43.;
    // as large as fits: four augments and six items at most
    let pitch = ((right - left - 6.) / (p.augments.len() + p.items.len()).max(1) as f32).min(25.);
    let side = pitch - 3.;
    let at = |x: f32| Rect::from_center_size(pos2(x + side / 2., y), vec2(side, side));
    for id in &p.augments {
        let tex = images.get(ui.ctx(), &meta.aug_icon(*id).unwrap_or_default());
        aug_token(ui, at(x), tex, rarity_of(meta, *id));
        x += pitch;
    }
    x += if p.augments.is_empty() { 0. } else { 6. };
    for id in &p.items {
        paint_icon(ui, at(x), images.get(ui.ctx(), &meta.item_icon(*id)), 4.);
        x += pitch;
    }
    let who = if p.champion == 0 { "Any champion" } else { meta.champ_name(p.champion) };
    let who = if p.role.is_empty() { who.to_string() } else { format!("{who}, {}", p.role.to_lowercase()) };
    let cards = p.augments.iter().map(|id| combos::name(meta, *id));
    let all: Vec<_> = std::iter::once(who).chain(cards).chain(p.items.iter().map(|id| meta.item_name(*id))).collect();
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(all.join("\n"));
    (resp.clicked() && !gone, gone)
}

/// Small chances aren't none.
fn chance(v: f64) -> String {
    if v > 0. && v < 0.001 { "Under 0.1%".into() } else { pct(v) }
}

/// What a card needs and may go with, from the short notes that fit on a badge. Known pairs are listed apart.
fn in_words(notes: &[String]) -> String {
    let mut out: Vec<String> = vec![];
    let mut known = false;
    for n in notes {
        if let Some(kind) = n.strip_prefix("Pair / ") {
            if let Some(last) = out.last_mut().filter(|_| !known) {
                *last += &format!(" ({})", kind.to_lowercase());
            }
            continue;
        }
        known = n.starts_with("Pair with ");
        match (n.strip_prefix("Pair? "), n.strip_prefix("Trigger? ")) {
            _ if known => {}
            (Some(card), _) => out.push(format!("May go with {card}")),
            (_, Some(what)) if what.starts_with("Needs") => out.push(what.into()),
            (_, Some(what)) => out.push(format!("Set off by: {what}")),
            _ => out.push(n.clone()),
        }
    }
    out.join(". ")
}

#[test]
fn notes_read_as_a_sentence_and_leave_known_pairs_out() {
    let notes = ["Needs Heartsteel", "Pair with Firebrand", "Pair / On-hit", "Pair? Tap Dancer", "Pair / Crit"].map(String::from);
    assert_eq!(in_words(&notes), "Needs Heartsteel. May go with Tap Dancer (crit)");
    let measured = ["Pair with Terror, +4.2 pts", "Needs Heartsteel", "Pair with Firebrand", "Pair / On-hit"].map(String::from);
    assert_eq!(in_words(&measured), "Needs Heartsteel");
    assert_eq!(in_words(&["Weaker with Terror, \u{2212}1.5 pts".into()]), "Weaker with Terror, \u{2212}1.5 pts");
}
