//! Shared navigation and the overview shown between games.
use super::*;

fn texture(ctx: &egui::Context, slot: &mut Option<egui::TextureHandle>, key: &str, bytes: &[u8]) -> egui::TextureId {
    slot.get_or_insert_with(|| {
        let img = image::load_from_memory(bytes).expect("packaged artwork");
        let limit = ctx.input(|input| input.max_texture_side) as u32;
        let img = if img.width().max(img.height()) > limit {
            img.thumbnail(limit, limit)
        } else {
            img
        }.into_rgba8();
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

impl App {
    pub(super) fn top_bar(&mut self, ctx: &egui::Context, meta: Option<&Meta>) {
        let (status, online, live) = {
            let s = self.shared.read().unwrap();
            let status = match (s.client, s.mayhem, s.phase.as_str()) {
                _ if s.demo => "Demo mode",
                (Client::NotRunning, ..) => "League offline",
                (_, Some(false), _) => "Other mode",
                (_, Some(true), "ChampSelect") => "Champ select",
                (_, Some(true), "InProgress") => "In game",
                _ => "Connected",
            };
            (status, s.client == Client::Connected, s.game.is_some() || s.champ_select.is_some())
        };
        let logo = texture(ctx, &mut self.logo, "mark", include_bytes!("../../assets/app.png"));
        egui::TopBottomPanel::top("top").exact_height(70.).frame(egui::Frame::none().fill(PANEL)).show(ctx, |ui| {
            let r = ui.max_rect();
            let y = r.center().y;
            let compact = r.width() < 1250.;
            let x = r.left() + if compact { 16. } else { 26. };
            let p = ui.painter();
            p.hline(r.x_range(), r.bottom() - 1., Stroke::new(1.0_f32, BORDER));
            paint_icon(ui, Rect::from_center_size(pos2(x + 20., y), vec2(40., 40.)), Some(logo), 0.);
            text_at(ui, pos2(x + 50., y - 7.), Align2::LEFT_CENTER, "MAYHEM", heavy(19.), TEXT);
            text_at(ui, pos2(x + 51., y + 11.), Align2::LEFT_CENTER, "C O M P A N I O N", bold(10.), DIM);
            let brand = ui.interact(
                Rect::from_min_size(pos2(x, y - 24.), vec2(142., 48.)),
                ui.id().with("brand"),
                Sense::click(),
            );
            if brand.on_hover_text(crate::LEGAL).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.tab = Tab::ChampSelect;
            }
            let mut left = x + if compact { 154. } else { 181. };
            for (i, (tab, label, glyph)) in [
                (Tab::ChampSelect, if live { "Live" } else { "Home" }, '\u{e80f}'),
                (Tab::Champions, "Champions", '\u{e716}'),
                (Tab::Augments, "Augments", '\u{e8b1}'),
                (Tab::Lab, "Lab", '\u{e943}'),
                (Tab::History, "History", '\u{e81c}'),
                (Tab::Challenges, "Challenges", '\u{e735}'),
                (Tab::Changes, "Patch changes", '\u{e9d2}'),
            ]
            .into_iter()
            .enumerate()
            {
                let font = semi(if compact { 13.5 } else { 14.5 });
                let w = p.layout_no_wrap(label.into(), font.clone(), TEXT).size().x + if compact { 21. } else { 50. };
                let area = Rect::from_min_size(pos2(left, r.top()), vec2(w, r.height()));
                let response =
                    ui.interact(area, ui.id().with(i), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                if response.clicked() {
                    self.tab = tab;
                }
                let on = self.tab == tab;
                let ink = if on {
                    PINK
                } else if response.hovered() {
                    TEXT
                } else {
                    DIM
                };
                if on {
                    p.rect_filled(
                        Rect::from_min_max(pos2(left + 8., r.bottom() - 3.), pos2(left + w - 8., r.bottom())),
                        1.5,
                        PINK,
                    );
                }
                if !compact {
                    text_at(ui, pos2(left + 14., y), Align2::LEFT_CENTER, &glyph.to_string(), symbol(16.), ink);
                }
                text_at(ui, pos2(left + if compact { 10. } else { 37. }, y), Align2::LEFT_CENTER, label, font, ink);
                left += w;
            }
            let center = pos2(r.right() - 39., y);
            let gear = Rect::from_center_size(center, vec2(36., 36.));
            let resp = ui
                .interact(gear, ui.id().with("settings"), Sense::click())
                .on_hover_text("Settings")
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                self.tab = Tab::Settings;
            }
            p.rect_filled(gear, 9., if resp.hovered() || self.tab == Tab::Settings { CARD_HI } else { CARD });
            text_at(
                ui,
                center,
                Align2::CENTER_CENTER,
                "\u{e713}",
                symbol(19.),
                if self.tab == Tab::Settings { PINK } else { TEXT },
            );
            let available = gear.left() - left - 16.;
            let label = if available > 118. {
                status
            } else if online {
                "Online"
            } else {
                "Offline"
            };
            let bounds = text_at(ui, pos2(gear.left() - 17., y), Align2::RIGHT_CENTER, label, semi(12.5), DIM);
            p.circle_filled(pos2(bounds.left() - 10., y), 3.5, if online { GOOD } else { FAINT });
            let mut details = meta
                .map(|m| {
                    format!("{status} · Patch {} · {} games", m.patch_prefix, games(m.patch_changes.current_games))
                })
                .unwrap_or(status.into());
            let message = self.shared.read().unwrap().status.clone();
            if !message.is_empty() {
                details.push_str(&format!("\n{message}"));
            }
            ui.interact(bounds, ui.id().with("status"), Sense::hover()).on_hover_text(details);
        });
    }

    pub(super) fn dashboard(&mut self, ctx: &egui::Context, meta: &Meta, last: Option<u32>) {
        let art = texture(ctx, &mut self.bridge, "bridge", include_bytes!("../../assets/bridge.png"));
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
            page_scroll(ui, "home", |ui| {
                let w = ui.available_width();
                let h = (w * 0.226).min(ui.available_height() - 436.).clamp(219., 310.);
                let (hero, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                let aspect = w / h;
                let visible = (3. / aspect).clamp(0.62, 1.);
                let uv = Rect::from_min_size(pos2(0., (1. - visible) * 0.12), vec2(1., visible));
                egui::Image::new(egui::load::SizedTexture::new(art, hero.size()))
                    .uv(uv)
                    .rounding(17.)
                    .paint_at(ui, hero);
                ui.painter().rect_stroke(hero, 17., Stroke::new(1.0_f32, Color32::from_white_alpha(32)));
                let x = hero.left() + w.min(1320.) * 0.034;
                let cy = hero.center().y;
                let label = if meta.patch_changes.current_games > 0. {
                    format!("PATCH {}    /    {} GAMES", meta.patch_prefix, games(meta.patch_changes.current_games))
                } else {
                    format!("PATCH {}", meta.patch_prefix)
                };
                text_at(ui, pos2(x, cy - 76.), Align2::LEFT_CENTER, &label, bold(12.5), ACCENT);
                text_at(
                    ui,
                    pos2(x - 2., cy - 34.),
                    Align2::LEFT_CENTER,
                    "ARAM Mayhem",
                    heavy((w * 0.045).clamp(40., 58.)),
                    TEXT,
                );
                text_at(
                    ui,
                    pos2(x, cy + 12.),
                    Align2::LEFT_CENTER,
                    "Your picks appear here when champion select starts.",
                    reg(14.5),
                    Color32::from_rgb(205, 217, 240),
                );
                let mut left = x;
                for (i, label) in ["Browse champions", if last.is_some() { "Last champion" } else { "Patch changes" }, "Last report"]
                    .into_iter()
                    .enumerate()
                {
                    let rect = Rect::from_min_size(pos2(left, cy + 45.), vec2(if i == 0 { 181. } else { 149. }, 41.));
                    let resp = ui
                        .interact(rect, ui.id().with(("hero", i)), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let fill = match (i, resp.hovered()) {
                        (0, true) => Color32::from_rgb(255, 139, 191),
                        (0, false) => PINK,
                        (_, true) => CARD_HI,
                        _ => PANEL,
                    };
                    let ink = if i == 0 { BG } else { TEXT };
                    ui.painter().rect_filled(rect, 9., fill);
                    if i > 0 {
                        ui.painter().rect_stroke(rect, 9., Stroke::new(1.0_f32, BORDER));
                    }
                    text_at(ui, pos2(left + 16., rect.center().y), Align2::LEFT_CENTER, label, bold(14.), ink);
                    text_at(
                        ui,
                        pos2(rect.right() - 17., rect.center().y),
                        Align2::RIGHT_CENTER,
                        "\u{e72a}",
                        symbol(13.),
                        ink,
                    );
                    if resp.clicked() {
                        if i == 0 {
                            self.search.clear();
                            self.tab = Tab::Champions;
                        } else if i == 2 {
                            self.tab = Tab::History;
                            self.open_latest();
                        } else if let Some(cid) = last {
                            self.show_champion(cid);
                        } else {
                            self.tab = Tab::Changes;
                        }
                    }
                    left = rect.right() + 12.;
                }
                ui.add_space(13.);
                ui.spacing_mut().item_spacing.x = 20.;
                ui.columns(2, |cols| {
                    self.ranking(&mut cols[0], meta, false);
                    self.ranking(&mut cols[1], meta, true);
                });
                ui.add_space(10.);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 9.;
                    for (key, label) in [
                        (&self.cfg.companion_hotkey, "Companion"),
                        (&self.cfg.panel_hotkey, "In-game panel"),
                        (&self.cfg.capture_hotkey, "Screenshot"),
                        (&self.cfg.rescan_hotkey, "Rescan"),
                    ] {
                        chip(ui, key, DIM, CARD_HI);
                        ui.label(RichText::new(label).font(reg(12.5)).color(DIM));
                        ui.add_space(10.);
                    }
                });
            })
        });
    }

    fn show_champion(&mut self, cid: u32) {
        self.selected = Some(cid);
        self.search.clear();
        self.tab = Tab::Champions;
    }

    fn ranking(&mut self, ui: &mut Ui, meta: &Meta, aug: bool) {
        let mut list: Vec<_> = if aug {
            self.aug_rows
                .iter()
                .filter(|r|r.rating.games>=self.cfg.min_sample as f64)
                .take(5)
                .map(|r| (r.id, r.name.clone(), r.rating, r.icon.clone(), RARITIES[r.rarity].1.to_owned()))
                .collect()
        } else {
            let mut champs: Vec<_> = self.champ_rows.iter().filter(|r|r.rating.games>=self.cfg.min_sample as f64).collect();
            champs.sort_by(|a, b| b.rating.delta.total_cmp(&a.rating.delta).then(a.cid.cmp(&b.cid)));
            champs
                .into_iter()
                .take(5)
                .filter_map(|r| {
                    let c = meta.champs.get(&r.cid.to_string())?;
                    Some((r.cid, r.name.clone(), r.rating, c.image.clone(), c.tags.join(" / ")))
                })
                .collect()
        };
        let color = if aug { PINK } else { ACCENT };
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8., 0.);
            let w = ui.available_width();
            let (head, _) = ui.allocate_exact_size(vec2(w, 43.), Sense::hover());
            let y = head.center().y - 2.;
            text_at(
                ui,
                pos2(head.left() + 5., y),
                Align2::LEFT_CENTER,
                if aug { "\u{e8b1}" } else { "\u{e716}" },
                symbol(19.),
                color,
            );
            text_at(
                ui,
                pos2(head.left() + 34., y),
                Align2::LEFT_CENTER,
                if aug { "Top augments" } else { "Top champions" },
                bold(19.),
                TEXT,
            );
            let more = Rect::from_center_size(pos2(head.right() - 41., y), vec2(82., 32.));
            let resp = ui
                .interact(more, ui.id().with(("all", aug)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            text_at(
                ui,
                more.center(),
                Align2::CENTER_CENTER,
                "View all  →",
                semi(13.5),
                if resp.hovered() { TEXT } else { color },
            );
            if resp.clicked() {
                if aug {
                    self.reset_augments();
                    self.tab = Tab::Augments;
                } else {
                    self.search.clear();
                    self.sort = ChampSort::Tier;
                    self.tab = Tab::Champions;
                }
            }
            for (index, (id, name, rating, url, subtitle)) in list.drain(..).enumerate() {
                let (row, resp) = ui.allocate_exact_size(vec2(w, 59.), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                let p = ui.painter();
                let y = row.center().y;
                let l = row.left();
                let r = row.right();
                p.hline(row.x_range(), row.top(), Stroke::new(1.0_f32, BORDER));
                if resp.hovered() {
                    p.rect_filled(row.shrink(1.), 8., CARD_HI);
                }
                text_at(ui, pos2(l + 15., y), Align2::CENTER_CENTER, &format!("{:02}", index + 1), bold(12.), FAINT);
                let tex = self.tex(ui.ctx(), &url);
                let square = Rect::from_center_size(pos2(l + 58., y), vec2(39., 39.));
                if aug {
                    p.rect_filled(square, 9., BG);
                }
                paint_icon(ui, square, tex, 9.);
                let name = elide(ui, &name, semi(15.), w - 241.);
                let subtitle = elide(ui, &subtitle, reg(12.), w - 241.);
                text_at(ui, pos2(l + 91., y - 9.), Align2::LEFT_CENTER, &name, semi(15.), TEXT);
                text_at(ui, pos2(l + 91., y + 11.), Align2::LEFT_CENTER, &subtitle, reg(12.), DIM);
                tier_pill_at(ui, pos2(r - 139., y), rating.tier, 13.);
                text_at(ui, pos2(r - 9., y - 7.), Align2::RIGHT_CENTER, &pct(rating.wr), bold(15.), TEXT);
                let track = Rect::from_min_size(pos2(r - 94., y + 10.), vec2(85., 4.));
                p.rect_filled(track, 2., CARD_HI);
                p.rect_filled(
                    Rect::from_min_size(track.min, vec2(track.width() * rating.wr.clamp(0., 1.) as f32, 4.)),
                    2.,
                    color,
                );
                if resp
                    .on_hover_text(format!("{} adjusted win rate · {} games", pct(rating.wr), games(rating.games)))
                    .clicked()
                {
                    if aug {
                        self.reset_augments();
                        self.aug_selected = Some(id);
                        self.tab = Tab::Augments;
                    } else {
                        self.show_champion(id);
                    }
                }
            }
        });
    }
    fn reset_augments(&mut self) {
        self.aug_search.clear();
        self.aug_cat = None;
        self.aug_rarity = [true; 3];
        self.starred = false;
    }
}

