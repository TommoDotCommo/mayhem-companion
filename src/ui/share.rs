//! A picture to show others: a match, or what you've done so far. It's drawn like a page, only without a window,
//! then kept as a file and put on the clipboard.
use super::*;
use crate::art::Word;
use crate::face::{Face, FEET, TAGLINE};
use crate::history::{MatchRecord, Summary};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

/// How large it is. The creature's pictures aren't made for more.
pub(super) const SIZE: egui::Vec2 = vec2(1_280., 720.);
/// How wide its words can be, before the yellow.
const ROOM: f32 = 700.;

/// What's on it.
#[derive(Clone, Default)]
pub(super) struct Card {
    title: String,
    won: Option<bool>,
    mood: f64,
    /// The champion behind it. Without one it's the bridge.
    art: Option<String>,
    note: String,
    /// Numbers, each with what it is.
    figures: Vec<(String, String)>,
    /// The picture of each, its rarity, name and letter.
    augments: Vec<(String, Option<usize>, String, Option<Tier>)>,
    /// Pictures in a row at the bottom.
    icons: Vec<String>,
}

impl Card {
    pub(super) fn of_match(g: &MatchRecord, meta: Option<&Meta>, art: bool) -> Card {
        let info = |id: &u32| meta.and_then(|m| m.augs.get(&id.to_string()));
        let augment = |id: &u32| {
            let rarity = info(id).and_then(|a| RARITIES.iter().position(|x| x.0 == a.rarity));
            (meta.and_then(|m| m.aug_icon(*id)).unwrap_or_default(), rarity, history::augment_name(meta, *id), Tier::read(history::had(g, *id)))
        };
        let mut figures = vec![(history::kda(g), "kills, deaths, assists".to_string()), (crate::facts::thousands(g.damage), "damage".into())];
        figures.extend(crate::draft::match_score(g).map(|s| (format!("{s:.0}"), "draft score".into())));
        Card {
            title: history::champion_name(meta, g.champion),
            won: Some(g.win),
            mood: history::mood_after(g),
            art: meta.filter(|_| art).and_then(|m| m.champs.get(&g.champion.to_string())).and_then(|c| backdrop::riot_art(c, "centered")),
            note: format!("{}:{:02}, patch {}", g.duration_secs / 60, g.duration_secs % 60, g.patch),
            figures,
            augments: g.augments.iter().take(6).map(augment).collect(),
            icons: g.items.iter().filter_map(|id| Some(meta?.item_icon(*id))).collect(),
        }
    }

    /// Of several matches, with the champions played most.
    pub(super) fn of_all(title: &str, games: &[MatchRecord], meta: &Meta, more: Vec<(String, String)>) -> Card {
        let mut all = Summary::default();
        games.iter().for_each(|g| all.add(g));
        let mut figures = vec![(format!("{} / {}", all.wins, all.games - all.wins), "won, lost".to_string())];
        if all.games > 0 {
            figures.push((format!("{:.0}%", all.win_rate() * 100.), "win rate".into()));
        }
        figures.extend(more);
        let most = crate::history::summarize(games, crate::history::Group::Champion).into_iter().take(8);
        Card {
            title: title.into(),
            mood: if all.games > 0 { crate::face::good(all.win_rate() - 0.5) } else { 0.5 },
            figures,
            icons: most.filter_map(|(id, _)| Some(meta.champs.get(&id.to_string())?.image.clone())).collect(),
            ..Default::default()
        }
    }

