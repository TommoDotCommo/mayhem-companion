//! Home: what you've been doing lately, and what's strong right now.
use super::*;
use champions::tiles;
use champions::won_lost;
use crate::history::{summarize, Group, Summary};

/// Artwork packed into the app, uploaded once.
pub(super) fn texture(ctx: &egui::Context, slot: &mut Option<egui::TextureHandle>, key: &str, bytes: &[u8]) -> egui::TextureId {
    slot.get_or_insert_with(|| {
        let img = image::load_from_memory(bytes).expect("packaged artwork");
        let limit = ctx.input(|input| input.max_texture_side) as u32;
        let img = if img.width().max(img.height()) > limit { img.thumbnail(limit, limit) } else { img }.into_rgba8();
        let pixels = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
        ctx.load_texture(key, pixels, egui::TextureOptions::LINEAR)
    })
    .id()
}

pub(super) fn games(n: f64) -> String {
    if n >= 1_000_000. {
        format!("{:.2}M", n / 1_000_000.)
    } else if n >= 1000. {
        format!("{:.1}k", n / 1000.)
    } else {
        format!("{n:.0}")
    }
}

/// "1 game", "28.1k games".
pub(super) fn in_games(n: f64) -> String {
    if n.round() == 1. { "1 game".into() } else { format!("{} games", games(n)) }
}

/// How wide the m of the name is, for a page this wide.
fn name_side(page: f32) -> f32 {
    (page * 0.072).clamp(54., 132.)
}

impl App {
    pub(super) fn dashboard(&mut self, ctx: &egui::Context, meta: &Meta, last: Option<u32>) {
        self.load_history(true);
        self.load_challenges();
        page(ctx, |ui| {
            page_scroll(ui, "home", |ui| {
                let last_game = self.history_records.first().cloned();
                match &last_game {
                    _ if self.cfg.first_steps => {
                        self.first_steps(ui);
                        self.ladder(ui);
                    }
                    Some(game) => self.lately(ui, meta, game),
                    None => {
                        self.welcome(ui, meta, last);
                        self.ladder(ui);
                    }
                }
                split(ui, 18., &[1.15, 1., 1.], |cols| {
                    self.strongest(&mut cols[0], meta);
                    self.movers(&mut cols[1], meta);
                    self.next_goals(&mut cols[2]);
                });
                if last_game.is_some() && !self.cfg.first_steps {
                    self.ladder(ui);
                }
                ui.add_space(20.);
                ui.horizontal_wrapped(|ui| {
                    for (key, label) in [
                        (self.cfg.companion_hotkey.as_str(), "Open or close this window"),
                        (&self.cfg.panel_hotkey, "In-game panel"),
                        (&self.cfg.rescan_hotkey, "Read the cards again"),
                        ("?", "All shortcuts"),
                    ] {
                        let w = ui.painter().layout_no_wrap(key.into(), semi(12.), TEXT).size().x + 12.;
                        let (r, _) = ui.allocate_exact_size(vec2(w.max(23.), 26.), Sense::hover());
                        paint_key(ui, r.left_center(), key, 12.);
                        ui.label(RichText::new(label).font(reg(12.5)).color(DIM));
                        ui.add_space(12.);
                    }
                });
            })
        });
    }

    /// Words on the left, and the name on the right on yellow that's as high as they are.
    pub(super) fn beside_the_name(&mut self, ui: &mut Ui, first: usize, words: impl FnOnce(&mut Self, &mut Ui)) {
        let (top, right) = (ui.cursor().top(), ui.max_rect().right());
        let side = name_side(ui.available_width());
        let size = mark::word_size(side);
        let left = ui.scope(|ui| {
            ui.set_max_width(ui.available_width() - size.x - 110.);
            words(self, ui);
        });
        let foot = left.response.rect.bottom().max(top + size.y + 70.) + 8.;
        // in the middle between the bar and the foot, which rises to the right
        let middle = (top - 20. + foot - size.x / 2. * backdrop::FOOT) / 2.;
        // it comes in from the right
        let away = (1. - opening(ui.ctx(), 0.3)) * (size.x + 160.);
        let place = Rect::from_min_size(pos2(right - size.x + away, middle - size.y / 2.), size);
        let tip = pos2(place.left() - 44. - (foot - middle) * backdrop::CUT, foot);
        self.hang_wall(tip, foot - top + 40., place.center());
        let mut ui_name = ui.new_child(egui::UiBuilder::new().max_rect(place));
        self.mark.word(&mut ui_name, side, first);
        ui.advance_cursor_after_rect(Rect::from_min_max(pos2(ui.max_rect().left(), top), pos2(right, foot + 8.)));
    }

