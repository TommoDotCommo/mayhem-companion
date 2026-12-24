//! While a match is on: champion select, then the in-game board.
use super::*;
use crate::face::{reacts, Face, FEET, REACTS};
use crate::insights::Recommendation;

impl App {
    pub(super) fn tab_champ_select(&mut self, ctx: &egui::Context, meta: &Arc<Meta>) {
        let (cs, game, cards, status, last, demo) = {
            let s = self.shared.read().unwrap();
            (s.champ_select.clone(), s.game.clone(), s.cards.clone(), s.status.clone(), s.last_champ, s.demo)
        };
        self.preview_champ = None;
        if let Some(cs) = cs {
            egui::SidePanel::left("cs_left")
                .exact_width(372.)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::none().fill(PANEL).inner_margin(Margin { left: 20., right: 10., top: 18., bottom: 0. }))
                .show(ctx, |ui| {
                    ScrollArea::vertical().id_salt("cs_side").auto_shrink([false, false]).show(ui, |ui| {
                        self.champ_select_side(ui, meta, &cs);
                        self.status_line(ui, &status);
                        ui.add_space(16.);
                    });
                });
            page(ctx, |ui| {
                let Some(cid) = Some(cs.my_champ).filter(|c| *c > 0).or(last) else {
                    empty_state(ui, Some(0.5), "Waiting for your champion", "Your builds and augments appear here once you have one.");
                    return;
                };
                self.pick_board(ui, meta, self.preview_champ.unwrap_or(cid));
                page_scroll(ui, "select-page", |ui| {
                    if let Some(g) = game.as_ref().filter(|_| demo) {
                        self.board(ui, meta, g, &cards);
                    }
                    self.champion_page(ui, meta, cid, cs.my_champ == cid && !demo, !demo);
                });
            });
            return;
        }
        let Some(g) = game else {
            let Some(m) = self.shared.read().unwrap().matchup.clone() else { return self.dashboard(ctx, meta, last) };
            page(ctx, |ui| {
                page_scroll(ui, "loading-page", |ui| {
                    if let Some(cid) = last {
                        self.behind(meta, cid, 0.8);
                    }
                    ui.add_space(8.);
                    ui.label(RichText::new("Your match is loading").font(heavy(40.)));
                    self.teams(ui, meta, None, Some(&m), last);
                    self.draft(ui, &m, false);
                    if let Some(cid) = last {
                        ui.add_space(26.);
                        self.champion_page(ui, meta, cid, false, false);
                    }
                });
            });
            return;
        };
        page(ctx, |ui| {
            page_scroll(ui, "live-page", |ui| {
                if let Some(cid) = g.champ.or(last) {
                    self.behind(meta, cid, 0.6);
                }
                self.board(ui, meta, &g, &cards);
                self.status_line(ui, &status);
                if let Some(cid) = g.champ.or(last) {
                    ui.add_space(26.);
                    self.champion_page(ui, meta, cid, false, false);
                }
                // while there's an offer, its best card lights up the room
                if let Some(best) = crate::overlay::faces(&cards).iter().flatten().map(|f| f.mood).reduce(f64::max) {
                    self.mark.about(best);
                }
            });
        });
    }

    /// The build cards are rated for: worked out, or your choice.
    fn pick_build(&self, ui: &mut Ui, p: &crate::builds::Playing) {
        let mut key = if p.why == crate::builds::Why::Chosen { p.key.clone() } else { String::new() };
        let was = key.clone();
        dropdown(ui, "playing", &format!("{} build", crate::builds::title(&p.name)), 168., |ui| {
            ui.selectable_value(&mut key, String::new(), "Work it out").on_hover_text("From your items, or the build you imported before you have any");
            for (k, name, share) in &p.options {
                ui.selectable_value(&mut key, k.clone(), format!("{}, {:.0}% of players", crate::builds::title(name), share * 100.));
            }
        })
        .on_hover_text(format!("Augments are rated for {}: {}. Click to change it.", p.name, p.reason()));
        if key != was {
            let _ = self.tx.send(Msg::Ui(UiCmd::PickBuild(key)));
        }
    }

    fn status_line(&self, ui: &mut Ui, status: &str) {
        if !status.is_empty() {
            ui.add_space(10.);
            ui.label(RichText::new(status).font(reg(12.5)).color(DIM));
        }
    }

    // ------------------------------------------------------------------ in game

    /// What to do right now: the offer, your picks so far, the next buy, then how the match stands.
    fn board(&mut self, ui: &mut Ui, meta: &Meta, g: &GameState, cards: &[Badge]) {
        self.load_history(false);
        let (health, teams, matchup) = {
            let s = self.shared.read().unwrap();
            (s.scan_health.clone(), s.board.clone(), s.matchup.clone())
        };
        ui.horizontal(|ui| {
            title(ui, if cards.is_empty() { g.next_up.as_str() } else { "Offered now" });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, format!("Rescan ({})", self.cfg.rescan_hotkey)).on_hover_text("Read the cards on screen again").clicked() {
                    let _ = self.tx.send(Msg::Ui(UiCmd::Rescan));
                }
                let build = match &g.playing {
                    Some(p) => {
                        self.pick_build(ui, p);
                        String::new()
                    }
                    None if g.build.is_empty() => ", build unknown".into(),
                    None => format!(", {} build{}", g.build.join(" + "), if g.build_expected { " expected" } else { "" }),
                };
                ui.add(egui::Label::new(RichText::new(format!("Level {}{build}", g.level)).color(TEXT)).truncate());
            });
        });
        ui.add_space(6.);
        if cards.is_empty() {
            ui.colored_label(DIM, "Cards show up here with a verdict as soon as an offer opens.");
            // how the reading went is in Troubleshooting; here only what's in the way
            if !health.summary.is_empty() && !health.summary.contains('\u{b7}') {
                ui.label(RichText::new(&health.summary).font(reg(12.5)).color(DIM));
            }
        } else {
            let lines = cards.iter().map(|b| !b.kinds.is_empty() as u8 + !b.note.is_empty() as u8).max().unwrap_or(0);
            let height = 178. + 21. * lines as f32 + if lines > 0 { 8. } else { 0. };
            ui.add_space(6.);
            let faces = crate::overlay::faces(cards);
            // it needs a moment to take in each new one
            let now = ui.input(|i| i.time);
            self.dealt = (0..cards.len()).map(|i| self.dealt.get(i).copied().filter(|d| d.0 == cards[i].aug_id).unwrap_or((cards[i].aug_id, now))).collect();
            let still = pace(ui.ctx(), 1.) == 0.;
            split(ui, 14., &vec![1.; cards.len()], |cols| {
                for (i, ui) in cols.iter_mut().enumerate() {
                    let age = now - self.dealt[i].1;
                    let face = faces[i].filter(|_| self.cfg.badge_face).map(|f| (("offer", i), f, age));
                    // they come up in a row, and then their letters come down, the best one's last
                    let worse = cards.iter().filter(|c| c.delta < cards[i].delta).count();
                    let (first, then) = (0.05 * i as f32, 0.14 + 0.1 * worse as f32);
                    let came = if still { [1.; 2] } else { [done(age as f32, first, first + 0.2), done(age as f32, then, then + 0.16)] };
                    if came != [1.; 2] {
                        ui.ctx().request_repaint();
                    }
                    self.offer_card(ui, meta, &cards[i], height, face, came);
                }
            });
        }
        self.picks(ui, meta, g, &health, !cards.is_empty());
        self.party(ui, meta);
        let (buy, rest): (Vec<_>, Vec<_>) = g.advice.iter().partition(|(title, _)| title == crate::engine::NEXT_BUY);
        let (skills, rest): (Vec<_>, Vec<_>) = rest.into_iter().partition(|(title, _)| title.starts_with("Skills"));
        let rest: Vec<_> = rest.into_iter().filter(|(title, _)| title != "Picks (inferred)" && title != crate::engine::ITEMS && !title.starts_with(crate::engine::PARTY)).collect();
        let (left, right) = (!buy.is_empty() || !skills.is_empty(), !rest.is_empty());
        if left || right {
            split(ui, 18., if left && right { &[1., 1.] } else { &[1.] }, |cols| {
                if left {
                    let ui = &mut cols[0];
                    section(ui, if buy.is_empty() { "Skills" } else { "Next buy" });
                    card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if let Some((_, line)) = buy.first() {
                            self.next_buy(ui, meta, line);
                        }
                        if !buy.is_empty() && !skills.is_empty() {
                            ui.add_space(4.);
                            ui.separator();
                            ui.add_space(2.);
                        }
                        for (title, line) in &skills {
                            skill_line(ui, title, line);
                        }
                    });
                }
                if right {
                    let ui = cols.last_mut().unwrap();
                    section(ui, "Worth knowing");
                    card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (i, (title, value)) in rest.iter().enumerate() {
                            if i > 0 {
                                ui.add_space(4.);
                            }
                            ui.spacing_mut().item_spacing.y = 2.;
                            ui.label(RichText::new(in_plain_words(title)).font(semi(13.)).color(DIM));
                            ui.label(value.replace("  ", " ").replace(" \u{b7} ", ", "));
                        }
                    });
                }
            });
        }
        self.teams(ui, meta, teams.as_ref(), matchup.as_ref(), g.champ);
        if let Some(m) = &matchup {
            self.draft(ui, m, true);
        }
        if !g.builds.is_empty() {
            ui.add_space(8.);
            ui.collapsing("Save someone's build", |ui| {
                for entry in &g.builds {
                    let (cid, ids) = entry;
                    let items: Vec<_> = ids.iter().copied().filter(|id| meta.item_lut.contains_key(&id.to_string())).take(6).collect();
                    let saved = self.cfg.plans.iter().any(|p| p.champion == *cid && p.items == items);
                    ui.horizontal(|ui| {
                        if button_if(ui, !saved && !items.is_empty(), if saved { "Saved" } else { "Save" }).clicked() {
                            let name = format!("{} build", meta.champ_name(*cid));
                            let name = self.cfg.keep(crate::config::Plan { name, champion: *cid, items, ..Default::default() });
                            self.save_preferences();
                            self.notify(format!("Saved to your presets as {name}"));
                        }
                        ui.label(RichText::new(meta.champ_name(*cid)).font(semi(14.)));
                        ui.spacing_mut().item_spacing.x = 4.;
                        for id in ids {
                            let tex = self.tex(ui.ctx(), &meta.item_icon(*id));
                            icon(ui, tex, 28., 5.).on_hover_text(meta.item_name(*id));
                        }
                    });
                }
            });
        }
    }

    fn next_buy(&mut self, ui: &mut Ui, meta: &Meta, line: &str) {
        let (item, detail) = line.split_once(" \u{b7} ").unwrap_or((line, ""));
        ui.horizontal(|ui| {
            let id = meta.item_lut.iter().find(|(_, i)| i.e == item).and_then(|(id, _)| id.parse::<u32>().ok());
            if let Some(id) = id {
                let tex = self.tex(ui.ctx(), &meta.item_icon(id));
                icon(ui, tex, 58., INNER);
                ui.add_space(4.);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                ui.label(RichText::new(item).font(heavy(22.)));
                // the part to act on stands out
                let now = detail.contains("buy now");
                ui.label(RichText::new(detail).font(semi(14.)).color(if now { GOOD } else { DIM }));
            });
        });
    }

    /// What friends in the party are choosing from, and what they took.
    fn party(&mut self, ui: &mut Ui, meta: &Meta) {
        let squad = self.shared.read().unwrap().squad.clone();
        if !squad.on {
            return;
        }
        section(ui, "Your party");
        if !squad.online {
            ui.colored_label(DIM, "Connecting. This keeps trying in the background.");
        } else if squad.mates.is_empty() {
            ui.colored_label(DIM, "Friends show up here once they turn on party sharing too.");
        }
        for m in &squad.mates {
            split(ui, 14., &[1., 3.], |cols| {
                let ui = &mut cols[0];
                ui.horizontal(|ui| {
                    let tex = self.tex(ui.ctx(), &meta.champs.get(&m.champ.to_string()).map(|c| c.image.clone()).unwrap_or_default());
                    icon(ui, tex, 46., INNER);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        ui.add(egui::Label::new(RichText::new(meta.champ_name(m.champ)).font(semi(14.5))).truncate());
                        let (word, ink) = if m.offer.is_empty() { (format!("Augment {} is next", m.round), DIM) } else { ("Choosing now".into(), ACCENT) };
                        ui.label(RichText::new(word).font(reg(12.5)).color(ink));
                    });
                });
                let choosing = !m.offer.is_empty();
                let place = |c: &(u32, u32, u32)| if c.2 > 0 { format!("{} of {}", ordinal(c.1), c.2) } else { String::new() };
                let cards: Vec<_> = if choosing { m.offer.iter().map(|c| (c.0, place(c))).collect() } else { m.picked.iter().map(|id| (*id, String::new())).collect() };
                if cards.is_empty() {
                    cols[1].label(RichText::new("No picks seen yet").font(reg(13.)).color(FAINT));
                    return;
                }
                split(&mut cols[1], 8., &vec![1.; cards.len().max(3)], |cols| {
                    for (ui, (id, sub)) in cols.iter_mut().zip(&cards) {
                        if party_tile(ui, &mut self.images, meta, *id, !choosing, sub) {
                            self.show_augment(*id);
                        }
                    }
                });
            });
        }
    }

    /// One offered card, with the verdict and what the creature thinks on top. The one to take is yellow.
    /// `came` is how much of it is here, and how far down its letter is.
    fn offer_card(&mut self, ui: &mut Ui, meta: &Meta, b: &Badge, height: f32, face: Option<((&str, usize), Face, f64)>, came: [f32; 2]) {
        let w = ui.available_width();
        let (all, resp) = ui.allocate_exact_size(vec2(w, height), Sense::click());
        let all = all.translate(vec2(0., 30. * (1. - came[0])));
        ui.multiply_opacity(came[0]);
        let rarity = meta.augs.get(&b.aug_id.to_string()).and_then(|a| RARITIES.iter().position(|x| x.0 == a.rarity));
        let best = b.verdict.as_ref().is_some_and(|v| v.call.best());
        let (head, back, light) = if resp.hovered() { (LIT, CARD_HI, CARD_HI) } else { (CARD_HI, CARD, LIT) };
        if resp.hovered() {
            self.mark.over(crate::face::mood(b.tier, crate::face::good(b.delta)));
        }
        // the best one is a little bigger too, with its figures level with the others'
        let r = if best { all } else { all.shrink2(vec2(0., 8.)) };
        ui.painter().rect_filled(r, ROUND, if best { ACCENT } else { back });
        // the word is above this, the figures are under it
        let cut = all.top() + 84.;
        let (l, right, mut y) = (r.left() + 16., r.right() - 18., cut + 12.);
        if best {
            ui.painter().rect_filled(Rect::from_min_max(pos2(r.left() + 5., cut), r.max - vec2(5., 5.)), 4., back);
        } else if b.verdict.is_some() {
            ui.painter().rect_filled(r.with_max_y(cut), egui::Rounding { nw: ROUND, ne: ROUND, sw: 0., se: 0. }, head);
        }
        if let Some(v) = &b.verdict {
            let (ink, why, top) = if best { (INK, INK, r.top() + 1.) } else { (rgb(v.call.rgb()), DIM, r.top()) };
            let mut l = l;
            if let Some((name, face, age)) = face {
                // they stand on the figures, and the best one's sticks out at the top
                let side = if best { (w * 0.24).clamp(60., 97.) } else { (w * 0.165).clamp(46., 68.) };
                let place = Rect::from_min_size(pos2(l - 2., cut - side * (1. - FEET)), vec2(side, side));
                let (mood, up) = if pace(ui.ctx(), 1.) > 0. { reacts(face.mood, age) } else { (face.mood, 0.) };
                if age < REACTS {
                    ui.ctx().request_repaint();
                }
                let light = if best { [ACCENT, rgb(crate::face::LIGHT)] } else { [head, light] };
                ui.painter().add(glow(ui.ctx(), mood, place.center(), &outline(r.with_max_y(cut), [ROUND, ROUND, 0., 0.]), light));
                ui.painter().add(art::creature(ui.ctx(), name, place.translate(vec2(0., -side * up as f32)), Face { mood, ..face }));
                l += side + 11.;
            }
            let size = size_for(ui, v.call.label(), if best { 31. } else { 25. }, right - 34. - l);
            text_at(ui, pos2(l, top + 29.), Align2::LEFT_CENTER, v.call.label(), heavy(size), ink);
            clipped_text(ui, pos2(l, top + 46.), &v.why.replace(" \u{b7} ", ", "), semi(14.5), why, right - l);
            confidence(ui, pos2(right, top + 38.), v.sure, if best { INK } else { DIM });
            let bars = Rect::from_min_max(pos2(right - 24., top + 16.), pos2(right, top + 42.));
            ui.interact(bars, ui.id().with("sure"), Sense::hover())
                .on_hover_text(["", "Low confidence", "Fair confidence", "High confidence"][v.sure.min(3) as usize]);
        } else {
            y -= 40.;
        }
        let art = Rect::from_min_size(pos2(l, y), vec2(60., 60.));
        let tex = self.tex(ui.ctx(), &meta.aug_icon(b.aug_id).unwrap_or_default());
        aug_token(ui, art, tex, rarity);
        let (x, mid) = (art.right() + 13., art.center().y);
        let end = tier_landing(ui, pos2(right, mid), b.tier, 54., came[1]) - 10.;
        clipped_text(ui, pos2(x, mid - 27.), &b.name, heavy(19.5), TEXT, end - x);
        let wr = if b.wr.is_finite() { pct(b.wr) } else if crate::advisor::shard(b.aug_id).is_some() { "stat fit".into() } else { String::new() };
        let wr = text_at(ui, pos2(x, mid + 14.), Align2::LEFT_CENTER, &wr, heavy(16.5), TEXT);
        if let Some((rank, of)) = b.rank {
            let ink = match rank_band(rank, of) {
                1 => GOOD,
                -1 => BAD,
                _ => DIM,
            };
            clipped_text(ui, pos2(wr.right() + 9., mid + 4.5), &format!("{} of {of}", ordinal(rank)), semi(14.), ink, end - wr.right() - 9.);
        }
        let mut y = art.bottom() + 11.;
        for (tags, ink) in [(b.kinds.join(", "), DIM), (b.note.replace('\n', ", "), TEXT)] {
            if !tags.is_empty() {
                clipped_text(ui, pos2(l, y), &tags, semi(13.5), ink, right - l);
                y += 21.;
            }
        }
        let desc = meta.augs.get(&b.aug_id.to_string()).map(|a| clean_desc(&a.desc_en)).unwrap_or_default();
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        if !desc.is_empty() || !b.note.is_empty() {
            resp.clone().on_hover_text([b.note.as_str(), desc.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n"));
        }
        if resp.clicked() && rarity.is_some() {
            self.show_augment(b.aug_id);
        }
    }

    /// A place for each round: what you took, what's next, and what still needs an answer. Click one
    /// to correct it.
    fn picks(&mut self, ui: &mut Ui, meta: &Meta, g: &GameState, health: &ScanHealth, open: bool) {
        let offers = &health.offers;
        // rounds in order, then any extra offers; each with which offer it was
        let rounds = self.cfg.augment_levels.len().max(1) as u32;
        let mut slots: Vec<(u32, Option<usize>)> = (1..=rounds).map(|n| (n, offers.iter().rposition(|o| o.round == n))).collect();
        slots.extend(offers.iter().enumerate().filter(|(_, o)| o.round == 0 || o.round > rounds).map(|(i, _)| (0, Some(i))));
        let unanswered = offers.iter().position(|o| o.picked.is_none());
        section_with(ui, "Your picks", |ui| {
            if let Some(i) = unanswered {
                let which = if offers[i].round == 0 { "The bonus pick".into() } else { format!("Your round {} pick", offers[i].round) };
                ui.colored_label(WARN, format!("{which} wasn't seen. Click the card you took."))
                    .on_hover_text("Picks are recorded from your click on a card. This one was missed, and later advice depends on it.");
            }
        });
        let mut chosen = self.fixing.filter(|f| f.0 == health.start && f.1 < offers.len()).map(|f| f.1);
        split(ui, 10., &vec![1.; slots.len()], |cols| {
            for (ui, (n, offer)) in cols.iter_mut().zip(&slots) {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 64.), if offer.is_some() { Sense::click() } else { Sense::hover() });
                let round = if *n == 0 { "Bonus".to_string() } else { format!("Round {n}") };
                let at = offer.map(|i| (i, &offers[i]));
                let x = r.left() + 67.;
                let lines = |a: &str, ink: Color32, b: &str, until: f32| {
                    clipped_text(ui, pos2(x, r.top() + 12.), a, semi(14.5), ink, until - x);
                    clipped_text(ui, pos2(x, r.top() + 33.), b, reg(13.), DIM, until - x);
                };
                let selected = at.is_some_and(|(i, _)| chosen == Some(i));
                let choosing = open && offer.is_none() && *n == g.round;
                let line = if selected || choosing { Stroke::new(2.0_f32, ACCENT) } else { Stroke::NONE };
                ui.painter().rect(r.shrink(1.), ROUND, if resp.hovered() && at.is_some() { CARD_HI } else { CARD }, line);
                let art = Rect::from_center_size(pos2(r.left() + 34., r.center().y), vec2(44., 44.));
                match at.and_then(|(i, o)| Some((i, o, o.picked?))) {
                    Some((_, o, id)) => {
                        let rarity = meta.augs.get(&id.to_string()).and_then(|a| RARITIES.iter().position(|x| x.0 == a.rarity));
                        aug_token(ui, art, self.images.get(ui.ctx(), &meta.aug_icon(id).unwrap_or_default()), rarity);
                        let (tier, place) = placed(o.choices.iter().find(|c| c.0 == id).map_or("", |c| c.1.as_str()));
                        let until = tier.map_or(r.right(), |t| tier_until(ui, pos2(r.right() - 13., r.center().y), t, 32.)) - 12.;
                        // in a small window the letter says it
                        let more = if place.is_empty() || until - x < 118. { round } else { format!("{round}, {place}") };
                        lines(&history::augment_name(Some(meta), id), TEXT, &more, until);
                    }
                    None => {
                        let asking = at.is_some();
                        let next = !asking && *n == g.round;
                        let mark = if asking { "?".into() } else { n.to_string() };
                        text_at(ui, art.center(), Align2::CENTER_CENTER, &mark, heavy(28.), if asking { WARN } else if next { ACCENT } else { FAINT });
                        let level = self.cfg.augment_levels.get((*n as usize).saturating_sub(1)).copied().unwrap_or(0);
                        let (a, ink, b) = match () {
                            _ if asking => ("Which one was it?", WARN, round),
                            _ if choosing => ("Choosing now", ACCENT, round),
                            _ if next && g.level >= level => ("Next", TEXT, round),
                            _ if *n < g.round => ("Not seen", DIM, round),
                            _ => ("To come", DIM, format!("At level {level}")),
                        };
                        lines(a, ink, &b, r.right() - 12.);
                    }
                }
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, at.is_some(), format!("Pick {n}")));
                if let Some((i, _)) = at {
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Click if that's not what you took").clicked() {
                        chosen = if selected { None } else { Some(i) };
                    }
                }
            }
        });
        self.fixing = chosen.map(|i| (health.start, i));
        let Some(index) = chosen.or(unanswered) else { return };
        let offer = &offers[index];
        let mut answer = None;
        let missing = offer.picked.filter(|id| !offer.choices.iter().any(|c| c.0 == *id));
        let ids: Vec<(u32, String)> = offer.choices.iter().cloned().chain(missing.map(|id| (id, String::new()))).collect();
        ui.add_space(2.);
        ui.push_id(("correct", index), |ui| {
            ui.horizontal(|ui| {
                let round = if offer.round == 0 { "the bonus offer".into() } else { format!("round {}", offer.round) };
                ui.label(RichText::new(format!("What you took in {round}")).font(semi(13.5)).color(if offer.picked.is_none() { WARN } else { DIM }));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.menu_button("Something else", |ui| {
                        search_box(ui, &mut self.lab.correction, "Find the card you took", 240.);
                        let q = norm(&self.lab.correction);
                        ScrollArea::vertical().max_height(260.).show(ui, |ui| {
                            for row in self.aug_rows.iter().filter(|r| r.key.contains(&q)) {
                                if ui.button(&row.name).clicked() {
                                    answer = Some(row.id);
                                    ui.close_menu();
                                }
                            }
                        });
                    });
                });
            });
            split(ui, 10., &vec![1.; ids.len().max(3)], |cols| {
                for (ui, (id, label)) in cols.iter_mut().zip(&ids) {
                    if pick_tile(ui, &mut self.images, Some(meta), *id, offer.picked == Some(*id), label) {
                        answer = Some(*id);
                    }
                }
            });
        });
        if let Some(id) = answer {
            let _ = self.tx.send(Msg::Ui(UiCmd::Correct { start: health.start, index, id }));
            self.fixing = None;
        }
    }

    // ------------------------------------------------------------------ champion select

    pub(super) fn champ_select_side(&mut self, ui: &mut Ui, meta: &Arc<Meta>, cs: &ChampSelectState) {
        self.load_history(false);
        self.load_challenges();
        let mut records = HashMap::<u32, crate::history::Summary>::new();
        for game in &self.history_records {
            records.entry(game.champion).or_default().add(game);
        }
        let challenges = self.challenges.clone();
        let tracked = self.tracked_challenge.filter(|_| self.cfg.show_champion_challenges);
        let levels = self.shared.read().unwrap().mastery.clone();
        // A swap keeps the same five champions, so only your own record and mastery change.
        let comfort = |cid: u32| {
            let mut p = Recommendation::default();
            let global = meta.champs.get(&cid.to_string()).map(|c| c.wr).unwrap_or(0.5);
            crate::insights::personalize(&mut p, records.get(&cid).copied().unwrap_or_default(), global, levels.get(&cid).copied());
            p
        };
        let recommend = |cid: u32, cfg: &Config| {
            let mut r = match crate::insights::recommend(meta, cfg, cid, &cs.teammates) {
                Some(r) => r,
                None if cfg.bench_mode == "Challenges" => Recommendation::default(),
                None => return None,
            };
            let personal = comfort(cid);
            let missing = challenges.as_ref().map(|s| challenges::available(s, cid, tracked)).unwrap_or(0);
            let fav = cfg.favorites.contains(&cid);
            let role = |p: &&crate::config::Plan| p.champion == 0 && meta.champs.get(&cid.to_string()).is_some_and(|c| c.tags.contains(&p.role));
            let presets = cfg.plans.iter().filter(|p| p.champion == cid || role(p)).count();
            r.score = match cfg.bench_mode.as_str() {
                "Challenges" => missing as f64,
                "Fun" => (if fav { 5. } else { 0. }) + presets.min(4) as f64,
                _ => cfg.bench_weights[0] * r.base + cfg.bench_weights[1] * (r.synergy + r.composition) + cfg.bench_weights[2] * personal.score,
            };
            r.reasons.extend(personal.reasons);
            if fav {
                r.reasons.push("Favourite champion".into());
            }
            if presets > 0 {
                r.reasons.push(format!("Matching presets   {presets}"));
            }
            Some(r)
        };
        let gain = |cid: u32| comfort(cid).score - comfort(cs.my_champ).score;

        for t in cs.trades.iter().filter(|t| t.state == "RECEIVED") {
            egui::Frame::none().fill(CARD).rounding(ROUND).stroke(Stroke::new(2.0_f32, ACCENT)).inner_margin(Margin::same(14.)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Swap offered").font(heavy(18.)));
                ui.horizontal(|ui| {
                    for (cid, label) in [(t.champ, "Their"), (cs.my_champ, "Your")] {
                        let tex = self.tex(ui.ctx(), &meta.champs.get(&cid.to_string()).map(|c| c.image.clone()).unwrap_or_default());
                        icon(ui, tex, 40., INNER);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.;
                            ui.label(RichText::new(label).font(reg(12.5)).color(DIM));
                            ui.label(RichText::new(meta.champ_name(cid)).font(semi(14.)));
                        });
                        ui.add_space(10.);
                    }
                });
                let (text, color) = match gain(t.champ) {
                    g if g >= 0.05 => (format!("{g:+.1} for you"), GOOD),
                    g if g <= -0.05 => (format!("{g:+.1} for you"), BAD),
                    _ => ("About even for you".into(), DIM),
                };
                ui.label(RichText::new(text).font(semi(13.5)).color(color)).on_hover_text("From your own record and mastery. Your team keeps the same five champions.");
                ui.horizontal(|ui| {
                    let accept = primary(ui, "Accept").clicked().then_some(TradeAct::Accept);
                    if let Some(act) = accept.or(button(ui, "Decline").clicked().then_some(TradeAct::Decline)) {
                        let _ = self.tx.send(Msg::Ui(UiCmd::Trade { id: t.id, act }));
                    }
                });
            });
            ui.add_space(12.);
        }

        ui.horizontal(|ui| {
            ui.label(RichText::new("Your pick").font(heavy(20.)));
            if let Some(n) = cs.rerolls {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(8.);
                    if button_if(ui, n > 0, format!("Reroll ({n} left)")).clicked() {
                        let _ = self.tx.send(Msg::Ui(UiCmd::Reroll));
                    }
                });
            }
        });
        if cs.my_champ > 0 {
            let reasons = recommend(cs.my_champ, &self.cfg).map(|r| r.reasons.join("\n")).unwrap_or_default();
            self.picker_row(ui, meta, cs.my_champ, true, None, &reasons);
        }
        if cs.bench_enabled && !cs.bench.is_empty() {
            ui.add_space(14.);
            let before = (self.cfg.bench_mode.clone(), self.cfg.bench_weights);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Bench").font(heavy(20.)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(8.);
                    dropdown(ui, "bench-mode", &format!("Rank: {}", before.0.to_lowercase()), 172., |ui| {
                        for (mode, hint) in [
                            ("Balanced", "Champion strength, team fit, and your own results and mastery"),
                            ("Challenges", "Unfinished champion goals"),
                            ("Fun", "Favourites and champions you have presets for"),
                        ] {
                            ui.selectable_value(&mut self.cfg.bench_mode, mode.into(), mode).on_hover_text(hint);
                        }
                    });
                });
            });
            let mine = recommend(cs.my_champ, &self.cfg);
            let score = |r: &Option<Recommendation>| r.as_ref().map(|r| r.score).unwrap_or(f64::NEG_INFINITY);
            let mut bench: Vec<_> = cs.bench.iter().map(|cid| (*cid, recommend(*cid, &self.cfg))).collect();
            bench.sort_by(|a, b| score(&b.1).total_cmp(&score(&a.1)).then(a.0.cmp(&b.0)));
            for (cid, r) in bench {
                let goals = self.cfg.bench_mode == "Challenges" && self.cfg.show_champion_challenges;
                let extra = r.as_ref().zip(mine.as_ref()).filter(|_| !goals).map(|(r, m)| {
                    let delta = r.score - m.score;
                    (format!("{delta:+.1}"), if delta >= 0.05 { GOOD } else if delta <= -0.05 { BAD } else { DIM })
                });
                let why = r
                    .map(|r| {
                        let parts = [("Strength", r.base), ("Pairings", r.synergy), ("Roles", r.composition)].map(|(k, v)| format!("{k} {v:+.1}"));
                        format!("Score {:.1}: {}\n{}", r.score, parts.join(", "), r.reasons.join("\n"))
                    })
                    .unwrap_or_else(|| "No statistics for this champion yet.".into());
                if self.picker_row(ui, meta, cid, false, extra, &why).clicked() {
                    let _ = self.tx.send(Msg::Ui(UiCmd::SwapBench(cid)));
                }
            }
            ui.label(RichText::new("Green is a better fit than your pick. Click a champion to swap.").font(reg(12.5)).color(FAINT));
            if self.cfg.bench_mode == "Balanced" {
                ui.collapsing("Adjust the balance", |ui| {
                    for (i, k) in ["Strength", "Team fit", "Your record"].iter().enumerate() {
                        ui.add(egui::Slider::new(&mut self.cfg.bench_weights[i], 0.0..=2.0).text(*k).suffix("×"));
                    }
                    if button(ui, "Reset").clicked() {
                        self.cfg.bench_weights = [1.; 3];
                    }
                });
            }
            if before != (self.cfg.bench_mode.clone(), self.cfg.bench_weights) {
                self.save_preferences();
            }
        }
        if !cs.teammates.is_empty() {
            ui.add_space(14.);
            ui.label(RichText::new("Your team").font(heavy(20.)));
            for cid in cs.teammates.clone() {
                let swap = cs.trades.iter().find(|t| t.champ == cid && matches!(t.state.as_str(), "AVAILABLE" | "SENT"));
                let open = ui.horizontal(|ui| {
                    let room = ui.available_width() - if swap.is_some() { 84. } else { 8. };
                    let row = ui.allocate_ui(vec2(room, 44.), |ui| self.champ_row(ui, meta, cid, 44.)).inner;
                    if let Some(t) = swap {
                        let (act, label) = if t.state == "SENT" { (TradeAct::Cancel, "Cancel") } else { (TradeAct::Request, "Swap") };
                        let hint = format!("Ask for this champion. {:+.1} for you, from your record and mastery", gain(cid));
                        if button(ui, label).on_hover_text(if act == TradeAct::Cancel { "Withdraw your swap request" } else { &hint }).clicked() {
                            let _ = self.tx.send(Msg::Ui(UiCmd::Trade { id: t.id, act }));
                        }
                    }
                    row.clicked()
                });
                if open.inner {
                    self.show_champion(cid);
                }
            }
        }
    }

    /// A clickable row: icon, name, tier and win rate.
    fn champ_row(&mut self, ui: &mut Ui, meta: &Meta, cid: u32, h: f32) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(rect, INNER, CARD_HI);
        }
        let info = meta.champs.get(&cid.to_string()).cloned().unwrap_or_default();
        let rating = champion_rating(&info, &self.cfg);
        if resp.hovered() {
            self.mark.over(rating.mood());
        }
        let y = rect.center().y;
        let art = Rect::from_center_size(pos2(rect.left() + 22., y), vec2(h - 10., h - 10.));
        let tex = self.tex(ui.ctx(), &info.image);
        paint_icon(ui, art, tex, INNER);
        text_at(ui, pos2(rect.right() - 8., y), Align2::RIGHT_CENTER, &pct(rating.wr), reg(13.), DIM);
        tier_until(ui, pos2(rect.right() - 60., y), rating.tier, 19.);
        clipped_text(ui, pos2(art.right() + 10., y - 10.), &info.name_en, semi(14.5), TEXT, rect.right() - 96. - art.right() - 10.);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// "Q → W → E · Lv 11 option R" with its keys drawn as keys.