    fn draw(&self, ctx: &egui::Context, images: &mut Images, bridge: &mut Option<egui::TextureHandle>) {
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG)).show(ctx, |ui| {
            let all = ui.max_rect();
            // whoever it is stands between the words and the yellow
            let art = self.art.as_ref().filter(|a| !images.no_art(a));
            let (tex, r) = match art {
                Some(url) => (images.art(ctx, url), Rect::from_center_size(pos2(640., 330.), vec2(1_440., 810.))),
                None => (Some(texture(ctx, bridge, "bridge", include_bytes!("../../assets/bridge.jpg"))), Rect::from_center_size(pos2(560., 360.), vec2(2_160., 720.))),
            };
            if let Some(tex) = tex {
                let whole = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
                ui.painter().add(backdrop::faded(tex, r, whole, |p| backdrop::smooth((p.x - 20.) / 700.) * (1. - 0.75 * backdrop::smooth((p.y - 380.) / 340.))));
            }

            // in the middle, once it's known how high it all is
            let id = egui::Id::new("high");
            let high: f32 = ctx.data(|d| d.get_temp(id)).unwrap_or(all.height());
            let place = Rect::from_min_size(pos2(56., (all.height() - high) / 2.), vec2(ROOM, high));
            let mut words = ui.new_child(egui::UiBuilder::new().max_rect(place).layout(Layout::top_down(Align::Min)));
            self.words(&mut words, images);
            ctx.data_mut(|d| d.insert_temp(id, words.min_rect().height()));

            // the name and what it's of, under the creature that saw it happen
            let middle = pos2(1_088., 268.);
            ui.painter().add(backdrop::wall(all, pos2(812., 762.), 790., middle));
            let side = 246.;
            let creature = Rect::from_min_size(pos2(middle.x - side / 2., 392. - side * (1. - FEET)), vec2(side, side));
            ui.painter().add(art::creature(ctx, "shared", creature, Face { mood: self.mood, gaze: [-0.7, 0.35], asleep: false }));
            text_at(ui, pos2(middle.x, 450.), Align2::CENTER_CENTER, crate::NAME, heavy(70.), INK);
            let line = pos2(middle.x, 530.);
            let words = ui.painter().layout_no_wrap(TAGLINE.into(), heavy(21.), ACCENT).size();
            ui.painter().add(egui::Shape::convex_polygon(label_edge(line, words + vec2(28., 14.), 7.), INK, Stroke::NONE));
            ui.painter().add(leaning_text(ui, line, TAGLINE, heavy(21.), ACCENT));
        });
    }

    fn words(&self, ui: &mut Ui, images: &mut Images) {
        ui.spacing_mut().item_spacing = vec2(0., 0.);
        let ctx = ui.ctx().clone();
        let size = size_for(ui, &self.title, 84., ROOM);
        ui.label(RichText::new(&self.title).font(heavy(size)));
        if let Some(won) = self.won {
            let (word, wide, light) = if won { (Word::Victory, 380., ACCENT.gamma_multiply(0.4)) } else { (Word::Defeat, 342., BAD.gamma_multiply(0.3)) };
            let (r, _) = ui.allocate_exact_size(vec2(ROOM, 112.), Sense::hover());
            let middle = r.min + vec2(wide, wide * word.shape()) / 2. + vec2(-4., -2.);
            ui.painter().add(burst(middle, 640., light, 0.));
            ui.painter().add(art::word_at(&ctx, word, middle, wide));
            let glow = ui.painter().add(egui::Shape::Noop);
            let note = text_at(ui, pos2(r.left() + wide + 18., middle.y + 14.), Align2::LEFT_CENTER, &self.note, semi(23.), TEXT);
            ui.painter().set(glow, shade(note));
        }
        ui.add_space(14.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(44., 16.);
            for (value, what) in &self.figures {
                let value = ui.painter().layout_no_wrap(value.clone(), heavy(48.), TEXT);
                let what = ui.painter().layout_no_wrap(what.clone(), semi(20.), DIM);
                let (r, _) = ui.allocate_exact_size(vec2(value.size().x.max(what.size().x), 82.), Sense::hover());
                ui.painter().add(shade(r));
                ui.painter().galley(r.min, value, TEXT);
                ui.painter().galley(pos2(r.left(), r.bottom() - what.size().y), what, DIM);
            }
        });
        if !self.augments.is_empty() {
            ui.add_space(24.);
        }
        for two in self.augments.chunks(2) {
            const SIDE: f32 = 70.;
            let (r, _) = ui.allocate_exact_size(vec2(ROOM, SIDE + 12.), Sense::hover());
            for ((icon, rarity, name, tier), x) in two.iter().zip([r.left(), r.center().x]) {
                let token = Rect::from_min_size(pos2(x, r.top()), vec2(SIDE, SIDE));
                aug_token(ui, token, images.get(&ctx, icon), *rarity);
                if let Some(tier) = tier {
                    rank(ui, token.right_top() + vec2(-4., 9.), *tier, 40.);
                }
                let size = size_for(ui, name, 25., ROOM / 2. - SIDE - 40.);
                let glow = ui.painter().add(egui::Shape::Noop);
                let name = text_at(ui, pos2(token.right() + 26., token.center().y + 2.), Align2::LEFT_CENTER, name, semi(size), TEXT);
                ui.painter().set(glow, shade(name));
            }
        }
        if !self.icons.is_empty() {
            ui.add_space(if self.augments.is_empty() { 34. } else { 12. });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                for url in &self.icons {
                    let tex = images.get(&ctx, url);
                    icon(ui, tex, 62., ROUND);
                }
            });
        }
    }

    /// Everything in its place, once its pictures are there. Those that take too long are left out.
    pub(super) fn laid_out(&self, scale: f32) -> (egui::Context, paint::Canvas, Vec<egui::epaint::ClippedShape>) {
        let ctx = egui::Context::default();
        setup(&ctx);
        let (mut canvas, mut images, mut bridge) = (paint::Canvas::default(), Images::new(), None);
        let since = std::time::Instant::now();
        let mut frames = 0;
        loop {
            frames += 1;
            let viewport = egui::ViewportInfo { native_pixels_per_point: Some(scale), ..Default::default() };
            let input = egui::RawInput {
                viewports: std::iter::once((egui::ViewportId::ROOT, viewport)).collect(),
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
                time: Some(frames as f64 * 0.1),
                focused: false,
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| self.draw(ctx, &mut images, &mut bridge));
            canvas.update(&out.textures_delta);
            // it takes one to know the fonts, and one to know how high it all is
            if frames > 3 && (!images.busy() || since.elapsed().as_secs() > 8) {
                return (ctx, canvas, out.shapes);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    pub(super) fn picture(&self, scale: f32) -> image::RgbImage {
        let (ctx, canvas, shapes) = self.laid_out(scale);
        canvas.draw(&ctx.tessellate(shapes, scale), SIZE, scale)
    }

    /// Draws it, keeps it as a file and puts it on the clipboard. Drawing can wait seconds for its pictures. If
    /// it's not wanted anymore by then, it's not kept, and whatever was copied since stays on the clipboard.
    fn make(&self, wanted: impl Fn() -> bool) -> Result<Made, String> {
        // nobody looks at most of those that tests make
        let small = cfg!(test) && std::env::var_os("MAYHEM_PICTURES").is_none();
        let picture = self.picture(if small { 0.2 } else { 1. });
        let mut png = vec![];
        picture.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(|e| e.to_string())?;
        if !wanted() {
            return Err("closed before it was done".into());
        }
        let dir = crate::config::data_dir().join("cards");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let file = dir.join(format!("mayhaps-{}.png", crate::collection::now_ms()));
        std::fs::write(&file, &png).map_err(|e| e.to_string())?;
        let size = [picture.width() as usize, picture.height() as usize];
        Ok(Made { pixels: egui::ColorImage::from_rgb(size, picture.as_raw()), copied: cfg!(test) || copy(&png, &picture).is_ok(), file })
    }
}

pub(super) struct Made {
    pixels: egui::ColorImage,
    file: PathBuf,
    copied: bool,
}

/// It's shown over the page, first while it's being made.
pub(super) enum Shared {
    /// Once `_wanted` is gone it isn't.
    Making { made: Receiver<Result<Made, String>>, _wanted: Arc<()> },
    There(egui::TextureHandle, PathBuf, bool),
}

impl App {
    pub(super) fn share(&mut self, card: Card) {
        let (tx, made) = channel();
        let _wanted = Arc::new(());
        let wanted = Arc::downgrade(&_wanted);
        let make = move || {
            let _ = tx.send(card.make(|| wanted.strong_count() > 0));
            repaint();
        };
        self.shell.shared = Some(Shared::Making { made, _wanted });
        if let Err(e) = std::thread::Builder::new().name("share".into()).spawn(make) {
            self.notify(format!("Couldn't make the picture: {e}"));
        }
    }

    pub(super) fn show_shared(&mut self, ctx: &egui::Context) {
        if let Some(Shared::Making { made, .. }) = &self.shell.shared {
            self.shell.shared = match made.try_recv() {
                Ok(Ok(made)) => Some(Shared::There(ctx.load_texture("shared", made.pixels, egui::TextureOptions::LINEAR), made.file, made.copied)),
                Ok(Err(e)) => {
                    self.notify(format!("Couldn't make the picture: {e}"));
                    None
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
                Err(_) => return self.over_the_page(ctx, None),
            };
        }
        if let Some(Shared::There(texture, file, copied)) = &self.shell.shared {
            let there = (texture.id(), file.clone(), *copied);
            self.over_the_page(ctx, Some(there));
        }
    }

    fn over_the_page(&mut self, ctx: &egui::Context, there: Option<(egui::TextureId, PathBuf, bool)>) {
        let screen = ctx.screen_rect();
        let mut close = egui::Area::new("shared-back".into()).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, 0., BG.gamma_multiply(0.86));
            resp.clicked()
        });
        // the picture stands on a foot with what to do with it
        const FOOT: f32 = 64.;
        // no larger than it is, or it's not as sharp as what others will see
        let wide = (screen.width() - 120.).min((screen.height() - shell::BAR - FOOT - 66.) * SIZE.x / SIZE.y).min(SIZE.x / ctx.pixels_per_point());
        let landed = done(age_of(ctx, "shared", there.is_some()), 0., 0.2);
        if landed < 1. {
            ctx.request_repaint();
        }
        egui::Area::new("shared".into()).order(egui::Order::Foreground).anchor(Align2::CENTER_CENTER, vec2(0., shell::BAR / 2.)).show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(wide, wide * SIZE.y / SIZE.x + FOOT), Sense::click());
            if there.is_none() {
                ui.set_opacity(landed);
            }
            let r = Rect::from_center_size(r.center(), r.size() * (1. + 0.15 * (1. - landed)));
            // with an edge under it like the buttons
            ui.painter().rect_filled(r.with_min_y(r.center().y).translate(vec2(0., 6.)), ROUND, FUR);
            ui.painter().rect_filled(r, ROUND, CARD);
            let (picture, foot) = r.split_top_bottom_at_y(r.bottom() - FOOT);
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(foot.shrink2(vec2(18., 0.))).layout(Layout::left_to_right(Align::Center)));
            let Some((texture, file, copied)) = there else {
                ui.painter().add(self.mark.waiting(ctx, Rect::from_center_size(picture.center(), vec2(150., 150.))));
                ui.colored_label(DIM, "Making the picture");
                return;
            };
            let round = Rounding { sw: 0., se: 0., ..Rounding::same(ROUND) };
            egui::Image::new(egui::load::SizedTexture::new(texture, picture.size())).rounding(round).paint_at(&ui, picture);
            let says = if copied { "Copied. Paste it with Ctrl+V." } else { "Saved. Windows didn't let it be copied." };
            ui.label(RichText::new(says).font(semi(16.)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close.inner |= primary(ui, "Done").clicked();
                if button(ui, "Show the file").clicked() {
                    outside(|| drop(std::process::Command::new("explorer").arg(format!("/select,{}", file.display())).spawn()));
                }
            });
        });
        if close.inner || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.shell.shared = None;
        }
    }
}