    /// Before there are any matches: what this is and how to begin.
    fn welcome(&mut self, ui: &mut Ui, meta: &Meta, last: Option<u32>) {
        self.behind_bridge(0.9);
        let connected = self.shared.read().unwrap().client == Client::Connected;
        let mut patch = format!("ARAM: Mayhem on patch {}", meta.patch_prefix);
        if meta.patch_changes.current_games > 0. {
            patch += &format!(", {} so far", in_games(meta.patch_changes.current_games));
        }
        self.beside_the_name(ui, 0, |app, ui| {
            ui.add_space(12.);
            title(ui, if connected { "Ready when you are" } else { "Open League" });
            ui.label(RichText::new(if connected { "Your picks appear here when champion select starts." } else { "This page follows your match." }).font(semi(17.)));
            ui.colored_label(DIM, patch);
            ui.add_space(12.);
            ui.horizontal_wrapped(|ui| {
                if primary(ui, "Browse champions").clicked() {
                    app.selected = None;
                    app.tab = Tab::Champions;
                }
                if let Some(cid) = last {
                    if button(ui, format!("Open {}", meta.champ_name(cid))).clicked() {
                        app.show_champion(cid);
                    }
                }
            });
            ui.add_space(14.);
            ui.colored_label(DIM, "Your results, records and draft score build up here. Open League to load your last 40 matches.");
        });
    }