fn skill_line(ui: &mut Ui, title: &str, line: &str) {
    let (order, rest) = match line.find([',', '\u{b7}']) {
        Some(i) => (&line[..i], line[i..].trim_start_matches([',', '\u{b7}', ' '])),
        None => (line, ""),
    };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
    let mut x = r.left();
    for (i, key) in order.split('\u{2192}').map(str::trim).filter(|k| !k.is_empty()).enumerate() {
        if i > 0 {
            text_at(ui, pos2(x + 8., r.center().y), Align2::CENTER_CENTER, "\u{e76c}", symbol(8.), FAINT);
            x += 16.;
        }
        x += paint_key(ui, pos2(x, r.center().y), key, 14.);
    }
    let better = title != "Skills";
    let text = match (better, rest.strip_prefix("Lv ")) {
        (true, _) => format!("Wins more, {rest}"),
        (_, Some(now)) => format!("At level {}", now.replace(" option ", " take ")),
        _ => rest.to_string(),
    };
    let text = if text.is_empty() { "Max in this order".into() } else { text };
    clipped_text(ui, pos2(x + 14., r.center().y - 9.5), &text, semi(13.5), if better { GOOD } else { TEXT }, r.right() - x - 14.);
}

/// The short titles that fit on the in-game panel, with room to say it properly.
fn in_plain_words(title: &str) -> String {
    match title.split_once(" \u{b7} ") {
        Some(("Possible", what)) => format!("Would go well together, {}", what.to_lowercase()),
        Some(("Pair", what)) => format!("You have this pair, {}", what.to_lowercase()),
        Some((a, b)) => format!("{a}: {b}"),
        None => title.to_string(),
    }
}