/// Puts it on the clipboard, both as a PNG and as the older kind of picture that every program knows.
fn copy(png: &[u8], picture: &image::RgbImage) -> windows::core::Result<()> {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::{DataExchange::*, Memory::*, Ole::CF_DIB};
    let put = |format: u32, bytes: &[u8]| unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let to = GlobalLock(memory) as *mut u8;
        let put = if to.is_null() {
            Err(windows::core::Error::from_win32())
        } else {
            to.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            let _ = GlobalUnlock(memory);
            SetClipboardData(format, HANDLE(memory.0)).map(drop)
        };
        // it belongs to the clipboard from here on, but only if it's there
        if put.is_err() {
            let _ = GlobalFree(memory);
        }
        put
    };
    // another program may be at it just now
    let mut tries = 10;
    while let Err(e) = unsafe { OpenClipboard(None) } {
        tries -= 1;
        if tries == 0 {
            return Err(e);
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let done = unsafe { EmptyClipboard() }.and_then(|_| put(CF_DIB.0 as u32, &bitmap(picture))).and_then(|_| put(unsafe { RegisterClipboardFormatW(windows::core::w!("PNG")) }, png));
    let _ = unsafe { CloseClipboard() };
    done
}

/// A bitmap without the header of its file: 40 bytes about it, then the rows from the bottom up.
fn bitmap(picture: &image::RgbImage) -> Vec<u8> {
    let (w, h) = picture.dimensions();
    let row = (w * 3).next_multiple_of(4);
    let about = [40, w, h, 1 | 24 << 16, 0, row * h, 0, 0, 0, 0];
    let mut out: Vec<u8> = about.into_iter().flat_map(u32::to_le_bytes).collect();
    for y in (0..h).rev() {
        out.extend((0..w).flat_map(|x| {
            let [r, g, b] = picture.get_pixel(x, y).0;
            [b, g, r]
        }));
        out.resize(40 + (row * (h - y)) as usize, 0);
    }
    out
}

#[test]
fn a_bitmap_is_upside_down() {
    let picture = image::RgbImage::from_fn(3, 2, |x, y| image::Rgb([x as u8, y as u8, 9]));
    let made = bitmap(&picture);
    assert_eq!(made.len(), 40 + 2 * 12);
    assert_eq!(made[..4], [40, 0, 0, 0]);
    assert_eq!(made[40..52], [9, 1, 0, 9, 1, 1, 9, 1, 2, 0, 0, 0]);
    assert_eq!(made[52..], [9, 0, 0, 9, 0, 1, 9, 0, 2, 0, 0, 0]);
}
