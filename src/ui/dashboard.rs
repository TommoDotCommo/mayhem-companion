//! Home: what you've been doing lately, and what's strong right now.
use super::*;
use champions::tiles;
use history::{ago, champion_name, form_tiles};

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

impl App {
    pub(super) fn dashboard(&mut self, ctx: &egui::Context, meta: &Meta, last: Option<u32>) {
        self.load_history(true);
        self.load_challenges();
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
            page_scroll(ui, "home", |ui| {
                self.band(ui, meta);
                self.lately(ui, meta, last);
                split(ui, 18., &[1.15, 1., 1.], |cols| {
                    self.strongest(&mut cols[0], meta);
                    self.movers(&mut cols[1], meta);
                    self.next_goals(&mut cols[2]);
                });
                ui.add_space(18.);
                ui.horizontal_wrapped(|ui| {
                    for (key, label) in [
                        (&self.cfg.companion_hotkey, "Open or close this window"),
                        (&self.cfg.panel_hotkey, "In-game panel"),
                        (&self.cfg.rescan_hotkey, "Read the cards again"),
                        (&self.cfg.capture_hotkey, "Screenshot"),
                    ] {
                        chip(ui, key, TEXT, CARD_HI);
                        ui.label(RichText::new(label).font(reg(12.5)).color(DIM));
                        ui.add_space(12.);
                    }
                });
                ui.add_space(12.);
            })
        });
    }

    fn band(&mut self, ui: &mut Ui, meta: &Meta) {
        let art = texture(ui.ctx(), &mut self.bridge, "bridge", include_bytes!("../../assets/bridge.png"));
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 132.), Sense::hover());
        ui.painter().rect_filled(r, 12., PANEL);
        let width = r.width() * 0.66;
        let image = Rect::from_min_size(r.right_top() - vec2(width, 0.), vec2(width, r.height()));
        let uv = Rect::from_min_max(pos2(0., 0.2), pos2(1., 0.2 + 3. * r.height() / width));
        egui::Image::new(egui::load::SizedTexture::new(art, image.size())).uv(uv).rounding(12.).paint_at(ui, image);
        let mut mesh = egui::Mesh::default();
        for (x, color) in [(image.left(), PANEL), (image.left() + width * 0.6, Color32::TRANSPARENT)] {
            mesh.colored_vertex(pos2(x, image.top()), color);
            mesh.colored_vertex(pos2(x, image.bottom()), color);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        ui.painter().add(egui::Shape::mesh(mesh));
        let connected = self.shared.read().unwrap().client == Client::Connected;
        let line = if connected { "Ready. Your picks appear here when champion select starts." } else { "Open League and this page follows your match." };
        text_at(ui, pos2(r.left() + 24., r.top() + 46.), Align2::LEFT_CENTER, "ARAM Mayhem", heavy(36.), TEXT);
        text_at(ui, pos2(r.left() + 25., r.top() + 80.), Align2::LEFT_CENTER, line, reg(14.5), TEXT);
        let mut patch = format!("Patch {}", meta.patch_prefix);
        if meta.patch_changes.current_games > 0. {
            patch += &format!(", {} so far", in_games(meta.patch_changes.current_games));
        }
        text_at(ui, pos2(r.left() + 25., r.top() + 101.), Align2::LEFT_CENTER, &patch, reg(13.), DIM);
    }

    /// The last match and recent form.
    fn lately(&mut self, ui: &mut Ui, meta: &Meta, last: Option<u32>) {
        let Some(game) = self.history_records.first().cloned() else {
            section(ui, "Your matches");
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label("Your results, records and draft score build up here. Open League to load your last 40 matches.");
                ui.horizontal(|ui| {
                    if primary(ui, "Browse champions").clicked() {
                        self.selected = None;
                        self.tab = Tab::Champions;
                    }
                    if let Some(cid) = last {
                        if ui.button(format!("Open {}", meta.champ_name(cid))).clicked() {
                            self.show_champion(cid);
                        }
                    }
                });
            });
            return;
        };
        let mut report = None;
        split(ui, 18., &[1.35, 1.], |cols| {
            let ui = &mut cols[0];
            section(ui, "Last match");
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 126.), Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open the match report");
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Last match"));
            ui.painter().rect_filled(r, 10., if resp.hovered() { CARD_HI } else { PANEL });
            let tex = self.tex(ui.ctx(), &meta.champs.get(&game.champion.to_string()).map(|c| c.image.clone()).unwrap_or_default());
            let face = Rect::from_min_size(r.min + vec2(14., 14.), vec2(98., 98.));
            paint_icon(ui, face, tex, 9.);
            let x = face.right() + 16.;
            let (word, ink) = if game.win { ("Victory", GOOD) } else { ("Defeat", BAD) };
            let result = text_at(ui, pos2(r.right() - 16., r.top() + 28.), Align2::RIGHT_CENTER, word, heavy(22.), ink);
            clipped_text(ui, pos2(x, r.top() + 14.), &champion_name(Some(meta), game.champion), heavy(22.), TEXT, result.left() - x - 8.);
            let kda = format!("{} / {} / {}", game.kills, game.deaths, game.assists);
            let kda = text_at(ui, pos2(x, r.top() + 55.), Align2::LEFT_CENTER, &kda, semi(15.), TEXT);
            let more = format!("{} damage, {}", crate::facts::thousands(game.damage), ago(game.created_ms));
            clipped_text(ui, pos2(kda.right() + 12., r.top() + 46.), &more, reg(13.5), DIM, r.right() - kda.right() - 28.);
            let mut left = x;
            for id in &game.augments {
                let row = self.aug_rows.iter().find(|a| a.id == *id);
                let tex = row.and_then(|row| self.images.get(ui.ctx(), &row.icon));
                aug_token(ui, Rect::from_min_size(pos2(left, r.top() + 72.), vec2(40., 40.)), tex, row.map(|r| r.rarity));
                left += 46.;
            }
            left += 10.;
            for id in &game.items {
                if left + 32. > r.right() - 12. {
                    break;
                }
                let tex = self.tex(ui.ctx(), &meta.item_icon(*id));
                paint_icon(ui, Rect::from_min_size(pos2(left, r.top() + 77.), vec2(30., 30.)), tex, 5.);
                left += 34.;
            }
            if resp.clicked() {
                report = Some(game.game_id);
            }

            let ui = &mut cols[1];
            section(ui, "Recent form");
            let recent: Vec<_> = self.history_records.iter().take(20).collect();
            let wins = recent.iter().filter(|g| g.win).count();
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 126.), Sense::hover());
            ui.painter().rect_filled(r, 10., PANEL);
            let rate = wins as f64 / recent.len() as f64;
            let big = text_at(ui, r.min + vec2(16., 30.), Align2::LEFT_CENTER, &format!("{wins} of {}", recent.len()), heavy(26.), TEXT);
            text_at(ui, pos2(big.right() + 10., r.top() + 32.), Align2::LEFT_CENTER, "won", semi(14.), DIM);
            text_at(ui, pos2(r.right() - 16., r.top() + 30.), Align2::RIGHT_CENTER, &format!("{:.0}%", rate * 100.), heavy(22.), wr_color(rate - 0.5));
            let tiles = Rect::from_min_size(r.min + vec2(16., 56.), vec2(r.width() - 32., 28.));
            report = report.or(form_tiles(ui, tiles, &recent[..recent.len().min(10)], Some(meta)));
            let session = crate::collection::record(crate::collection::session(&self.history_records, crate::collection::now_ms()));
            clipped_text(ui, r.min + vec2(16., 95.), &format!("This session: {session}"), reg(13.), DIM, r.width() - 32.);
        });
        if let Some(id) = report {
            self.open_report(id);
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
            self.champ_rows.iter().filter(|r| r.rating.games >= self.cfg.min_sample as f64).map(|r| (r.cid, r.rating)).collect();
        rows.sort_by(|a, b| b.1.delta.total_cmp(&a.1.delta).then(a.0.cmp(&b.0)));
        let mut open = None;
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            let n = champions::fit(ui.available_width(), 78., 4.).0;
            tiles(ui, &rows[..rows.len().min(n * 2)], 78., 102., 4., |ui, r, (cid, rating)| {
                if self.champ_tile(ui, meta, r, *cid, (&pct(rating.wr), DIM), Some(rating.tier)) {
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
                    ui.painter().rect_filled(r.expand2(vec2(6., 0.)), 6., CARD_HI);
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