impl App {
    pub(super) fn page_header(&mut self, ui: &mut Ui, title: &str, sub: &str) {
        let art = texture(ui.ctx(), &mut self.bridge, "bridge", include_bytes!("../../assets/bridge.png"));
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 102.), Sense::hover());
        ui.painter().rect_filled(rect, 14., PANEL);
        let width = (rect.width() * 0.53).min(690.);
        let image = Rect::from_min_size(rect.right_top() - vec2(width, 0.), vec2(width, rect.height()));
        let uv = Rect::from_min_max(pos2(0., 0.23), pos2(1., 0.23 + 306. / width));
        egui::Image::new(egui::load::SizedTexture::new(art, image.size())).uv(uv).rounding(14.).paint_at(ui, image);
        let mut mesh = egui::Mesh::default();
        let end = image.left() + width * 0.58;
        for (x, color) in [(image.left(), PANEL), (end, Color32::TRANSPARENT)] {
            mesh.colored_vertex(pos2(x, image.top()), color);
            mesh.colored_vertex(pos2(x, image.bottom()), color);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        ui.painter().add(egui::Shape::mesh(mesh));
        ui.painter().rect_stroke(rect, 14., Stroke::new(1.0_f32, BORDER));
        text_at(ui, rect.left_center() + vec2(23., -11.), Align2::LEFT_CENTER, title, heavy(29.), TEXT);
        text_at(ui, rect.left_center() + vec2(24., 20.), Align2::LEFT_CENTER, sub, semi(13.), DIM);
        ui.add_space(12.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, RawInput};

    // Exercise actual egui hit testing without opening a window or connecting to League.
    #[test]
    fn compact_dashboard_actions_have_independent_targets() {
        let ctx = egui::Context::default();
        setup(&ctx);
        let cfg = Config::default();
        let data = Data::new(cfg.data_url.as_str(), cfg.cache_hours);
        let (tx, _) = std::sync::mpsc::channel();
        let mut app = App::new(cfg, data, Default::default(), tx);
        let meta = Meta::default();
        let mut frame = |events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(980., 620.))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                app.top_bar(ctx, Some(&meta));
                app.dashboard(ctx, &meta, Some(42));
            });
            (app.tab, app.selected)
        };
        frame(vec![]);
        let mut click = |pos| {
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(vec![Event::PointerMoved(pos), button(true)]);
            frame(vec![button(false)])
        };
        assert!(click(pos2(427., 360.)).0 == Tab::Champions);
        assert!(click(pos2(890., 360.)).0 == Tab::Augments);
        let last = click(pos2(325., 265.));
        assert!(last.0 == Tab::Champions && last.1 == Some(42));
        assert!(click(pos2(480., 265.)).0 == Tab::History);
        assert!(click(pos2(941., 35.)).0 == Tab::Settings);
    }
}
