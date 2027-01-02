//! Every champion on tier shelves, and the page each one opens.
use super::*;
use crate::history::Summary;

pub(super) const ROLES: [&str; 6] = ["Fighter", "Tank", "Mage", "Marksman", "Assassin", "Support"];
const BUFF: Color32 = Color32::from_rgb(0x12, 0x3b, 0x3c);
const NERF: Color32 = Color32::from_rgb(0x47, 0x12, 0x38);

/// How many tiles of at least `min` fit across, and how wide each is.
pub(super) fn fit(avail: f32, min: f32, gap: f32) -> (usize, f32) {
    let n = ((avail + gap) / (min + gap)).floor().max(1.);
    (n as usize, ((avail - gap * (n - 1.)) / n).floor())
}

/// Tiles in rows; rows that are scrolled away only take up space.
pub(super) fn tiles<T>(ui: &mut Ui, list: &[T], min: f32, height: f32, gap: f32, mut tile: impl FnMut(&mut Ui, Rect, &T)) {
    let (n, w) = fit(ui.available_width(), min, gap);
    ui.spacing_mut().item_spacing.y = gap;
    for row in list.chunks(n) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        if ui.is_rect_visible(r) {
            for (i, item) in row.iter().enumerate() {
                tile(ui, Rect::from_min_size(r.min + vec2(i as f32 * (w + gap), 0.), vec2(w, height)), item);
            }
        }
    }
}

/// "6W 3L"
pub(super) fn won_lost(s: Summary) -> String {
    format!("{}W {}L", s.wins, s.games - s.wins)
}

/// Points on to the next thing in a row.
fn next_mark(ui: &mut Ui, height: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(9., height), Sense::hover());
    text_at(ui, r.center(), Align2::CENTER_CENTER, "\u{e76c}", symbol(9.), FAINT);
}

impl App {
    /// A portrait with its name and one line under it.
    pub(super) fn champ_tile(&mut self, ui: &mut Ui, meta: &Meta, r: Rect, cid: u32, line: (&str, Color32), rating: Option<&ChampRating>) -> bool {
        let Some(info) = meta.champs.get(&cid.to_string()) else { return false };
        let resp = ui.interact(r, ui.id().with(("champ", cid)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &info.name_en));
        if resp.hovered() || resp.has_focus() {
            ui.painter().rect_filled(r, INNER, CARD_HI);
            self.mark.over(champion_rating(info, &self.cfg).mood());
        }
        let side = (r.height() - 44.).min(r.width() - 12.);
        let face = Rect::from_min_size(pos2(r.center().x - side / 2., r.top() + 6.), vec2(side, side));
        let tex = self.tex(ui.ctx(), &info.image);
        paint_icon(ui, if resp.hovered() { face.expand(2.) } else { face }, tex, INNER);
        if let Some(rating) = rating {
            match rating.tier() {
                Some(tier) => drop(tier_until(ui, pos2(face.right() + 3., face.top() + 9.), tier, 23.)),
                None => {
                    // it needs something behind it to be read on a portrait
                    let at = Rect::from_min_size(pos2(face.right() - 22., face.top()), vec2(22., 24.));
                    ui.painter().rect_filled(at, Rounding { ne: INNER, sw: INNER, ..Default::default() }, BG);
                    text_at(ui, at.center(), Align2::CENTER_CENTER, UNSURE, heavy(17.), DIM);
                }
            }
        }
        if self.cfg.favorites.contains(&cid) {
            text_at(ui, face.left_top() + vec2(3., 1.), Align2::LEFT_TOP, "★", semi(13.), TEXT);
        }
        let name = elide(ui, &info.name_en, semi(13.), r.width() - 4.);
        text_at(ui, pos2(r.center().x, face.bottom() + 11.), Align2::CENTER_CENTER, &name, semi(13.), TEXT);
        text_at(ui, pos2(r.center().x, face.bottom() + 27.), Align2::CENTER_CENTER, line.0, reg(12.), line.1);
        resp.on_hover_ui(|ui| {
            ui.label(RichText::new(&info.name_en).font(heavy(17.)));
            ui.colored_label(DIM, info.tags.join(", "));
            let rating = champion_rating(info, &self.cfg);
            ui.label(format!("{} win rate in {}", pct(rating.wr), in_games(rating.games)));
            if rating.tier().is_none() {
                ui.colored_label(DIM, TOO_FEW);
            }
            let mut mine = Summary::default();
            self.history_records.iter().filter(|g| g.champion == cid).for_each(|g| mine.add(g));
            if mine.games > 0 {
                ui.label(format!("You won {} of {}", mine.wins, count(mine.games, "match")));
            }
        })
        .clicked()
    }

    /// Your own results on each champion.
    pub(super) fn own_records(&self) -> HashMap<u32, Summary> {
        let mut out = HashMap::<u32, Summary>::new();
        for g in &self.history_records {
            out.entry(g.champion).or_default().add(g);
        }
        out
    }

    pub(super) fn sample_filter(&mut self, ui: &mut Ui) {
        let old = self.cfg.min_sample;
        let name = |n: u32| if n == 0 { "All samples".to_string() } else { format!("{n}+ games") };
        dropdown(ui, "minimum-games", &name(old), 132., |ui| {
            for n in [0, 100, 200, 500, 1000, 5000] {
                ui.selectable_value(&mut self.cfg.min_sample, n, name(n));
            }
        })
        .on_hover_text("Hide anything with fewer games than this");
        if old != self.cfg.min_sample {
            self.save_preferences();
        }
    }