    /// The last match, recent form and the champions you play.
    fn lately(&mut self, ui: &mut Ui, meta: &Meta, game: &crate::history::MatchRecord) {
        let (mut report, mut card, mut shared) = (None, None, None);
        let art = self.behind(meta, game.champion, 1.);
        self.beside_the_name(ui, crate::collection::now_ms() as usize / 1_000, |app, ui| {
            ui.add_space(4.);
            ui.horizontal(|ui| {
                if !art {
                    let tex = app.tex(ui.ctx(), &meta.champs.get(&game.champion.to_string()).map(|c| c.image.clone()).unwrap_or_default());
                    icon(ui, tex, 92., ROUND);
                    ui.add_space(10.);
                }
                ui.vertical(|ui| {
                    history::match_title(ui, game, Some(meta));
                    ui.add_space(2.);
                    let mut list = vec![
                        (history::kda(game), TEXT, "kills, deaths, assists".to_string(), String::new()),
                        (crate::facts::thousands(game.damage), TEXT, "damage".into(), String::new()),
                    ];
                    if let Some(s) = crate::draft::match_score(game) {
                        list.push((format!("{s:.0}"), TEXT, "draft score".into(), "100 means you always took the strongest card shown".into()));
                    }
                    figures(ui, &list);
                });
            });
            ui.add_space(8.);
            card = history::haul(ui, &mut app.images, game, Some(meta));
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                if primary(ui, "Open the report").clicked() {
                    report = Some(game.game_id);
                }
                if button(ui, "Share").on_hover_text("A picture of this match, to paste anywhere").clicked() {
                    shared = Some(share::Card::of_match(game, Some(meta), art));
                }
                if button(ui, "Practise picks").on_hover_text("Offers from your own games: which card wins most?").clicked() {
                    app.tab = Tab::Lab;
                    app.lab.show(lab::PRACTICE);
                }
            });
        });

        if let Some(card) = shared {
            self.share(card);
        }
        let recent: Vec<crate::history::MatchRecord> = self.history_records.iter().take(20).cloned().collect();
        let mut all = Summary::default();
        recent.iter().for_each(|g| all.add(g));
        let mut open = None;
        split(ui, 18., &[1.9, 1.], |cols| {
            let ui = &mut cols[0];
            section_with(ui, "Recent form", |ui| {
                let session = crate::collection::record(crate::collection::session(&self.history_records, crate::collection::now_ms()));
                ui.label(RichText::new(format!("{:.0}% of the last {} won", all.win_rate() * 100., recent.len())).font(semi(14.)).color(wr_color(all.win_rate() - 0.5)))
                    .on_hover_text(format!("{}. This session: {session}", won_lost(all)));
            });
            let games: Vec<_> = recent.iter().collect();
            report = report.or(history::form_path(ui, &mut self.images, &games, Some(meta), 178.));

            let ui = &mut cols[1];
            section_with(ui, "You play most", |ui| {
                if link(ui, "See all").clicked() {
                    (self.tab, self.selected, self.sort) = (Tab::Champions, None, ChampSort::Yours);
                }
            });
            widgets::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 2.;
                for (cid, s) in summarize(&self.history_records, Group::Champion).into_iter().take(4) {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(r.expand2(vec2(6., 0.)), INNER, CARD_HI);
                    }
                    let y = r.center().y;
                    let tex = self.tex(ui.ctx(), &meta.champs.get(&cid.to_string()).map(|c| c.image.clone()).unwrap_or_default());
                    paint_icon(ui, Rect::from_center_size(pos2(r.left() + 15., y), vec2(30., 30.)), tex, 6.);
                    let rate = text_at(ui, pos2(r.right(), y), Align2::RIGHT_CENTER, &format!("{:.0}%", s.win_rate() * 100.), semi(14.), wr_color(s.win_rate() - 0.5));
                    let won = text_at(ui, pos2(rate.left().min(r.right() - 38.) - 10., y), Align2::RIGHT_CENTER, &won_lost(s), reg(13.), DIM);
                    clipped_text(ui, pos2(r.left() + 40., y - 9.5), &history::champion_name(Some(meta), cid), semi(14.), TEXT, won.left() - r.left() - 48.);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        open = Some(cid);
                    }
                }
            });
        });
        if let Some(id) = report {
            self.open_report(id);
        } else if let Some(id) = card {
            self.show_augment(id);
        } else if let Some(cid) = open {
            self.show_champion(cid);
        }
    }

    fn strongest(&mut self, ui: &mut Ui, meta: &Meta) {
        section_with(ui, "Strongest champions", |ui| {
            if link(ui, "See all").clicked() {
                self.selected = None;
                self.tab = Tab::Champions;
            }
        });
        let mut rows: Vec<_> =
            self.champ_rows.iter().filter(|r| r.rating.tier().is_some() && r.rating.games >= self.cfg.min_sample as f64).map(|r| (r.cid, r.rating)).collect();
        rows.sort_by(|a, b| b.1.delta.total_cmp(&a.1.delta).then(a.0.cmp(&b.0)));
        let mut open = None;
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            let n = champions::fit(ui.available_width(), 78., 4.).0;
            tiles(ui, &rows[..rows.len().min(n * 2)], 78., 102., 4., |ui, r, (cid, rating)| {
                if self.champ_tile(ui, meta, r, *cid, (&pct(rating.wr), DIM), Some(rating)) {
                    open = Some(*cid);
                }
            });
        });
        if let Some(cid) = open {
            self.show_champion(cid);
        }
    }

    /// The biggest win-rate swings among champions this patch.
    fn movers(&mut self, ui: &mut Ui, meta: &Meta) {
        section_with(ui, "Moved this patch", |ui| {
            if link(ui, "See all").clicked() {
                self.tab = Tab::Changes;
            }
        });
        let c = &meta.patch_changes;
        let mut open = None;
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.;
            if c.hero_risers.is_empty() && c.hero_fallers.is_empty() {
                ui.colored_label(DIM, "Nothing to compare with the last patch yet.");
            }
            for row in c.hero_risers.iter().take(3).chain(c.hero_fallers.iter().take(3)) {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r.expand2(vec2(6., 0.)), INNER, CARD_HI);
                }
                let y = r.center().y;
                let tex = self.tex(ui.ctx(), &meta.champs.get(&row.id.to_string()).map(|c| c.image.clone()).unwrap_or_default());
                paint_icon(ui, Rect::from_center_size(pos2(r.left() + 14., y), vec2(28., 28.)), tex, 5.);
                let ink = if row.delta >= 0. { GOOD } else { BAD };
                let d = text_at(ui, pos2(r.right(), y), Align2::RIGHT_CENTER, &delta_text(row.delta).0, semi(13.5), ink);
                clipped_text(ui, pos2(r.left() + 37., y - 9.), &row.name_en, semi(13.5), TEXT, d.left() - r.left() - 45.);
                let tip = format!("{} to {} win rate", pct(row.baseline_wr), pct(row.current_wr));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                    open = Some(row.id);
                }
            }
        });
        if let Some(cid) = open {
            self.show_champion(cid);
        }
    }

    fn next_goals(&mut self, ui: &mut Ui) {
        section_with(ui, "Closest challenges", |ui| {
            if link(ui, "See all").clicked() {
                self.tab = Tab::Challenges;
            }
        });
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            let rows = self.challenges.as_ref().map(|s| s.closest(4)).unwrap_or_default();
            if rows.is_empty() {
                ui.colored_label(DIM, "Open League to load your challenge progress.");
            }
            for c in rows {
                challenges::small_goal(ui, c);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercise actual egui hit testing without opening a window or connecting to League.
    #[test]
    fn home_actions_open_the_page_they_name() {
        let ctx = egui::Context::default();
        setup(&ctx);
        let cfg = Config::default();
        let data = Data::new(cfg.data_url.as_str(), cfg.cache_hours);
        let (tx, _) = std::sync::mpsc::channel();
        let mut app = App::new(cfg, data, Default::default(), tx);
        // an account that can't exist, so saved history on this machine stays out of the test
        app.shared.write().unwrap().history_account = "c".repeat(64);
        let mut meta = Meta::default();
        let annie = meta.champs.entry("42".into()).or_default();
        annie.name_en = "Annie".into();
        for (label, tab, champion) in [
            ("Champions", Tab::Champions, None),
            ("Patch", Tab::Changes, None),
            ("Browse champions", Tab::Champions, None),
            ("Open Annie", Tab::Champions, Some(42)),
        ] {
            app.tab = Tab::ChampSelect;
            click_text(&ctx, vec2(980., 620.), label, |ctx| {
                app.top_bar(ctx, Some(&meta));
                if app.tab == Tab::ChampSelect {
                    app.dashboard(ctx, &meta, Some(42));
                }
            });
            assert!(app.tab == tab, "{label}");
            assert_eq!(app.selected, champion, "{label}");
            app.selected = None;
        }
    }
}