/// A card's place as it's saved, "A 12/71", the way it's written everywhere else.
fn place_in_words(saved: &str) -> String {
    let parts = saved.split_once(' ').and_then(|(tier, rank)| Some((tier, rank.split_once('/')?)));
    match parts.and_then(|(tier, (n, of))| Some((tier, n.parse().ok()?, of))) {
        Some((tier, n, of)) => format!("{tier}, {} of {of}", ordinal(n)),
        None => saved.into(),
    }
}

#[test]
fn panel_titles_read_as_words() {
    assert_eq!(place_in_words("A 12/71"), "A, 12th of 71");
    assert_eq!((place_in_words("S+"), place_in_words("")), ("S+".into(), String::new()));
    assert_eq!([placed("S+ 3/160"), placed("A"), placed("")], [(Some(Tier::SPlus), "3rd of 160".into()), (Some(Tier::A), "".into()), (None, "".into())]);
    assert_eq!(in_plain_words("Possible \u{b7} +12.4 pts"), "Would go well together, +12.4 pts");
    assert_eq!(in_plain_words("Pair \u{b7} On-hit"), "You have this pair, on-hit");
    assert_eq!(in_plain_words("Popular but below average"), "Popular but below average");
}

/// A small card in a pick history, with the letter and place it had then: "S 3/160". The taken one is lit.
pub(super) fn pick_tile(ui: &mut Ui, images: &mut Images, meta: Option<&Meta>, id: u32, taken: bool, had: &str) -> bool {
    let (tier, place) = placed(had);
    tile(ui, images, meta, id, taken, tier, &place, "You took this one")
}