    pub(super) fn tab_champions(&mut self, ctx: &egui::Context, meta: &Arc<Meta>) {
        self.load_history(true);
        page(ctx, |ui| match self.selected {
            Some(cid) => {
                let import = self.shared.read().unwrap().champ_select.as_ref().is_some_and(|c| c.my_champ == cid);
                page_scroll(ui, &format!("champion-{cid}"), |ui| self.champion_page(ui, meta, cid, import, true));
            }
            None => self.champion_wall(ui, meta),
        });
    }

    fn champion_wall(&mut self, ui: &mut Ui, meta: &Meta) {
        let mut enter = false;
        ui.horizontal(|ui| {
            title(ui, "Champions");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.sample_filter(ui);
                let resp = search_box(ui, &mut self.search, "Filter champions", 230.);
                enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            });
        });
        ui.add_space(4.);
        let mine = self.own_records();
        ui.horizontal(|ui| {
            let mut role = self.role;
            let options: Vec<_> = std::iter::once((None, "All")).chain(ROLES.map(|r| (Some(r), r))).collect();
            segmented(ui, &mut role, &options);
            self.role = role;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if segmented(ui, &mut self.cfg.champion_table, &[(false, "Tiles"), (true, "Table")]) {
                    self.save_preferences();
                }
                let sorts = [(ChampSort::Tier, "Tier"), (ChampSort::Name, "Name"), (ChampSort::Games, "Popular"), (ChampSort::Yours, "Yours")];
                segmented(ui, &mut self.sort, &sorts[..if mine.is_empty() { 3 } else { 4 }]);
            });
        });
        if mine.is_empty() && self.sort == ChampSort::Yours {
            self.sort = ChampSort::Tier;
        }
        ui.add_space(10.);
        let q = norm(&self.search);
        let own = |cid: u32| mine.get(&cid).copied().unwrap_or_default();
        let mut rows: Vec<(u32, ChampRating, String)> = self
            .champ_rows
            .iter()
            .filter(|r| r.rating.games >= self.cfg.min_sample as f64 && r.key.contains(&q))
            .filter(|r| self.role.is_none_or(|role| meta.champs.get(&r.cid.to_string()).is_some_and(|c| c.tags.iter().any(|t| t == role))))
            .filter(|r| self.sort != ChampSort::Yours || own(r.cid).games > 0)
            .map(|r| (r.cid, r.rating, r.name.clone()))
            .collect();
        match self.sort {
            // the ones without a letter come last
            ChampSort::Tier => rows.sort_by(|a, b| b.1.tier().is_some().cmp(&a.1.tier().is_some()).then(b.1.delta.total_cmp(&a.1.delta))),
            ChampSort::Name => rows.sort_by(|a, b| a.2.cmp(&b.2)),
            ChampSort::Games => rows.sort_by(|a, b| b.1.games.total_cmp(&a.1.games)),
            ChampSort::Yours => rows.sort_by_key(|r| (std::cmp::Reverse((own(r.0).games, own(r.0).wins)), r.0)),
        }
        if rows.is_empty() {
            empty_state(ui, Some(0.1), "No champions match", "Try a shorter name, another role or fewer minimum games.");
            return;
        }
        let mut open = rows.first().map(|r| r.0).filter(|_| enter && !q.is_empty());
        if self.cfg.champion_table {
            open = self.champion_table(ui, meta, &rows, &mine).or(open);
        } else {
            page_scroll(ui, "champion-wall", |ui| {
                let by_tier = self.sort == ChampSort::Tier;
                let mut wall = |ui: &mut Ui, app: &mut Self, rows: &[(u32, ChampRating, String)]| {
                    tiles(ui, rows, 94., 122., 8., |ui, r, (cid, rating, _)| {
                        let line = match app.sort {
                            ChampSort::Games => games(rating.games),
                            ChampSort::Yours => won_lost(own(*cid)),
                            _ => pct(rating.wr),
                        };
                        if app.champ_tile(ui, meta, r, *cid, (&line, DIM), (!by_tier).then_some(rating)) {
                            open = Some(*cid);
                        }
                    })
                };
                if by_tier {
                    for group in rows.chunk_by(|a, b| a.1.tier() == b.1.tier()) {
                        match group[0].1.tier() {
                            Some(tier) => shelf::shelf(ui, tier, group.len(), |ui| wall(ui, self, group)),
                            None => shelf::unsure(ui, group.len(), |ui| wall(ui, self, group)),
                        }
                    }
                } else {
                    wall(ui, self, &rows);
                }
                ui.add_space(8.);
            });
        }
        if let Some(cid) = open {
            self.show_champion(cid);
        }
    }

    /// The same list with its numbers side by side. A click on a heading sorts by it.
    fn champion_table(&mut self, ui: &mut Ui, meta: &Meta, rows: &[(u32, ChampRating, String)], mine: &HashMap<u32, Summary>) -> Option<u32> {
        const ROW: f32 = 46.;
        let w = ui.available_width();
        let own = !mine.is_empty();
        // where each column starts, as a share of the width
        let at = if own { [0., 0.3, 0.38, 0.68, 0.84] } else { [0., 0.32, 0.41, 0.78, 1.] };
        let (head, _) = ui.allocate_exact_size(vec2(w, 26.), Sense::hover());
        let columns = [("Champion", ChampSort::Name), ("Tier", ChampSort::Tier), ("Win rate", ChampSort::Tier), ("Games", ChampSort::Games), ("Your record", ChampSort::Yours)];
        for (i, (label, sort)) in columns.into_iter().enumerate().take(4 + usize::from(own)) {
            let on = self.sort == sort && i != 1;
            let x = head.left() + w * at[i] + if i == 0 { 12. } else { 0. };
            let size = ui.painter().layout_no_wrap(label.into(), semi(13.), TEXT).size();
            let area = Rect::from_min_size(pos2(x, head.top()), vec2(size.x + 18., head.height()));
            let resp = ui.interact(area, ui.id().with(("column", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            text_at(ui, area.left_center(), Align2::LEFT_CENTER, label, semi(13.), if on { ACCENT } else if resp.hovered() { TEXT } else { DIM });
            if on {
                text_at(ui, pos2(x + size.x + 11., head.center().y), Align2::CENTER_CENTER, "\u{e70d}", symbol(8.), ACCENT);
            }
            if resp.clicked() {
                self.sort = sort;
            }
        }
        let widest = rows.iter().map(|r| r.1.delta.abs()).fold(0.02, f64::max) as f32;
        let most = rows.iter().map(|r| r.1.games).fold(1., f64::max) as f32;
        let mut open = None;
        let grown = opening(ui.ctx(), 0.4);
        ui.spacing_mut().item_spacing.y = 2.;
        at_the_edge(ui, |ui, inside| {
            ScrollArea::vertical().id_salt("champion-table").auto_shrink([false, false]).show_rows(ui, ROW, rows.len(), |ui, range| {
                inside(ui);
                for (cid, rating, name) in &rows[range] {
                    let (r, resp) = ui.allocate_exact_size(vec2(w, ROW), Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
                    let here = resp.hovered() || resp.has_focus();
                    ui.painter().rect_filled(r, INNER, if here { CARD_HI } else { CARD });
                    if here {
                        self.mark.over(rating.mood());
                    }
                    let (y, x) = (r.center().y, |i: usize| r.left() + w * at[i]);
                    let tex = self.tex(ui.ctx(), &meta.champs.get(&cid.to_string()).map(|c| c.image.clone()).unwrap_or_default());
                    paint_icon(ui, Rect::from_center_size(pos2(r.left() + 28., y), vec2(34., 34.)), tex, INNER);
                    let star = self.cfg.favorites.contains(cid);
                    let n = clipped_text(ui, pos2(r.left() + 56., y - 10.), name, semi(15.), TEXT, x(1) - r.left() - 84.);
                    if star {
                        text_at(ui, pos2(n.right() + 8., y), Align2::LEFT_CENTER, "★", semi(12.), DIM);
                    }
                    champ_at(ui, pos2(x(1), y), rating, 17.);
                    text_at(ui, pos2(x(2), y), Align2::LEFT_CENTER, &pct(rating.wr), semi(14.5), wr_color(rating.delta));
                    // out from the middle: what counts is which side of even it's on
                    let (from, to) = (x(2) + 66., x(3) - 26.);
                    let mid = (from + to) / 2.;
                    ui.painter().vline(mid, y - 9.0..=y + 9., Stroke::new(1_f32, BORDER));
                    let reach = (to - from) / 2. * (rating.delta as f32 / widest) * grown;
                    ui.painter().rect_filled(Rect::from_two_pos(pos2(mid, y - 4.), pos2(mid + reach, y + 4.)), 2., wr_color(rating.delta));
                    text_at(ui, pos2(x(3), y), Align2::LEFT_CENTER, &games(rating.games), reg(14.), TEXT);
                    let track = Rect::from_min_max(pos2(x(3) + 58., y - 2.), pos2(x(4) - 26., y + 2.));
                    if track.width() > 12. {
                        ui.painter().rect_filled(track.with_max_x(track.left() + track.width() * rating.games as f32 / most * grown), 2., EVEN);
                    }
                    if let Some(s) = mine.get(cid) {
                        let won = text_at(ui, pos2(x(4), y), Align2::LEFT_CENTER, &won_lost(*s), semi(14.), TEXT);
                        if r.right() - won.right() > 70. {
                            text_at(ui, pos2(r.right() - 14., y), Align2::RIGHT_CENTER, &format!("{:.0}%", s.win_rate() * 100.), reg(13.5), wr_color(s.win_rate() - 0.5));
                        }
                    }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        open = Some(*cid);
                    }
                }
            });
        });
        open
    }

    // ------------------------------------------------------------------ one champion

    /// Everything about one champion. `full` is its own page; otherwise it sits inside Live.
    pub(super) fn champion_page(&mut self, ui: &mut Ui, meta: &Arc<Meta>, cid: u32, import: bool, full: bool) {
        let info = meta.champs.get(&cid.to_string()).cloned().unwrap_or_default();
        self.champion_header(ui, meta, cid, &info, full);
        let Some(detail) = self.data.champ_cached(cid) else {
            let key = format!("champ{cid}");
            ui.add_space(20.);
            if let Some(err) = self.data.load_error(&key) {
                ui.colored_label(BAD, format!("Couldn't load this champion's builds: {err}"));
            } else {
                ui.colored_label(DIM, "Loading builds and augments");
                ui.add_space(4.);
                skeleton(ui, 1, 230.);
                split(ui, 14., &[1.; 3], |cols| cols.iter_mut().for_each(|ui| skeleton(ui, 6, 30.)));
            }
            self.data.load_async(key, move |d| d.champ(cid).map(|_| ()), repaint);
            return;
        };
        let base = if info.wr > 0. { info.wr } else { 0.5 };
        if ui.available_width() > 1000. {
            split(ui, 18., &[1.7, 1.], |cols| {
                self.builds(&mut cols[0], meta, &detail, cid, base, import);
                self.skill_order(&mut cols[0], cid);
                self.presets_for(&mut cols[0], meta, cid);
                self.essentials(&mut cols[1], meta, &detail, base, false);
            });
        } else {
            self.builds(ui, meta, &detail, cid, base, import);
            self.skill_order(ui, cid);
            self.presets_for(ui, meta, cid);
            self.essentials(ui, meta, &detail, base, true);
        }
        self.augments(ui, meta, &detail, cid, base);
        ui.add_space(14.);
        ui.horizontal_wrapped(|ui| {
            let slug = norm(&info.alias);
            ui.colored_label(FAINT, "Statistics from");
            ui.hyperlink_to("ARAMMeta", format!("https://arammeta.com/en/champions/{slug}/?ref=mayhem-companion"));
            if let Some(kit) = self.kit(cid) {
                ui.colored_label(FAINT, "and");
                let slug = if info.alias == "MonkeyKing" { "wukong".into() } else { slug };
                ui.hyperlink_to("ARAMKit", format!("https://aramkit.com/en-US/champions/{slug}"))
                    .on_hover_text(format!("Augments on each build: {} on patch {}", in_games(kit.games), kit.patch));
            }
        });
        ui.add_space(16.);
    }

    fn champion_header(&mut self, ui: &mut Ui, meta: &Meta, cid: u32, info: &ChampInfo, full: bool) {
        let rating = champion_rating(info, &self.cfg);
        self.mark.about(rating.mood());
        // the art shows who it is; without it, or further down a page, the portrait does
        let art = full && self.behind(meta, cid, 0.9);
        if art {
            ui.add_space(10.);
        }
        ui.horizontal(|ui| {
            if !art {
                let tex = self.tex(ui.ctx(), &info.image);
                icon(ui, tex, if full { 118. } else { 72. }, ROUND);
                ui.add_space(10.);
            }
            if full {
                // S+ is as wide as two of the others
                let size = if rating.tier() == Some(Tier::SPlus) { 80. } else { 100. };
                let wide = ui.painter().layout_no_wrap(rating.tier().map_or(UNSURE, Tier::label).into(), heavy(size), TEXT).size().x;
                let (r, resp) = ui.allocate_exact_size(vec2(wide, 100.), Sense::hover());
                match rating.tier() {
                    Some(tier) => emblem(ui, r.center(), tier, size, since_opened(ui.ctx(), 0.04, 0.2)),
                    None => {
                        text_at(ui, r.center(), Align2::CENTER_CENTER, UNSURE, heavy(size), FAINT);
                        resp.on_hover_text(TOO_FEW);
                    }
                }
                ui.add_space(12.);
            }
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&info.name_en).font(heavy(if full { 46. } else { 28. })));
                    if !full {
                        ui.add_space(6.);
                        match rating.tier() {
                            Some(tier) => drop(tier_letter(ui, tier, 24.)),
                            None => drop(ui.label(RichText::new(UNSURE).font(heavy(28.)).color(FAINT)).on_hover_text(TOO_FEW)),
                        }
                    }
                });
                let place = 1 + self.champ_rows.iter().filter(|r| r.rating.delta > rating.delta).count() as u32;
                let mut list = vec![
                    (pct(info.wr), if rating.tier().is_some() { wr_color(info.wr - 0.5) } else { TEXT }, "win rate".into(), String::new()),
                    (games(info.g), TEXT, format!("games on {}", meta.patch_prefix), String::new()),
                ];
                if rating.tier().is_some() {
                    list.push((ordinal(place), TEXT, format!("of {}", count(self.champ_rows.len() as u64, "champion")), "By win rate, with few games counting for less".into()));
                }
                let mut mine = Summary::default();
                self.history_records.iter().filter(|g| g.champion == cid).for_each(|g| mine.add(g));
                if mine.games > 0 {
                    let more = format!("You won {:.0}% of {}", mine.win_rate() * 100., count(mine.games, "match"));
                    list.push((won_lost(mine), TEXT, "your record".into(), more));
                }
                figures(ui, &list);
            });
        });
        ui.add_space(4.);
        self.balance_row(ui, cid);
        ui.add_space(4.);
        ui.horizontal(|ui| {
            let fav = self.cfg.favorites.contains(&cid);
            let hint = if fav { "Remove from favourites" } else { "Favourites have a star in every list, and count when the bench is ranked for fun" };
            if button(ui, if fav { "★ Favourite" } else { "☆ Favourite" }).on_hover_text(hint).clicked() {
                if fav {
                    self.cfg.favorites.retain(|c| *c != cid);
                } else {
                    self.cfg.favorites.push(cid);
                }
                self.save_preferences();
            }
            if button(ui, "Plan a build").on_hover_text("Open this champion in the build planner").clicked() {
                self.open_plan(meta, crate::config::Plan { champion: cid, ..Default::default() });
            }
            if self.history_records.iter().any(|g| g.champion == cid) && button(ui, "Your matches").on_hover_text(format!("Every match on {}", info.name_en)).clicked() {
                self.open_latest();
                self.results.find(&info.name_en);
                self.tab = Tab::History;
            }
        });
    }

    /// ARAM and Mayhem balance: green is a buff, red a nerf. Hover for where it comes from.
    fn balance_row(&mut self, ui: &mut Ui, cid: u32) {
        let Some(all) = self.data.balance_cached() else {
            if let Some(e) = self.data.load_error("balance") {
                ui.colored_label(FAINT, format!("Balance changes unavailable: {e}"));
            }
            self.data.load_async("balance".into(), |d| d.balance().map(|_| ()), repaint);
            return;
        };
        let b = all.get(&cid).cloned().unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            let (live, removed): (Vec<_>, Vec<_>) = b.mods.iter().partition(|m| m.value.abs() > 1e-6);
            if live.is_empty() && b.notes.is_empty() {
                ui.label(RichText::new("No ARAM balance changes").font(reg(12.5)).color(FAINT));
            }
            for m in &live {
                let (fg, bg) = if m.is_buff() { (GOOD, BUFF) } else { (BAD, NERF) };
                let src = match (m.aram, m.mayhem) {
                    (Some(_), Some(_)) => "Mayhem override (replaces the ARAM value)",
                    (None, Some(_)) => "Mayhem only",
                    _ => "ARAM balance (applies in Mayhem too)",
                };
                chip(ui, &format!("{} {}", m.stat.label(), m.value_text()), fg, bg)
                    .on_hover_text(format!("{src}\nSource: League of Legends Wiki (CC BY-SA 3.0)"));
            }
            let removed: Vec<String> = removed
                .iter()
                .filter_map(|m| m.aram.map(|a| format!("{} {}", m.stat.label(), crate::balance::Modifier { value: a, ..(*m).clone() }.value_text())))
                .collect();
            if !removed.is_empty() {
                chip(ui, "ARAM changes removed", DIM, CARD_HI)
                    .on_hover_text(format!("Mayhem sets these back to normal: {}", removed.join(", ")));
            }
            if !b.notes.is_empty() {
                let label = if b.notes.len() == 1 { "1 ability change".into() } else { format!("{} ability changes", b.notes.len()) };
                chip(ui, &label, TEXT, CARD_HI).on_hover_ui(|ui| {
                    ui.set_max_width(420.);
                    ui.label(RichText::new("Changed in Mayhem").font(semi(14.)));
                    for n in &b.notes {
                        ui.label(RichText::new(format!("• {n}")).font(reg(13.)));
                    }
                });
            }
        });
    }

    /// One build style at a time (the same pages the import creates).
    fn builds(&mut self, ui: &mut Ui, meta: &Meta, detail: &ChampDetail, cid: u32, base: f64, import: bool) {
        let groups = &detail.clusters.groups;
        let mut styles: Vec<(String, Vec<usize>)> = vec![];
        for (i, g) in groups.iter().enumerate() {
            let name = if g.name_en.is_empty() { "Build".to_string() } else { g.name_en.clone() };
            match styles.iter_mut().find(|(n, _)| *n == name) {
                Some((_, v)) => v.push(i),
                None => styles.push((name, vec![i])),
            }
        }
        styles.truncate(4);
        let share = |v: &[usize]| v.iter().map(|i| groups[*i].pick).sum::<f64>();
        let popular = (0..styles.len()).max_by(|a, b| share(&styles[*a].1).total_cmp(&share(&styles[*b].1)));
        let best = (0..styles.len())
            .filter(|i| groups[styles[*i].1[0]].g >= 1000.)
            .max_by(|a, b| groups[styles[*a].1[0]].wr.total_cmp(&groups[styles[*b].1[0]].wr));
        // during a match, open on the build being played and move along with it
        let kit = self.kit(cid);
        let of = |style: usize| {
            let core: Vec<u32> = groups[styles.get(style)?.1[0]].core.iter().map(|i| i.id).collect();
            kit.as_ref()?.guess(&core).filter(|g| g.1 > 0).map(|g| g.0)
        };
        let playing = self.shared.read().unwrap().game.as_ref().filter(|g| g.champ == Some(cid)).and_then(|g| g.playing.as_ref().filter(|p| p.clear()).map(|p| p.at));
        let moved = playing.is_some() && kit.is_some() && (self.aug_build.0 .0, self.aug_build.0 .2) != (cid, playing);
        if self.build_style.0 != cid || moved {
            let ours = (0..styles.len()).filter(|i| moved && of(*i) == playing).max_by(|a, b| share(&styles[*a].1).total_cmp(&share(&styles[*b].1)));
            let was = Some(self.build_style.1).filter(|_| self.build_style.0 == cid);
            self.build_style = (cid, ours.or(was).or(best).or(popular).unwrap_or(0));
        }
        self.build_style.1 = self.build_style.1.min(styles.len().saturating_sub(1));
        section(ui, "Builds");
        if styles.is_empty() {
            ui.colored_label(DIM, "No build data yet this patch.");
            return;
        }
        if styles.len() > 1 {
            let names: Vec<_> = styles.iter().enumerate().map(|(i, s)| (i, s.0.as_str())).collect();
            ui.horizontal_wrapped(|ui| segmented(ui, &mut self.build_style.1, &names));
        }
        let at = self.build_style.1;
        if kit.is_some() && self.aug_build.0 != (cid, at, playing) {
            self.aug_build = ((cid, at, playing), if moved { playing } else { of(at) });
        }
        let (name, idx) = &styles[at];
        let main = &groups[idx[0]];
        let sent = self.shared.read().unwrap().import.filter(|i| i.champ == cid);
        let (is_best, is_popular) = (styles.len() > 1 && best == Some(at), styles.len() > 1 && popular == Some(at));
        let tags = usize::from(is_best) + usize::from(is_popular);
        let labels = |ui: &mut Ui| {
            if is_best {
                chip(ui, "Highest win rate", GOOD, BUFF);
            }
            if is_popular {
                chip(ui, "Most played", TEXT, CARD_HI);
            }
        };
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            let beside = ui.available_width() > 620.;
            ui.horizontal(|ui| {
                ui.label(RichText::new(pct(main.wr)).font(heavy(30.)).color(wr_color(main.wr - base)));
                let room = ui.available_width() - if import { 230. } else { 0. } - if beside { 130. * tags as f32 } else { 0. };
                ui.vertical(|ui| {
                    ui.set_max_width(room.max(120.));
                    ui.spacing_mut().item_spacing.y = 1.;
                    ui.label(RichText::new(if styles.len() > 1 { "win rate" } else { name.as_str() }).font(semi(14.)));
                    let n: f64 = idx.iter().map(|i| groups[*i].g).sum();
                    let gap = (main.wr - base) * 100.;
                    let side = if gap.abs() < 0.05 { "average".into() } else { format!("{:.1}% {} average", gap.abs(), if gap > 0. { "above" } else { "below" }) };
                    let line = format!("{side}, {}, {:.0}% of players", in_games(n), share(idx) * 100.);
                    ui.add(egui::Label::new(RichText::new(line).color(DIM)).truncate());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if import && self.import_state(ui, sent, idx, styles.len() > 1) {
                        let _ = self.tx.send(Msg::Ui(UiCmd::ImportBuild { champ: cid, cluster: idx[0] }));
                        self.notify(format!("Sent the {name} build to League"));
                    }
                    if beside {
                        labels(ui);
                    }
                });
            });
            if !beside && tags > 0 {
                ui.horizontal(labels);
            }
            ui.add_space(8.);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 7.;
                let rest: Vec<u32> = main.completion.iter().map(|i| i.id).filter(|id| !main.core.iter().any(|c| c.id == *id)).collect();
                let core: Vec<u32> = main.core.iter().map(|i| i.id).collect();
                for (name, ids) in [("Core", core), ("Then", rest)].into_iter().filter(|p| !p.1.is_empty()) {
                    if name == "Then" {
                        ui.add_space(2.);
                        ui.vertical(|ui| {
                            ui.label("");
                            next_mark(ui, 54.);
                        });
                        ui.add_space(2.);
                    }
                    ui.vertical(|ui| {
                        ui.label(RichText::new(name).font(semi(13.)).color(DIM));
                        ui.horizontal(|ui| {
                            for (i, id) in ids.into_iter().enumerate() {
                                if i > 0 {
                                    next_mark(ui, 54.);
                                }
                                self.item_icon(ui, meta, id, 54., None, base);
                            }
                        });
                    });
                }
            });
            if !main.options.is_empty() {
                ui.add_space(8.);
                ui.label(RichText::new("Best next items").font(semi(13.)).color(DIM));
                ui.horizontal_wrapped(|ui| {
                    for it in main.options.iter().take(8) {
                        self.item_icon(ui, meta, it.id, 40., Some((it.wr, it.pick)), base);
                    }
                });
            }
            if idx.len() > 1 {
                ui.add_space(6.);
                ui.label(RichText::new("Other cores").font(semi(13.)).color(DIM));
                ui.horizontal_wrapped(|ui| {
                    for vi in idx.iter().skip(1) {
                        let v = &groups[*vi];
                        ui.spacing_mut().item_spacing.x = 4.;
                        for it in &v.core {
                            let tex = self.tex(ui.ctx(), &meta.item_icon(it.id));
                            icon(ui, tex, 28., 5.).on_hover_text(meta.item_name(it.id));
                        }
                        ui.add_space(3.);
                        ui.label(RichText::new(pct(v.wr)).font(semi(13.5)).color(wr_color(v.wr - base)))
                            .on_hover_text(in_games(v.g));
                        ui.add_space(18.);
                    }
                });
            }
        });
    }

    /// Whether this build is in the in-game shop yet. They all get there by themselves, so there's only
    /// something to press to open on this one, or when that didn't work or is off. True when it's pressed.
    fn import_state(&self, ui: &mut Ui, sent: Option<Import>, style: &[usize], several: bool) -> bool {
        let auto = self.cfg.import_item_set;
        match sent {
            Some(s) if s.ok => {
                let first = style.contains(&s.first);
                let hint = "The shop opens on this build. The others are there too.";
                let pressed = several && button_if(ui, !first, if first { "First in shop" } else { "Put first" }).on_hover_text("Open the shop on this build, and expect it before your first item").on_disabled_hover_text(hint).clicked();
                chip(ui, if auto { "✓ Auto-imported" } else { "✓ Imported" }, GOOD, BUFF).on_hover_text("Every build for this champion is in the in-game shop, on the pages that start with [Mayhem]");
                pressed
            }
            Some(_) => {
                let pressed = primary(ui, "Try again").clicked();
                ui.label(RichText::new("Import failed").font(semi(13.)).color(BAD));
                pressed
            }
            None if auto => {
                ui.label(RichText::new("Importing").font(semi(13.)).color(DIM)).on_hover_text("Builds are added to the in-game shop by themselves");
                false
            }
            None => primary(ui, "Import to client").on_hover_text("Automatic import is off in Settings").clicked(),
        }
    }

    /// Which ability to max first, and what wins more if that's something else.
    fn skill_order(&mut self, ui: &mut Ui, cid: u32) {
        let Some(kit) = self.kit(cid) else { return };
        let Some((usual, better)) = kit.orders() else { return };
        section(ui, "Skill order");
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.;
            let line = |ui: &mut Ui, order: &str, word: &str, ink: Color32, note: &str| {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
                let mut x = r.left();
                for (i, key) in order.chars().enumerate() {
                    if i > 0 {
                        text_at(ui, pos2(x + 9., r.center().y), Align2::CENTER_CENTER, "\u{e76c}", symbol(9.), FAINT);
                        x += 18.;
                    }
                    x += paint_key(ui, pos2(x, r.center().y), &key.to_string(), 16.);
                }
                let word = text_at(ui, pos2(x + 18., r.center().y), Align2::LEFT_CENTER, word, semi(14.5), ink);
                clipped_text(ui, pos2(word.right() + 10., r.center().y - 9.), note, reg(13.5), DIM, r.right() - word.right() - 10.);
            };
            line(ui, usual, "Most played", TEXT, "");
            if let Some((order, share, gain, build)) = better {
                let why = if build { ". Could be down to the builds it's played with" } else { "" };
                line(ui, order, &format!("Wins more, {gain}"), GOOD, &format!("played by {:.0}%{why}", share * 100.));
            }
        });
    }

    /// Builds you saved that fit this champion.
    fn presets_for(&mut self, ui: &mut Ui, meta: &Meta, cid: u32) {
        let tags = meta.champs.get(&cid.to_string()).map(|c| c.tags.as_slice()).unwrap_or_default();
        let fits = |p: &&crate::config::Plan| p.champion == cid || p.champion == 0 && (p.role.is_empty() || tags.contains(&p.role));
        let plans: Vec<_> = self.cfg.plans.iter().filter(fits).cloned().collect();
        if !plans.is_empty() {
            section(ui, "Your presets");
        }
        for (i, plan) in plans.into_iter().enumerate() {
            if ui.push_id(i, |ui| lab::preset_row(ui, &mut self.images, meta, &plan, false, false).0).inner {
                self.open_plan(meta, plan);
            }
        }
    }

    /// Boots, spells, and the items worth buying or skipping.
    fn essentials(&mut self, ui: &mut Ui, meta: &Meta, detail: &ChampDetail, base: f64, wide: bool) {
        let boots: Vec<_> = detail.boots.top.iter().filter_map(|c| Some((c.items.first()?.id, c.wr, c.pick))).take(3).collect();
        let strong: Vec<_> = detail.single_items.top.iter().filter_map(|c| Some((c.items.first()?.id, c.wr, c.pick))).take(10).collect();
        let traps: Vec<_> = detail.single_items.popular_bad.iter().filter_map(|c| Some((c.items.first()?.id, c.wr, c.pick))).take(5).collect();
        let kit = |app: &mut Self, ui: &mut Ui| {
            section(ui, "Boots and spells");
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    for (id, wr, pick) in &boots {
                        app.item_icon(ui, meta, *id, 38., Some((*wr, *pick)), base);
                    }
                    for s in detail.spells.top.iter().take(2) {
                        ui.add_space(8.);
                        let (r, resp) = ui.allocate_exact_size(vec2(79., 58.), Sense::hover());
                        for (i, it) in s.items.iter().take(2).enumerate() {
                            let tex = app.tex(ui.ctx(), &it.icon);
                            paint_icon(ui, Rect::from_min_size(r.min + vec2(41. * i as f32, 0.), vec2(38., 38.)), tex, INNER);
                        }
                        text_at(ui, r.center_bottom(), Align2::CENTER_BOTTOM, &pct(s.wr), semi(12.), wr_color(s.wr - base));
                        resp.on_hover_text(s.items.iter().map(|i| i.name_en.as_str()).collect::<Vec<_>>().join(" and "));
                    }
                });
            });
        };
        let items = |app: &mut Self, ui: &mut Ui| {
            section(ui, "Strongest items");
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                // drop the last item rather than leave it alone on a row
                let gap = ui.spacing().item_spacing.x;
                let per = (((ui.available_width() + gap) / (38. + gap)) as usize).max(2);
                let shown = strong.len() - usize::from(strong.len() > per && strong.len() % per == 1);
                ui.horizontal_wrapped(|ui| {
                    for (id, wr, pick) in &strong[..shown] {
                        app.item_icon(ui, meta, *id, 38., Some((*wr, *pick)), base);
                    }
                });
                if !traps.is_empty() {
                    ui.add_space(4.);
                    ui.label(RichText::new("Popular but below average").font(semi(13.)).color(DIM))
                        .on_hover_text("Games with these items win less than this champion's average. Some of that is players buying them when already behind.");
                    ui.horizontal_wrapped(|ui| {
                        for (id, wr, pick) in &traps {
                            app.item_icon(ui, meta, *id, 38., Some((*wr, *pick)), base);
                        }
                    });
                }
            });
        };
        if wide {
            split(ui, 16., &[1., 1.4], |cols| {
                kit(self, &mut cols[0]);
                items(self, &mut cols[1]);
            });
        } else {
            kit(self, ui);
            items(self, ui);
        }
    }

    /// The best augments of each rarity; everything else one click away.
    fn augments(&mut self, ui: &mut Ui, meta: &Meta, detail: &ChampDetail, cid: u32, base: f64) {
        let kit = self.kit(cid);
        let build = self.aug_build.1.filter(|b| self.aug_build.0 .0 == cid && kit.as_ref().is_some_and(|k| *b < k.list.len()));
        section_with(ui, "Augments", |ui| {
            segmented(ui, &mut self.round, &[(None, "Any round"), (Some(1), "1st"), (Some(2), "2nd"), (Some(3), "3rd"), (Some(4), "4th")]);
            let Some(kit) = kit.as_ref().filter(|k| !k.list.is_empty()) else { return };
            let title = |b: Option<usize>| b.map_or("All builds".into(), |i| format!("With {}", crate::builds::name(&kit.list[i].key)));
            dropdown(ui, "augments-for", &title(build), 150., |ui| {
                ui.selectable_value(&mut self.aug_build.1, None, title(None));
                for (i, b) in kit.list.iter().enumerate().filter(|(_, b)| b.share >= 0.01) {
                    ui.selectable_value(&mut self.aug_build.1, Some(i), title(Some(i)))
                        .on_hover_text(format!("{:.0}% of players, {} win rate", b.share * 100., pct(base + kit.edge(i))));
                }
            })
            .on_hover_text("Rate the augments for one build. It follows the build you pick above.");
        });
        let ratings = self.ratings_for(meta, detail, cid, build);
        let lists = RARITIES.map(|(key, ..)| {
            let ids = crate::engine::known_cards(meta, detail, &ratings, key, kit.is_some());
            let mut list: Vec<(u32, Rating)> = ids.into_iter().filter_map(|id| Some((id, ratings.get(&id)?.at_round(self.round).0))).collect();
            list.retain(|(_, r)| r.games >= self.cfg.min_sample as f64);
            list.sort_by(|a, b| b.1.delta.total_cmp(&a.1.delta).then(a.0.cmp(&b.0)));
            list
        });
        let kit = kit.as_deref().map(|k| (k, base));
        let total: usize = lists.iter().map(Vec::len).sum();
        if total == 0 {
            ui.colored_label(DIM, "No augments meet the minimum number of games for this round.");
            return;
        }
        let (all, mut open) = (self.all_augs, None);
        split(ui, 14., &[1.; 3], |cols| {
            for (i, list) in lists.iter().enumerate() {
                let (_, title, color) = RARITIES[i];
                card(&mut cols[i], |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 2.;
                    ui.label(RichText::new(title).font(heavy(17.)).color(rgb(color)));
                    ui.add_space(4.);
                    for (id, r) in list.iter().take(if all { list.len() } else { 7 }) {
                        if self.aug_line(ui, meta, *id, i, *r, kit) {
                            open = Some(*id);
                        }
                    }
                    if !all && list.len() > 12 {
                        ui.add_space(8.);
                        ui.label(RichText::new("Avoid").font(semi(13.)).color(DIM));
                        for (id, r) in list.iter().rev().take(3) {
                            if self.aug_line(ui, meta, *id, i, *r, kit) {
                                open = Some(*id);
                            }
                        }
                    }
                });
            }
        });
        ui.add_space(4.);
        if link(ui, &if all { "Show only the best".to_string() } else { format!("Show all {total} augments") }).clicked() {
            self.all_augs = !all;
        }
        if let Some(id) = open {
            self.show_augment(id);
        }
    }

    fn aug_line(&mut self, ui: &mut Ui, meta: &Meta, id: u32, rarity: usize, r: Rating, kit: Option<(&Builds, f64)>) -> bool {
        let Some(info) = meta.augs.get(&id.to_string()) else { return false };
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::click());
        if resp.hovered() || resp.has_focus() {
            ui.painter().rect_filled(rect.expand2(vec2(6., 0.)), INNER, CARD_HI);
            self.mark.over(r.mood());
        }
        let y = rect.center().y;
        let art = Rect::from_center_size(pos2(rect.left() + 14., y), vec2(28., 28.));
        let tex = self.tex(ui.ctx(), &meta.aug_icon(id).unwrap_or_default());
        aug_token(ui, art, tex, Some(rarity));
        let wr = text_at(ui, pos2(rect.right(), y), Align2::RIGHT_CENTER, &pct(r.wr), semi(13.), wr_color(r.delta));
        tier_until(ui, pos2(rect.right() - 52., y), r.tier, 18.);
        clipped_text(ui, pos2(art.right() + 9., y - 9.), &info.name_en, semi(13.5), TEXT, wr.right() - 84. - art.right() - 9.);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_ui(|ui| {
                ui.set_max_width(320.);
                ui.label(RichText::new(&info.name_en).font(semi(15.)));
                ui.label(clean_desc(&info.desc_en));
                ui.colored_label(DIM, format!("{} adjusted win rate in {}", pct(r.wr), in_games(r.games)));
                let builds = kit.map(|(k, base)| (k.by_build(id), base)).filter(|(b, _)| b.len() > 1);
                for (name, gain, own, n) in builds.iter().flat_map(|(b, _)| b) {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("With {name}")).font(semi(13.)));
                        ui.label(RichText::new(pct(builds.as_ref().map_or(0., |b| b.1) + gain)).font(semi(13.)).color(wr_color(*own)));
                        ui.colored_label(FAINT, in_games(*n));
                    });
                }
            })
            .clicked()
    }
    pub(super) fn item_icon(&mut self, ui: &mut Ui, meta: &Meta, id: u32, size: f32, stats: Option<(f64, f64)>, base: f64) {
        let tex = self.tex(ui.ctx(), &meta.item_icon(id));
        // one block, so wrapped rows know its size
        let (r, resp) = ui.allocate_exact_size(vec2(size, size + if stats.is_some() { 20. } else { 0. }), Sense::hover());
        paint_icon(ui, Rect::from_min_size(r.min, vec2(size, size)), tex, INNER);
        if let Some((wr, _)) = stats {
            text_at(ui, r.center_bottom(), Align2::CENTER_BOTTOM, &pct(wr), semi(12.), wr_color(wr - base));
        }
        resp.on_hover_ui(|ui| {
            ui.label(RichText::new(meta.item_name(id)).font(semi(14.)));
            if let Some((wr, pick)) = stats {
                let (d, _) = delta_text(wr - base);
                ui.colored_label(DIM, format!("{} win rate ({d}), bought in {:.0}% of games", pct(wr), pick * 100.));
            }
        });
    }
}
