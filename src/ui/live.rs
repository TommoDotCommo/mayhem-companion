//! While a match is on: champion select, then the in-game board.
use super::*;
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
            egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
                let Some(cid) = Some(cs.my_champ).filter(|c| *c > 0).or(last) else {
                    empty_state(ui, "\u{e916}", "Waiting for your champion", "Your builds and augments appear here once you have one.");
                    return;
                };
                self.pick_board(ui, meta, self.preview_champ.unwrap_or(cid));
                page_scroll(ui, "select-page", |ui| {
                    if let Some(g) = game.as_ref().filter(|_| demo) {
                        self.board(ui, meta, g, &cards);
                    }
                    self.champion_page(ui, meta, cid, cs.my_champ == cid && !demo, false);
                });
            });
            return;
        }
        let Some(g) = game else {
            let Some(m) = self.shared.read().unwrap().matchup.clone() else { return self.dashboard(ctx, meta, last) };
            egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
                page_scroll(ui, "loading-page", |ui| {
                    ui.label(RichText::new("Your match is loading").font(heavy(26.)));
                    self.teams(ui, meta, None, Some(&m));
                    self.draft(ui, &m);
                    if let Some(cid) = last {
                        ui.add_space(26.);
                        self.champion_page(ui, meta, cid, false, false);
                    }
                });
            });
            return;
        };
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
            page_scroll(ui, "live-page", |ui| {
                self.board(ui, meta, &g, &cards);
                self.status_line(ui, &status);
                if let Some(cid) = g.champ.or(last) {
                    ui.add_space(26.);
                    self.champion_page(ui, meta, cid, false, false);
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

    /// What to do right now: the offer, the next buy, and the picks so far.
    fn board(&mut self, ui: &mut Ui, meta: &Meta, g: &GameState, cards: &[Badge]) {
        self.load_history(false);
        let (health, teams, matchup) = {
            let s = self.shared.read().unwrap();
            (s.scan_health.clone(), s.board.clone(), s.matchup.clone())
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(if cards.is_empty() { g.next_up.as_str() } else { "Offered now" }).font(heavy(26.)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(format!("Rescan ({})", self.cfg.rescan_hotkey)).on_hover_text("Read the cards on screen again").clicked() {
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
                ui.add(egui::Label::new(RichText::new(format!("Level {}{build}", g.level)).color(DIM)).truncate());
            });
        });
        ui.add_space(6.);
        if cards.is_empty() {
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label("Cards show up here with a verdict as soon as an offer opens.");
                // how the reading went is in Troubleshooting; here only what's in the way
                if !health.summary.is_empty() && !health.summary.contains('\u{b7}') {
                    ui.label(RichText::new(&health.summary).font(reg(12.5)).color(DIM));
                }
            });
        } else {
            let lines = cards.iter().map(|b| !b.kinds.is_empty() as u8 + !b.note.is_empty() as u8).max().unwrap_or(0);
            let height = 156. + 21. * lines as f32 + if lines > 0 { 8. } else { 0. };
            split(ui, 14., &vec![1.; cards.len()], |cols| {
                for (ui, b) in cols.iter_mut().zip(cards) {
                    self.offer_card(ui, meta, b, height);
                }
            });
        }
        self.party(ui, meta);
        self.teams(ui, meta, teams.as_ref(), matchup.as_ref());
        ui.add_space(4.);
        let (buy, rest): (Vec<_>, Vec<_>) = g.advice.iter().partition(|(title, _)| title == crate::engine::NEXT_BUY);
        split(ui, 18., &[1., 1.15], |cols| {
            let ui = &mut cols[0];
            if let Some((_, line)) = buy.first() {
                section(ui, "Next buy");
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let (item, detail) = line.split_once(" · ").unwrap_or((line, ""));
                    ui.horizontal(|ui| {
                        let id = meta.item_lut.iter().find(|(_, i)| i.e == item).and_then(|(id, _)| id.parse::<u32>().ok());
                        if let Some(id) = id {
                            let tex = self.tex(ui.ctx(), &meta.item_icon(id));
                            icon(ui, tex, 52., 7.);
                        }
                        ui.vertical(|ui| {
                            ui.label(RichText::new(item).font(heavy(20.)));
                            ui.colored_label(DIM, detail);
                        });
                    });
                });
            }
            let mut rest = rest.iter().filter(|(title, _)| title != "Picks (inferred)" && title != crate::engine::ITEMS && !title.starts_with(crate::engine::PARTY)).peekable();
            if rest.peek().is_some() {
                section(ui, "Worth knowing");
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for (title, value) in rest {
                        ui.label(RichText::new(title.replace(" · ", ": ")).font(semi(13.)).color(DIM));
                        ui.label(value);
                        ui.add_space(4.);
                    }
                });
            }
            self.correct_picks(&mut cols[1], meta, &health);
        });
        if let Some(m) = &matchup {
            self.draft(ui, m);
        }
        if !g.builds.is_empty() {
            ui.add_space(8.);
            ui.collapsing("Save someone's build", |ui| {
                for entry in &g.builds {
                    let (cid, ids) = entry;
                    let items: Vec<_> = ids.iter().copied().filter(|id| meta.item_lut.contains_key(&id.to_string())).take(6).collect();
                    let saved = self.cfg.plans.iter().any(|p| p.champion == *cid && p.items == items);
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!saved && !items.is_empty(), egui::Button::new(if saved { "Saved" } else { "Save" })).clicked() {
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
                    icon(ui, tex, 46., 7.);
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

    /// One offered card, drawn as its in-game frame with the verdict on top.
    fn offer_card(&mut self, ui: &mut Ui, meta: &Meta, b: &Badge, height: f32) {
        let w = ui.available_width();
        let (r, resp) = ui.allocate_exact_size(vec2(w, height), Sense::click());
        let rarity = meta.augs.get(&b.aug_id.to_string()).and_then(|a| RARITIES.iter().position(|x| x.0 == a.rarity));
        let take = b.verdict.as_ref().is_some_and(|v| matches!(v.call, crate::draft::Call::Take | crate::draft::Call::Keep));
        card_frame(ui, r.shrink(1.), 14., rarity, if take || resp.hovered() { CARD_HI } else { CARD }, 2.);
        let (l, right, top) = (r.left() + 18., r.right() - 18., r.top());
        if let Some(v) = &b.verdict {
            let ink = rgb(v.call.rgb());
            let word = v.call.label();
            text_at(ui, pos2(l, top + 30.), Align2::LEFT_CENTER, &(word[..1].to_string() + &word[1..].to_lowercase()), heavy(24.), ink);
            confidence(ui, pos2(right, top + 38.), v.sure, ink);
            clipped_text(ui, pos2(l, top + 47.), &v.why.replace(" · ", ", "), reg(13.5), TEXT, right - l);
            let bars = Rect::from_min_max(pos2(right - 24., top + 16.), pos2(right, top + 42.));
            ui.interact(bars, ui.id().with("sure"), Sense::hover())
                .on_hover_text(["", "Low confidence", "Fair confidence", "High confidence"][v.sure.min(3) as usize]);
        }
        let art = Rect::from_min_size(pos2(l, top + 80.), vec2(56., 56.));
        let tex = self.tex(ui.ctx(), &meta.aug_icon(b.aug_id).unwrap_or_default());
        if let Some(tex) = tex {
            paint_icon(ui, art, Some(tex), 0.);
        }
        let x = art.right() + 12.;
        clipped_text(ui, pos2(x, top + 80.), &b.name, heavy(19.), TEXT, right - x);
        let y = top + 122.;
        let pill = tier_pill_at(ui, pos2(x, y), b.tier, 13.5);
        let wr = if b.wr.is_finite() { pct(b.wr) } else if crate::advisor::shard(b.aug_id).is_some() { "stat fit".into() } else { String::new() };
        let wr = text_at(ui, pos2(x + pill + 9., y), Align2::LEFT_CENTER, &wr, semi(14.5), TEXT);
        if let Some((rank, of)) = b.rank {
            let ink = match rank_band(rank, of) {
                1 => GOOD,
                -1 => BAD,
                _ => DIM,
            };
            clipped_text(ui, pos2(wr.right() + 10., y - 9.), &format!("{} of {of}", ordinal(rank)), reg(13.5), ink, right - wr.right() - 10.);
        }
        let mut y = top + 152.;
        if !b.kinds.is_empty() {
            clipped_text(ui, pos2(l, y), &b.kinds.join(", "), reg(13.), DIM, right - l);
            y += 21.;
        }
        if !b.note.is_empty() {
            clipped_text(ui, pos2(l, y), &b.note.replace('\n', ", "), reg(13.), DIM, right - l);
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

    /// Each closed offer with its cards: click the one you really took.
    fn correct_picks(&mut self, ui: &mut Ui, meta: &Meta, health: &ScanHealth) {
        if health.offers.is_empty() {
            return;
        }
        section(ui, "Your picks");
        if health.offers.iter().any(|o| o.picked.is_none()) {
            ui.colored_label(WARN, "Click the card you took where none is marked. Later advice depends on it.");
        }
        for (index, offer) in health.offers.iter().enumerate() {
            let send = |id| {
                let _ = self.tx.send(Msg::Ui(UiCmd::Correct { start: health.start, index, id }));
            };
            let missing = offer.picked.filter(|id| !offer.choices.iter().any(|c| c.0 == *id));
            let ids: Vec<(u32, String)> = offer.choices.iter().cloned().chain(missing.map(|id| (id, String::new()))).collect();
            let round = if offer.round == 0 { "Bonus".into() } else { format!("Round {}", offer.round) };
            ui.push_id(index, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(round).font(semi(13.5)).color(if offer.picked.is_none() { WARN } else { DIM }));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.menu_button("Something else", |ui| {
                            search_box(ui, &mut self.lab.correction, "Find the card you took", 240.);
                            let q = norm(&self.lab.correction);
                            ScrollArea::vertical().max_height(260.).show(ui, |ui| {
                                for row in self.aug_rows.iter().filter(|r| r.key.contains(&q)) {
                                    if ui.button(&row.name).clicked() {
                                        send(row.id);
                                        ui.close_menu();
                                    }
                                }
                            });
                        });
                    });
                });
                split(ui, 8., &vec![1.; ids.len().max(3)], |cols| {
                    for (ui, (id, label)) in cols.iter_mut().zip(&ids) {
                        if pick_tile(ui, &mut self.images, Some(meta), *id, offer.picked == Some(*id), label) {
                            send(*id);
                        }
                    }
                });
            });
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
            egui::Frame::none().fill(CARD).rounding(10.).stroke(Stroke::new(1.0_f32, ACCENT)).inner_margin(Margin::same(14.)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Swap offered").font(heavy(18.)));
                ui.horizontal(|ui| {
                    for (cid, label) in [(t.champ, "Their"), (cs.my_champ, "Your")] {
                        let tex = self.tex(ui.ctx(), &meta.champs.get(&cid.to_string()).map(|c| c.image.clone()).unwrap_or_default());
                        icon(ui, tex, 40., 7.);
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
                    if let Some(act) = accept.or(ui.button("Decline").clicked().then_some(TradeAct::Decline)) {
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
                    if ui.add_enabled(n > 0, egui::Button::new(format!("Reroll ({n} left)"))).clicked() {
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
                    if ui.button("Reset").clicked() {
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
                        if ui.button(label).on_hover_text(if act == TradeAct::Cancel { "Withdraw your swap request" } else { &hint }).clicked() {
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
            ui.painter().rect_filled(rect, 8., CARD_HI);
        }
        let info = meta.champs.get(&cid.to_string()).cloned().unwrap_or_default();
        let rating = champion_rating(&info, &self.cfg);
        let y = rect.center().y;
        let art = Rect::from_center_size(pos2(rect.left() + 22., y), vec2(h - 10., h - 10.));
        let tex = self.tex(ui.ctx(), &info.image);
        paint_icon(ui, art, tex, 6.);
        text_at(ui, pos2(rect.right() - 8., y), Align2::RIGHT_CENTER, &pct(rating.wr), reg(13.), DIM);
        tier_pill_at(ui, pos2(rect.right() - 86., y), rating.tier, 12.5);
        clipped_text(ui, pos2(art.right() + 10., y - 10.), &info.name_en, semi(14.5), TEXT, rect.right() - 96. - art.right() - 10.);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// A small framed card in a pick history; the taken one is lit in its rarity's colour.
pub(super) fn pick_tile(ui: &mut Ui, images: &mut Images, meta: Option<&Meta>, id: u32, taken: bool, sub: &str) -> bool {
    tile(ui, images, meta, id, taken, sub, "You took this one")
}

fn party_tile(ui: &mut Ui, images: &mut Images, meta: &Meta, id: u32, taken: bool, sub: &str) -> bool {
    tile(ui, images, Some(meta), id, taken, sub, "They took this one")
}

fn tile(ui: &mut Ui, images: &mut Images, meta: Option<&Meta>, id: u32, taken: bool, sub: &str, said: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.), Sense::click());
    let rarity = meta.and_then(|m| m.augs.get(&id.to_string())).and_then(|a| RARITIES.iter().position(|x| x.0 == a.rarity));
    let fill = if taken || resp.hovered() { CARD_HI } else { PANEL };
    card_frame(ui, r.shrink(1.), 7., rarity.filter(|_| taken), fill, if taken { 2. } else { 1. });
    let art = Rect::from_center_size(pos2(r.left() + 24., r.center().y), vec2(30., 30.));
    if let Some(tex) = images.get(ui.ctx(), &meta.and_then(|m| m.aug_icon(id)).unwrap_or_default()) {
        paint_icon(ui, art, Some(tex), 0.);
    }
    let name = history::augment_name(meta, id);
    let (x, w) = (art.right() + 8., r.right() - art.right() - 16.);
    let y = r.center().y - if sub.is_empty() { 9. } else { 18. };
    clipped_text(ui, pos2(x, y), &name, semi(13.), if taken { TEXT } else { DIM }, w);
    if !sub.is_empty() {
        clipped_text(ui, pos2(x, y + 18.), sub, reg(12.), if taken { DIM } else { FAINT }, w);
    }
    let tip = [name.as_str(), sub, if taken { said } else { "" }];
    let tip = tip.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked()
}