/// "S 3/160" as the tier for its letter, and the place in words.
fn placed(had: &str) -> (Option<Tier>, String) {
    let (tier, place) = (Tier::read(had), place_in_words(had));
    (tier, tier.and_then(|t| place.strip_prefix(t.label())).map_or(place.as_str(), |rest| rest.trim_start_matches(", ")).into())
}

fn party_tile(ui: &mut Ui, images: &mut Images, meta: &Meta, id: u32, taken: bool, sub: &str) -> bool {
    tile(ui, images, Some(meta), id, taken, None, sub, "They took this one")
}

fn tile(ui: &mut Ui, images: &mut Images, meta: Option<&Meta>, id: u32, taken: bool, tier: Option<Tier>, sub: &str, said: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.), Sense::click());
    let rarity = meta.and_then(|m| m.augs.get(&id.to_string())).and_then(|a| RARITIES.iter().position(|x| x.0 == a.rarity));
    ui.painter().rect_filled(r, INNER, if taken || resp.hovered() { CARD_HI } else { CARD });
    let art = Rect::from_center_size(pos2(r.left() + 25., r.center().y), vec2(34., 34.));
    let tex = images.get(ui.ctx(), &meta.and_then(|m| m.aug_icon(id)).unwrap_or_default());
    let end = ui.scope(|ui| {
        ui.multiply_opacity(if taken { 1. } else { 0.6 }); // the page may be fading in
        aug_token(ui, art, tex, rarity);
        tier.map_or(r.right(), |t| tier_until(ui, pos2(r.right() - 11., r.center().y), t, 27.))
    });
    let name = history::augment_name(meta, id);
    let (x, w) = (art.right() + 8., end.inner - art.right() - 16.);
    let y = r.center().y - if sub.is_empty() { 9. } else { 18. };
    clipped_text(ui, pos2(x, y), &name, semi(13.), if taken { TEXT } else { DIM }, w);
    if !sub.is_empty() {
        clipped_text(ui, pos2(x, y + 18.), sub, reg(12.), if taken { DIM } else { FAINT }, w);
    }
    let tip = [name.as_str(), sub, if taken { said } else { "" }];
    let tip = tip.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked()
}
