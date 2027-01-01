//! Look and feel + the shared controls of the companion window.
//!
//! All of it comes from the logo: yellow, ink on it, a label that leans, and a creature that can't hide
//! what it thinks.
//! - Yellow is the bar across the top. Below it, it's only what matters most: the card to take, the main
//!   button, what's chosen or can be clicked. What's written on it is ink.
//! - A label leans on the one thing a view is about: the open tab, the call to push, right or wrong.
//! - Light comes from the creature on the bar, in the colour of its mood, and from behind whatever is best.
//! - Tiers are the letters of a high-score list, made of something better the higher they are. Those colours,
//!   and the rarities', mean nothing else. GOOD/BAD = better or worse.
//! - What's large and made of something (letters, results, medals) lands when it's news. The rest is flat,
//!   with tight corners, and does without outlines. Buttons stand out as far as a key does.
//! - Augments sit in the game's cut-corner frame; nothing else has cut corners. Fur is for the creature
//!   and the name.
//!
//! The overlay and the page for OBS go by the same rules. What moves does so because of something you did:
//! a page opening, a choice changing. By themselves only the label under the name changes, lightning and fire
//! flicker and the light around them turns, and none of that while another window is in front.

use crate::face::Face;
use crate::model::{ChampRating, Tier, RARITIES};
use egui::{
    emath::Rot2, epaint::{tessellator::path::rounded_rectangle, PathStroke, TextShape}, pos2, vec2, Align, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Layout, Pos2, Rect,
    Response, RichText, Rounding, Sense, Shape, Stroke, TextStyle, Ui, UiBuilder, Vec2,
};

pub const BG: Color32 = Color32::from_rgb(0x0f, 0x07, 0x22);
/// A list beside the page, and what floats over it.
pub const PANEL: Color32 = Color32::from_rgb(0x16, 0x0a, 0x31);
pub const CARD: Color32 = Color32::from_rgb(0x1f, 0x10, 0x42);
/// Raised: buttons, and a row under the pointer.
pub const CARD_HI: Color32 = Color32::from_rgb(0x36, 0x1a, 0x70);
/// A button under the pointer.
pub const LIT: Color32 = Color32::from_rgb(0x4f, 0x29, 0xa0);
/// A button: its face, that under the pointer, and the edge at its foot.
pub const KEY: Color32 = Color32::from_rgb(0x44, 0x22, 0x8e);
pub const KEY_LIT: Color32 = Color32::from_rgb(0x58, 0x31, 0xb4);
pub const KEY_EDGE: Color32 = Color32::from_rgb(0x2b, 0x13, 0x60);
pub const BORDER: Color32 = Color32::from_rgb(0x4b, 0x35, 0x86);
pub const TEXT: Color32 = Color32::from_rgb(0xff, 0xfd, 0xf8);
pub const DIM: Color32 = Color32::from_rgb(0xc0, 0xb2, 0xe0);
pub const FAINT: Color32 = Color32::from_rgb(0x9d, 0x8d, 0xc6);
pub const ACCENT: Color32 = Color32::from_rgb(0xff, 0xc8, 0x14);
/// Under the pointer.
pub const GOLD: Color32 = Color32::from_rgb(0xff, 0xda, 0x55);
/// Words on yellow and on the other bright colours.
pub const INK: Color32 = Color32::from_rgb(0x1d, 0x0a, 0x45);
/// The creature's own purple, for the edge of the yellow.
pub const FUR: Color32 = Color32::from_rgb(0x6a, 0x1b, 0xe0);
pub const GOOD: Color32 = Color32::from_rgb(0x2f, 0xe3, 0x9b);
pub const BAD: Color32 = Color32::from_rgb(0xff, 0x5c, 0x6c);
pub const WARN: Color32 = Color32::from_rgb(0xff, 0x93, 0x3a);
/// A bar that's neither.
pub const EVEN: Color32 = Color32::from_rgb(0x7d, 0x55, 0xdd);
/// Sunken: text fields, tracks and segmented controls.
pub const FIELD: Color32 = Color32::from_rgb(0x08, 0x03, 0x15);
/// The corners of everything big, and of what's inside it.
pub const ROUND: f32 = 8.;
pub const INNER: f32 = 6.;
/// Every control on a toolbar is this tall, so rows line up.
pub const CONTROL: f32 = 32.0;

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn reg(size: f32) -> FontId {
    FontId::proportional(size)
}

/// The logo's font, with Segoe UI from Windows for letters it lacks, + a dark theme.
pub fn setup(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::path::Path::new(r"C:\Windows\Fonts");
    let mut add = |key: &str, file: &str| -> bool {
        match std::fs::read(dir.join(file)) {
            Ok(bytes) => {
                fonts.font_data.insert(key.into(), FontData::from_owned(bytes));
                true
            }
            Err(_) => false,
        }
    };
    let has_icons = add("fluent", "SegoeIcons.ttf") || add("fluent", "segmdl2.ttf");
    let has_reg = add("segoe", "segoeui.ttf");
    let has_sb = add("segoe_sb", "seguisb.ttf");
    let has_b = add("segoe_b", "segoeuib.ttf");
    let has_sym = add("segoe_sym", "seguisym.ttf");
    for (key, font) in [("display", crate::face::FONT), ("semi", crate::face::SEMI), ("medium", crate::face::MEDIUM)] {
        fonts.font_data.insert(key.into(), FontData::from_static(font));
    }
    let base = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let family = |first: &[Option<&str>]| {
        let mut v: Vec<String> = first.iter().flatten().map(|name| name.to_string()).collect();
        if has_reg {
            v.push("segoe".into());
        }
        if has_sym {
            v.push("segoe_sym".into());
        }
        v.extend(base.iter().cloned());
        v
    };
    let icons = family(&[has_icons.then_some("fluent")]);
    let display = family(&[Some("display"), has_b.then_some("segoe_b")]);
    let proportional = family(&[Some("medium")]);
    let semibold = family(&[Some("semi"), has_sb.then_some("segoe_sb")]);
    fonts.families.insert(FontFamily::Proportional, proportional);
    fonts.families.insert(FontFamily::Name("semibold".into()), semibold);
    fonts.families.insert(FontFamily::Name("heavy".into()), display);
    fonts.families.insert(FontFamily::Name("icons".into()), icons);
    ctx.set_fonts(fonts);

    let still = !animations_wanted();
    // or Windows in its light theme would get egui's own look
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut(|s| {
        if still {
            s.animation_time = 0.;
        }
        s.text_styles.insert(TextStyle::Body, reg(14.0));
        s.text_styles.insert(TextStyle::Button, semi(14.0));
        s.text_styles.insert(TextStyle::Small, reg(12.0));
        s.text_styles.insert(TextStyle::Heading, heavy(20.0));
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size.y = CONTROL;
        s.spacing.slider_width = 160.0;
        // Solid, always-visible bars: the floating default hides them until hovered, so pages didn't look scrollable.
        s.spacing.scroll = egui::style::ScrollStyle {
            bar_width: 5.0,
            bar_inner_margin: 6.0,
            foreground_color: true,
            dormant_background_opacity: 0.0,
            dormant_handle_opacity: 0.8,
            active_handle_opacity: 0.9,
            interact_handle_opacity: 1.,
            ..egui::style::ScrollStyle::solid()
        };
        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.extreme_bg_color = FIELD;
        v.faint_bg_color = CARD;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = LIT;
        v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        v.window_rounding = Rounding::same(ROUND);
        v.window_stroke = Stroke::new(1.0_f32, BORDER);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.rounding = Rounding::same(INNER);
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        // the handles of the scroll bars, which can be on yellow too
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            w.fg_stroke = Stroke::new(2.0_f32, EVEN);
        }
        v.widgets.inactive.weak_bg_fill = CARD_HI;
        v.widgets.inactive.bg_fill = CARD_HI;
        v.widgets.hovered.weak_bg_fill = LIT;
        v.widgets.hovered.bg_fill = LIT;
        v.widgets.active.weak_bg_fill = ACCENT.linear_multiply(0.5);
    });
}

// ------------------------------------------------------------------ motion

/// Windows has a switch for this, under Accessibility.
pub fn animations_wanted() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::{Foundation::BOOL, UI::WindowsAndMessaging::*};
        let mut on = BOOL(1);
        let at = Some(&mut on as *mut BOOL as *mut _);
        return unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, at, Default::default()) }.is_err() || on.as_bool();
    }
    #[cfg(not(windows))]
    true
}

/// How long something may take: `secs`, or no time at all with animations turned off.
pub fn pace(ctx: &egui::Context, secs: f32) -> f32 {
    if ctx.style().animation_time > 0. { secs } else { 0. }
}

/// The time in seconds, for what goes on by itself. There's none with animations turned off, nor while another
/// window is in front.
pub fn clock(ctx: &egui::Context) -> Option<f64> {
    let (now, front) = ctx.input(|i| (i.time, i.focused));
    (front && pace(ctx, 1.) > 0.).then_some(now)
}

/// Paints again when so many seconds are over.
pub fn wake(ctx: &egui::Context, secs: f64) {
    // egui comes a frame early, and too early means painting over and over until it's time
    let early = ctx.input(|i| i.predicted_dt) as f64;
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(secs.max(0.) + early + 0.002));
}

/// The same time, for something that has so many pictures a second.
pub fn ticking(ctx: &egui::Context, rate: f64) -> Option<f64> {
    let now = clock(ctx)?;
    wake(ctx, ((now * rate).floor() + 1.) / rate - now);
    Some(now)
}

/// For how many seconds this has been in this place. Something else was there before, or nothing. It's for
/// what comes in with a bang, so with animations turned off that's long over.
pub fn age_of(ctx: &egui::Context, place: &str, what: impl std::hash::Hash) -> f32 {
    let (place, what, now) = (egui::Id::new(("age", place)), egui::Id::new(what), ctx.input(|i| i.time));
    let since = ctx.data_mut(|d| {
        let seen = d.get_temp_mut_or(place, (what, now));
        if seen.0 != what {
            *seen = (what, now);
        }
        seen.1
    });
    if pace(ctx, 1.) > 0. { (now - since) as f32 } else { f32::MAX }
}

/// How much of something is done that begins and ends then, quick at first.
pub fn done(age: f32, from: f32, to: f32) -> f32 {
    egui::emath::easing::cubic_out(((age - from) / (to - from)).clamp(0., 1.))
}

fn opened_id() -> egui::Id {
    egui::Id::new("page-opened")
}
/// A page was just opened.
pub fn open_page(ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(opened_id(), now));
}
/// How much of something is done that begins and ends so many seconds after the page opened, quick at first.
pub fn since_opened(ctx: &egui::Context, from: f32, to: f32) -> f32 {
    let since = ctx.data(|d| d.get_temp::<f64>(opened_id())).unwrap_or(f64::MIN);
    let age = (ctx.input(|i| i.time) - since) as f32;
    if pace(ctx, 1.) == 0. || age >= to {
        return 1.;
    }
    ctx.request_repaint();
    done(age, from, to)
}
/// For how many seconds this has been seen since the page opened, if it has: that takes half of it, or as much as
/// there's room for. It's for what somebody may have to scroll to.
pub fn seen_for(ui: &Ui, r: Rect) -> Option<f32> {
    let (id, now) = (ui.id().with("seen"), ui.input(|i| i.time));
    let (opened, seen) = ui.data(|d| (d.get_temp::<f64>(opened_id()).unwrap_or(f64::MIN), d.get_temp::<f64>(id)));
    let since = seen.filter(|at| *at >= opened).or_else(|| {
        let view = ui.clip_rect();
        let enough = view.intersect(r).height() >= r.height().min(view.height()) / 2.;
        enough.then(|| {
            ui.data_mut(|d| d.insert_temp(id, now));
            now
        })
    })?;
    Some(if pace(ui.ctx(), 1.) > 0. { (now - since) as f32 } else { f32::MAX })
}
/// 0 to 1 over the first `secs` of a page.
pub fn opening(ctx: &egui::Context, secs: f32) -> f32 {
    since_opened(ctx, 0., secs)
}

fn scrolled_id() -> egui::Id {
    egui::Id::new("page-scrolled")
}
/// How far down this frame's page is.
pub fn scrolled(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp(scrolled_id())).unwrap_or(0.)
}
pub fn set_scrolled(ctx: &egui::Context, by: f32) {
    ctx.data_mut(|d| d.insert_temp(scrolled_id(), by));
}

fn shone_id() -> egui::Id {
    egui::Id::new("page-shone")
}
/// Light behind all of the page, so it isn't cut off where something scrolls.
pub fn shine(ctx: &egui::Context, light: Shape) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<Shape>>(shone_id()).push(light));
}
pub fn shone(ctx: &egui::Context) -> Vec<Shape> {
    ctx.data_mut(|d| std::mem::take(d.get_temp_mut_or_default(shone_id())))
}

fn words_id() -> egui::Id {
    egui::Id::new("page-words")
}
/// Where this page's words begin, so the art behind it stays to the right of them.
pub fn words(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp(words_id())).unwrap_or(0.)
}
pub fn set_words(ctx: &egui::Context, x: f32) {
    ctx.data_mut(|d| d.insert_temp(words_id(), x));
}

/// Where the mark of the chosen one of a few belongs; it slides there. `left` counts from the control's own edge.
pub fn slide(ui: &Ui, id: egui::Id, left: f32, width: f32) -> (f32, f32) {
    let secs = pace(ui.ctx(), 0.16);
    let to = |key: &str, v: f32| ui.ctx().animate_value_with_time(id.with(key), v, secs);
    (to("left", left), to("width", width))
}

// ------------------------------------------------------------------ pieces

/// A coloured rounded label, painted at `pos` (left-centre). Returns its width.
pub fn paint_pill(ui: &Ui, pos: egui::Pos2, text: &str, font: FontId, bg: Color32, fg: Color32) -> f32 {
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let pad = vec2(galley.size().y * 0.38, galley.size().y * 0.08);
    let size = galley.size() + pad * 2.0;
    let rect = Rect::from_min_size(egui::pos2(pos.x, pos.y - size.y / 2.0), size);
    ui.painter().rect_filled(rect, 4., bg);
    ui.painter().galley(rect.min + pad, galley, fg);
    size.x
}

/// How far a label leans.
pub fn lean() -> Rot2 {
    Rot2::from_angle(-0.05)
}

/// The room around the words on a label, for each unit of their size.
const LABEL: Vec2 = vec2(1.3, 0.62);

/// A label's outline around `middle`, `size` big.
pub fn label_edge(middle: Pos2, size: Vec2, round: f32) -> Vec<Pos2> {
    let mut edge = vec![];
    rounded_rectangle(&mut edge, Rect::from_center_size(Pos2::ZERO, size), Rounding::same(round));
    edge.into_iter().map(|p| middle + lean() * p.to_vec2()).collect()
}

/// Words that lean, with their middle there.
pub fn leaning_text(ui: &Ui, middle: Pos2, text: &str, font: FontId, ink: Color32) -> Shape {
    let (size, text) = smooth(ui, text, font, ink);
    TextShape::new(middle - lean() * (size / 2.), text, ink).with_angle(lean().angle()).into()
}

/// Words and their size, for dark ones on something bright and ones that lean. egui thickens the edges of letters,
/// which makes those jagged: drawn at twice the size and shrunk, they come out smooth.
fn smooth(ui: &Ui, text: &str, font: FontId, ink: Color32) -> (Vec2, std::sync::Arc<egui::Galley>) {
    let text = ui.painter().layout_no_wrap(text.into(), FontId::new(font.size * 2., font.family), ink);
    let size = text.size() / 2.;
    let mut shape: Shape = TextShape::new(Pos2::ZERO, text, ink).into();
    shape.transform(egui::emath::TSTransform::from_scaling(0.5));
    let Shape::Text(t) = shape else { unreachable!() };
    (size, t.galley)
}

/// Smooth words with their middle there.
pub fn smooth_text(ui: &Ui, middle: Pos2, text: &str, font: FontId, ink: Color32) {
    let (size, text) = smooth(ui, text, font, ink);
    ui.painter().galley(ui.painter().round_pos_to_pixels(middle - size / 2.), text, ink);
}

/// A label, for the one thing a view is about.
pub fn label(ui: &mut Ui, text: &str, size: f32, fill: Color32, ink: Color32) -> Response {
    let words = ui.painter().layout_no_wrap(text.into(), heavy(size), ink).size();
    let flat = vec2(words.x + size * LABEL.x, size * (1. + LABEL.y));
    let (sin, cos) = lean().angle().abs().sin_cos();
    let (r, resp) = ui.allocate_exact_size(vec2(flat.x * cos + flat.y * sin, flat.y * cos + flat.x * sin).ceil(), Sense::hover());
    ui.painter().add(Shape::convex_polygon(label_edge(r.center(), flat, size * 0.3), fill, Stroke::NONE));
    ui.painter().add(leaning_text(ui, r.center(), text, heavy(size), ink));
    resp
}

/// The outline of a box: how round its corners are, from the top left one clockwise.
pub fn outline(r: Rect, round: [f32; 4]) -> Vec<Pos2> {
    crate::face::outline([r.left(), r.top(), r.right(), r.bottom()], round).into_iter().map(Pos2::from).collect()
}

/// The light behind the creature in this mood, as far as the edge of what it's on: brighter the better it is,
/// and it turns once there's lightning or fire. `back` is what it's on.
pub fn glow(ctx: &egui::Context, mood: f64, middle: Pos2, edge: &[Pos2], [back, light]: [Color32; 2]) -> Shape {
    let bright = crate::face::glow(mood);
    if bright == 0. {
        return Shape::Noop;
    }
    rays(middle, edge, back.lerp_to_gamma(light, bright), turning(ctx, mood))
}

/// How far its rays have turned, in rays. That takes ten seconds for one, which is when everything else that moves
/// starts over too.
pub fn turning(ctx: &egui::Context, mood: f64) -> f32 {
    if mood >= crate::face::AYE { ticking(ctx, 12.).map_or(0., |now| (now / 10.).fract() as f32) } else { 0. }
}

pub fn rays(middle: Pos2, edge: &[Pos2], light: Color32, turn: f32) -> Shape {
    let edge: Vec<[f32; 2]> = edge.iter().map(|p| (*p).into()).collect();
    let all = crate::face::rays(middle.into(), &edge, turn);
    Shape::Vec(all.into_iter().map(|ray| Shape::convex_polygon(ray.into_iter().map(Pos2::from).collect(), light, Stroke::NONE)).collect())
}

/// Light in rays from `middle`, which is gone this far away. `turn` is how far they've turned, in rays.
pub fn burst(middle: Pos2, reach: f32, light: Color32, turn: f32) -> Shape {
    const RAYS: u32 = 15;
    const FADES: [(f32, f32); 5] = [(0., 1.), (0.12, 0.8), (0.3, 0.42), (0.6, 0.13), (1., 0.)];
    let mut mesh = egui::Mesh::default();
    for i in 0..RAYS {
        let first = mesh.vertices.len() as u32;
        for (far, part) in FADES {
            let [r, g, b, _] = light.to_array().map(|c| (c as f32 * part) as u8);
            for side in [0.05, 0.55] {
                // without any solidity it's added to what's there
                let way = Vec2::angled((i as f32 + side + turn) / RAYS as f32 * std::f32::consts::TAU);
                mesh.colored_vertex(middle + way * reach * far, Color32::from_rgba_premultiplied(r, g, b, 0));
            }
        }
        for k in (first..).step_by(2).take(FADES.len() - 1) {
            mesh.add_triangle(k, k + 1, k + 2);
            mesh.add_triangle(k + 1, k + 2, k + 3);
        }
    }
    Shape::mesh(mesh)
}

/// A tier as it would be on a high-score list: a heavy letter, made of something better the higher it is.
pub fn rank(ui: &Ui, middle: Pos2, tier: Tier, size: f32) {
    if size * ui.ctx().pixels_per_point() < crate::art::LEAST {
        return small_rank(ui, middle, tier, size);
    }
    if ui.is_rect_visible(Rect::from_center_size(middle, Vec2::splat(size * 1.6))) {
        ui.painter().add(super::art::rank(ui.ctx(), middle, tier, size));
    }
}

/// Too small to see what it's made of, it's only a letter with a hard edge under it.
fn small_rank(ui: &Ui, middle: Pos2, tier: Tier, size: f32) {
    solid(ui, middle, tier.label(), size, [tier.top_rgb(), tier.rgb(), tier.edge_rgb()].map(rgb));
}

/// Something heavy with a hard edge under it. It goes from one color at the top to another at its foot, and the
/// last is the edge's.
pub fn solid(ui: &Ui, middle: Pos2, text: &str, size: f32, [top, foot, under]: [Color32; 3]) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), heavy(size), Color32::PLACEHOLDER);
    job.sections[0].format.extra_letter_spacing = -size * 0.05;
    let letter = ui.fonts(|f| f.layout_job(job));
    let lit = if top == foot { letter.clone() } else { blended(&letter, top, foot) };
    let deep = (size * 0.085).max(1.5);
    let start = middle - letter.size() / 2. - vec2(0., deep / 2.);
    let at = |down: f32, by: Vec2, ink: Color32| Shape::from(TextShape::new(start + by + vec2(0., down), letter.clone(), ink));
    let mut all = vec![];
    // on top of a picture it needs an outline
    let line = (size * 0.05).max(1.);
    for i in 0..8 {
        let way = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4) * line;
        all.extend([at(0., way, INK), at(deep, way, INK)]);
    }
    let steps = (deep * ui.ctx().pixels_per_point()).ceil().max(1.);
    all.extend((1..=steps as usize).rev().map(|i| at(deep * i as f32 / steps, Vec2::ZERO, under)));
    all.push(TextShape::new(start, lit, foot).into());
    ui.painter().add(Shape::Vec(all));
}

/// The same text, going from one colour at the top of its letters to another at the bottom.
fn blended(text: &egui::Galley, top: Color32, bottom: Color32) -> std::sync::Arc<egui::Galley> {
    let (mut text, ink) = (text.clone(), text.mesh_bounds);
    for v in text.rows.iter_mut().flat_map(|row| &mut row.visuals.mesh.vertices) {
        v.color = top.lerp_to_gamma(bottom, ((v.pos.y - ink.top()) / ink.height().max(1.)).clamp(0., 1.));
    }
    text.into()
}

/// How wide a tier's letter is beside words of this size.
fn rank_width(ui: &Ui, tier: Tier, size: f32) -> f32 {
    ui.painter().layout_no_wrap(tier.label().into(), heavy(size * 1.3), TEXT).size().x + size * 0.3
}

/// The letter of a tier in a line of words this big, from `pos` (left-centre). Returns its width.
pub fn tier_at(ui: &Ui, pos: egui::Pos2, tier: Tier, size: f32) -> f32 {
    let w = rank_width(ui, tier, size);
    rank(ui, pos2(pos.x + w / 2., pos.y), tier, size * 1.3);
    w
}

/// The letter with its right edge there. Returns where it starts.
pub fn tier_until(ui: &Ui, pos: Pos2, tier: Tier, size: f32) -> f32 {
    tier_landing(ui, pos, tier, size, 1.)
}

/// The same, on its way down. `landed` goes from 0 to 1.
pub fn tier_landing(ui: &Ui, pos: Pos2, tier: Tier, size: f32, landed: f32) -> f32 {
    let w = ui.painter().layout_no_wrap(tier.label().into(), heavy(size), TEXT).size().x;
    let middle = pos2(pos.x - w / 2., pos.y);
    if landed < 1. {
        ui.painter().add(super::art::landing(super::art::rank(ui.ctx(), middle, tier, size), middle, landed));
    } else {
        rank(ui, middle, tier, size);
    }
    pos.x - w
}

/// The letter of a champion with its right edge there, or a question mark. Returns where it starts.
pub fn champ_until(ui: &Ui, pos: Pos2, rating: &ChampRating, size: f32) -> f32 {
    match rating.tier() {
        Some(tier) => tier_until(ui, pos, tier, size),
        None => text_at(ui, pos, Align2::RIGHT_CENTER, UNSURE, heavy(size), FAINT).left(),
    }
}

/// The same from its left edge, beside words of this size. Returns its width.
pub fn champ_at(ui: &Ui, pos: Pos2, rating: &ChampRating, size: f32) -> f32 {
    match rating.tier() {
        Some(tier) => tier_at(ui, pos, tier, size),
        None => text_at(ui, pos, Align2::LEFT_CENTER, UNSURE, heavy(size * 1.3), FAINT).width(),
    }
}

/// Instead of a letter, and what it means.
pub const UNSURE: &str = "?";
pub const TOO_FEW: &str = "Too few games on this patch for a letter";

/// The letter of what a page is about, which shines the more the better that is. `landed` goes from 0 to 1.
pub fn emblem(ui: &Ui, middle: Pos2, tier: Tier, size: f32, landed: f32) {
    let mood = crate::face::mood(tier, 0.5);
    let light = rgb(tier.edge_rgb()).gamma_multiply(crate::face::glow(mood) * 0.5);
    shine(ui.ctx(), burst(middle, size * 2.6, light, turning(ui.ctx(), mood)));
    ui.painter().add(super::art::landing(super::art::rank(ui.ctx(), middle, tier, size), middle, landed));
}

/// `tier_at` as a layout widget.
pub fn tier_letter(ui: &mut Ui, tier: Tier, size: f32) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(rank_width(ui, tier, size), size * 1.5), Sense::hover());
    tier_at(ui, r.left_center(), tier, size);
    resp
}

pub fn paint_icon(ui: &Ui, rect: Rect, tex: Option<egui::TextureId>, rounding: f32) {
    match tex {
        Some(id) => {
            egui::Image::new(egui::load::SizedTexture::new(id, rect.size())).rounding(rounding).paint_at(ui, rect);
        }
        None => {
            ui.painter().rect_filled(rect, Rounding::same(rounding), CARD_HI);
        }
    }
}

pub fn icon(ui: &mut Ui, tex: Option<egui::TextureId>, size: f32, rounding: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_icon(ui, rect, tex, rounding);
    resp
}

/// A heading inside a page.
pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(20.0);
    ui.label(RichText::new(title).font(heavy(20.0)).color(TEXT));
    ui.add_space(2.0);
}

/// A heading with something at the right-hand end of the same line.
pub fn section_with(ui: &mut Ui, title: &str, right: impl FnOnce(&mut Ui)) {
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(heavy(20.0)).color(TEXT));
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
    ui.add_space(2.0);
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::none()
        .fill(CARD)
        .rounding(ROUND)
        .inner_margin(egui::Margin::same(14.0))
        .show(ui, add)
        .inner
}

pub fn pct(wr: f64) -> String {
    if wr.is_finite() {
        format!("{:.1}%", wr * 100.0)
    } else {
        "–".into()
    }
}

pub fn delta_text(d: f64) -> (String, Color32) {
    let s = format!("{}{:.1}%", if d >= 0.0 { "+" } else { "−" }, d.abs() * 100.0);
    let c = if d > 0.005 {
        GOOD
    } else if d < -0.005 {
        BAD
    } else {
        DIM
    };
    (s, c)
}

pub fn text_at(ui: &Ui, pos: egui::Pos2, align: Align2, text: &str, font: FontId, color: Color32) -> Rect {
    ui.painter().text(pos, align, text, font, color)
}

/// A small labelled chip (hoverable).
pub fn chip(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), semi(12.5), fg);
    let pad = vec2(8.0, 3.5);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + pad * 2.0, Sense::hover());
    ui.painter().rect_filled(rect, 4., bg);
    ui.painter().galley(rect.min + pad, galley, fg);
    resp
}

/// Win-rate colour by how far it is from a baseline (the champion's average):
/// strong green / green / neutral / orange / red.
pub fn wr_color(delta: f64) -> Color32 {
    if !delta.is_finite() {
        DIM
    } else if delta >= 0.025 {
        GOOD
    } else if delta >= 0.008 {
        Color32::from_rgb(0x9c, 0xe8, 0xb4)
    } else if delta > -0.008 {
        TEXT
    } else if delta > -0.025 {
        WARN
    } else {
        BAD
    }
}

/// Runs something that scrolls with its bar at the window's edge, in the page's own margin, so what's on
/// the page keeps its width whether there's a bar or not. What scrolls starts with `inside`, which puts
/// everything back to how it was.
pub fn at_the_edge<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui, &dyn Fn(&mut Ui)) -> R) -> R {
    let (r, before) = (ui.available_rect_before_wrap(), ui.style().clone());
    let beside = ui.clip_rect().right() - r.right();
    if !(8.0..=MARGIN + 1.).contains(&beside) {
        return add(ui, &|_| {});
    }
    let mut wide = ui.new_child(UiBuilder::new().max_rect(r.with_max_x(r.right() + beside)));
    let bar = &mut wide.spacing_mut().scroll;
    (bar.bar_inner_margin, bar.bar_outer_margin) = (beside - bar.bar_width, 0.);
    // only the handle shows: what it runs in would be a dark line down the yellow on Home
    wide.visuals_mut().extreme_bg_color = Color32::TRANSPARENT;
    let out = add(&mut wide, &|ui| {
        ui.set_style(before.clone());
        ui.set_max_width(r.width());
    });
    ui.allocate_rect(r, Sense::hover());
    out
}

/// A full-width vertical page scroller. The bar sits at the window's edge, and a fade at the bottom
/// shows when there's more below.
pub fn page_scroll(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    let out = at_the_edge(ui, |ui, inside| {
        egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
            inside(ui);
            add(ui);
            ui.add_space(22.);
        })
    });
    set_scrolled(ui.ctx(), out.state.offset.y);
    let r = out.inner_rect;
    let hidden = out.content_size.y - out.state.offset.y - r.height();
    if hidden > 1.0 {
        let fade =
            Rect::from_min_max(egui::pos2(r.left(), r.bottom() - 48.0_f32.min(hidden.max(16.0))), r.right_bottom());
        let mut mesh = egui::Mesh::default();
        let clear = Color32::from_rgba_premultiplied(0, 0, 0, 0);
        mesh.colored_vertex(fade.left_top(), clear);
        mesh.colored_vertex(fade.right_top(), clear);
        mesh.colored_vertex(fade.right_bottom(), BG);
        mesh.colored_vertex(fade.left_bottom(), BG);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        ui.painter().add(egui::Shape::mesh(mesh));
    }
}

pub fn heavy(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("heavy".into()))
}
pub fn symbol(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

/// How far a page stays from the window's sides.
const MARGIN: f32 = 26.;

/// What's left of the window beside any side panels. See-through, for the art behind it.
pub fn page(ctx: &egui::Context, add: impl FnOnce(&mut Ui)) {
    // down to the window's edge: what's there scrolls or ends sooner
    let margin = egui::Margin { left: MARGIN, right: MARGIN, top: 20., bottom: 0. };
    egui::CentralPanel::default().frame(egui::Frame::none().inner_margin(margin)).show(ctx, |ui| {
        set_words(ctx, ui.max_rect().left());
        ui.set_opacity(opening(ctx, 0.16));
        add(ui)
    });
}

/// A soft dark glow for words that may lie on bright art. Can't be seen anywhere else.
pub fn shade(r: Rect) -> Shape {
    let glow = egui::Shadow { offset: vec2(0., 0.), blur: 22., spread: 5., color: BG.gamma_multiply(0.62) };
    glow.as_shape(r, ROUND).into()
}

/// The name of a page.
pub fn title(ui: &mut Ui, text: &str) -> Response {
    ui.label(RichText::new(text).font(heavy(30.)).color(TEXT))
}

/// Numbers side by side, each with what it is underneath: value, its colour, what it is, and more on hover.
pub fn figures(ui: &mut Ui, list: &[(String, Color32, String, String)]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(30., 10.);
        for (value, ink, what, more) in list {
            let value = ui.painter().layout_no_wrap(value.clone(), heavy(26.), *ink);
            let what = ui.painter().layout_no_wrap(what.clone(), reg(13.), DIM);
            let (r, resp) = ui.allocate_exact_size(vec2(value.size().x.max(what.size().x), 50.), Sense::hover());
            ui.painter().add(shade(r));
            ui.painter().galley(r.min, value, *ink);
            ui.painter().galley(pos2(r.left(), r.bottom() - what.size().y), what, DIM);
            if !more.is_empty() {
                resp.on_hover_text(more);
            }
        }
    });
}

/// A key as it looks on a keyboard. Returns its width.
pub fn paint_key(ui: &Ui, pos: Pos2, text: &str, size: f32) -> f32 {
    let galley = ui.painter().layout_no_wrap(text.to_string(), semi(size), TEXT);
    let r = Rect::from_min_size(pos2(pos.x, pos.y - size * 0.95), vec2((galley.size().x + size).max(size * 1.9), size * 1.9));
    ui.painter().rect_filled(r.translate(vec2(0., 2.5)), 5., KEY_EDGE);
    ui.painter().rect_filled(r, 5., KEY);
    ui.painter().galley(r.center() - galley.size() / 2., galley, TEXT);
    r.width()
}

/// Grey shapes where something is about to be: rows of `height`, the last one shorter.
pub fn skeleton(ui: &mut Ui, rows: usize, height: f32) {
    // breathing slowly enough to redraw a few times a second only
    let t = if pace(ui.ctx(), 1.) > 0. {
        wake(ui.ctx(), 0.05);
        (ui.input(|i| i.time) * 2.6).sin() as f32 * 0.5 + 0.5
    } else {
        0.5
    };
    let ink = PANEL.lerp_to_gamma(CARD_HI, 0.15 + 0.35 * t);
    for i in 0..rows {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let r = if i + 1 == rows && rows > 1 { r.with_max_x(r.left() + r.width() * 0.62) } else { r };
        ui.painter().rect_filled(r, INNER, ink);
    }
}

/// Nothing to show, and what to do about it. The creature is asleep, or in this `mood` about it.
pub fn empty_state(ui: &mut Ui, mood: Option<f64>, title: &str, detail: &str) {
    ui.add_space(44.);
    ui.vertical_centered(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(112., 112.), Sense::hover());
        let face = Face { mood: mood.unwrap_or(0.5), gaze: [0., 0.6], asleep: mood.is_none() };
        ui.painter().add(burst(r.center(), 330., LIT.gamma_multiply(0.45), 0.));
        ui.painter().add(super::art::creature(ui.ctx(), "empty", r, face));
        ui.add_space(6.);
        ui.label(RichText::new(title).font(heavy(24.)).color(TEXT));
        ui.colored_label(DIM, detail);
    });
}

/// A compact page heading that keeps the data refresh action in view.
pub fn data_heading(ui: &mut Ui, title: &str, status: &str) -> bool {
    ui.horizontal(|ui| {
        self::title(ui, title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let refresh = button(ui, "Refresh").clicked();
            ui.add(egui::Label::new(egui::RichText::new(status).font(reg(13.)).color(DIM)).truncate()).on_hover_text(status);
            refresh
        }).inner
    }).inner
}

/// The size up to `size` that heavy words fit in this much room with.
pub fn size_for(ui: &Ui, text: &str, size: f32, room: f32) -> f32 {
    size * (room / ui.painter().layout_no_wrap(text.into(), heavy(size), TEXT).size().x).min(1.)
}

pub fn clipped_text(ui: &Ui, pos: egui::Pos2, text: &str, font: FontId, color: Color32, width: f32) -> Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping { max_width: width.max(1.), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let galley = ui.fonts(|f| f.layout_job(job));
    let rect = Rect::from_min_size(pos, galley.size());
    ui.painter().galley(pos, galley, color);
    rect
}

// ------------------------------------------------------------------ layout

/// Columns with the given weights. Unlike `Ui::columns`, text isn't stretched to both edges.
pub fn split<R>(ui: &mut Ui, gap: f32, weights: &[f32], add: impl FnOnce(&mut [Ui]) -> R) -> R {
    let total: f32 = weights.iter().sum();
    let room = ui.available_width();
    let space = (room - gap * (weights.len() as f32 - 1.)).max(0.);
    let top = ui.cursor().min;
    let bottom = ui.max_rect().bottom();
    let mut x = top.x;
    let mut cols: Vec<Ui> = weights
        .iter()
        .enumerate()
        .map(|(i, weight)| {
            let w = space * weight / total;
            let rect = Rect::from_min_max(pos2(x, top.y), pos2(x + w, bottom));
            x += w + gap;
            let mut col = ui.new_child(UiBuilder::new().id_salt(("split", i)).max_rect(rect).layout(Layout::top_down(Align::Min)));
            col.set_width(w);
            col
        })
        .collect();
    let out = add(&mut cols);
    let h = cols.iter().map(|c| c.min_size().y).fold(0., f32::max);
    ui.advance_cursor_after_rect(Rect::from_min_size(top, vec2(room, h)));
    out
}

pub fn halves<R>(ui: &mut Ui, add: impl FnOnce(&mut [Ui]) -> R) -> R {
    split(ui, 16., &[1., 1.], add)
}

// ------------------------------------------------------------------ controls

/// A text box with a search icon, and a clear button once something is typed.
pub fn search_box(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let (r, _) = ui.allocate_exact_size(vec2(width, CONTROL), Sense::hover());
    let id = ui.id().with(("search", hint));
    let clear = Rect::from_min_max(pos2(r.right() - 28., r.top()), r.right_bottom());
    let edit = Rect::from_min_max(pos2(r.left() + 32., r.top()), pos2(clear.left(), r.bottom()));
    let resp = text_in(ui, r, edit, id, text, hint, usize::MAX);
    let ink = if resp.has_focus() { ACCENT } else { FAINT };
    text_at(ui, pos2(r.left() + 17., r.center().y), Align2::CENTER_CENTER, "\u{e721}", symbol(13.), ink);
    if !text.is_empty() {
        let x = ui.interact(clear, id.with("clear"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        text_at(ui, clear.center(), Align2::CENTER_CENTER, "\u{e711}", symbol(11.), if x.hovered() { TEXT } else { FAINT });
        if x.on_hover_text("Clear").clicked() {
            text.clear();
        }
    }
    resp
}

/// A plain text box, as tall as the other controls.
pub fn field(ui: &mut Ui, id: &str, text: &mut String, hint: &str, width: f32, limit: usize) -> Response {
    let (r, _) = ui.allocate_exact_size(vec2(width, CONTROL), Sense::hover());
    let id = ui.id().with(("field", id));
    text_in(ui, r, r.shrink2(vec2(11., 0.)), id, text, hint, limit)
}

fn text_in(ui: &mut Ui, frame: Rect, edit: Rect, id: egui::Id, text: &mut String, hint: &str, limit: usize) -> Response {
    let focused = ui.memory(|m| m.has_focus(id));
    ui.painter().rect(frame, INNER, FIELD, Stroke::new(1.0_f32, if focused { ACCENT } else { BORDER }));
    // a child of its own, so the row carries on after the frame and not after the text
    let mut inner = ui.new_child(UiBuilder::new().max_rect(edit).layout(Layout::left_to_right(Align::Center)));
    inner.add(
        egui::TextEdit::singleline(text)
            .id(id)
            .frame(false)
            .margin(egui::Margin::ZERO)
            .char_limit(limit)
            .hint_text(RichText::new(hint).color(FAINT))
            .desired_width(edit.width()),
    )
}

/// One choice out of a few, in a single control. Returns true when it changed.
pub fn segmented<T: PartialEq + Clone>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let font = semi(13.5);
    let widths: Vec<f32> =
        options.iter().map(|(_, l)| ui.painter().layout_no_wrap(l.to_string(), font.clone(), TEXT).size().x + 24.).collect();
    let (r, _) = ui.allocate_exact_size(vec2(widths.iter().sum::<f32>() + 6., CONTROL), Sense::hover());
    ui.painter().rect_filled(r, INNER, FIELD);
    if let Some(at) = options.iter().position(|o| o.0 == *value) {
        let id = ui.id().with(("segments", options[0].1, options.len()));
        let (left, w) = slide(ui, id, widths[..at].iter().sum(), widths[at]);
        ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(3. + left, 3.), vec2(w, r.height() - 6.)), 4., ACCENT);
    }
    let mut x = r.left() + 3.;
    let mut changed = false;
    for (i, ((option, label), w)) in options.iter().zip(widths).enumerate() {
        let cell = Rect::from_min_size(pos2(x, r.top() + 3.), vec2(w, r.height() - 6.));
        x += w;
        let resp = ui.interact(cell, ui.id().with(("segment", *label, i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = *value == *option;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, *label));
        if resp.has_focus() {
            ui.painter().rect_stroke(cell, 4., Stroke::new(1.0_f32, if on { TEXT } else { ACCENT }));
        }
        let ink = if on { INK } else if resp.hovered() { TEXT } else { DIM };
        text_at(ui, cell.center(), Align2::CENTER_CENTER, label, font.clone(), ink);
        if resp.clicked() && !on {
            *value = option.clone();
            changed = true;
        }
    }
    changed
}

/// A button that opens a list. `add` fills the list; a click inside closes it.
pub fn dropdown(ui: &mut Ui, id: &str, label: &str, width: f32, add: impl FnOnce(&mut Ui)) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(width, CONTROL), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let popup = ui.id().with((id, "list"));
    let open = ui.memory(|m| m.is_popup_open(popup));
    let line = if open || resp.has_focus() { Stroke::new(1.0_f32, ACCENT) } else { Stroke::NONE };
    let top = face_of(r, open || resp.is_pointer_button_down_on());
    ui.painter().rect_filled(r.with_min_y(top.center().y), INNER, KEY_EDGE);
    ui.painter().rect(top, INNER, if resp.hovered() { KEY_LIT } else { KEY }, line);
    clipped_text(ui, pos2(top.left() + 12., top.center().y - 9.), label, semi(13.5), TEXT, width - 40.);
    text_at(ui, pos2(top.right() - 15., top.center().y), Align2::CENTER_CENTER, "\u{e70d}", symbol(10.), DIM);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, label));
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    egui::popup::popup_below_widget(ui, popup, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_min_width(width - 14.);
        egui::ScrollArea::vertical().max_height(320.).show(ui, add);
    });
    resp
}

/// How far a button stands out, which is how much of its edge shows under it.
pub const DEEP: f32 = 3.;

/// Where the face of a button is: it goes down when it's pressed.
fn face_of(r: Rect, pressed: bool) -> Rect {
    Rect::from_min_size(r.min + vec2(0., if pressed { DEEP - 1. } else { 0. }), r.size() - vec2(0., DEEP))
}

fn key(ui: &mut Ui, label: &str, font: FontId, [ink, face, lit, edge]: [Color32; 4]) -> Response {
    let text = ui.painter().layout_no_wrap(label.into(), font, ink);
    let (r, resp) = ui.allocate_exact_size(vec2(text.size().x + 26., CONTROL), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    let top = face_of(r, resp.is_pointer_button_down_on());
    let line = if resp.has_focus() { Stroke::new(1.0_f32, if face == ACCENT { TEXT } else { ACCENT }) } else { Stroke::NONE };
    ui.painter().rect_filled(r.with_min_y(top.center().y), INNER, edge);
    ui.painter().rect(top, INNER, if resp.hovered() { lit } else { face }, line);
    ui.painter().galley(top.center() - text.size() / 2., text, ink);
    resp
}

/// A button is like a key on a keyboard.
pub fn button(ui: &mut Ui, label: impl AsRef<str>) -> Response {
    key(ui, label.as_ref(), semi(14.), [TEXT, KEY, KEY_LIT, KEY_EDGE])
}

/// One that can't always be used.
pub fn button_if(ui: &mut Ui, can: bool, label: impl AsRef<str>) -> Response {
    ui.add_enabled_ui(can, |ui| button(ui, label)).inner
}

/// One that stays down.
pub fn switch(ui: &mut Ui, on: bool, label: &str) -> Response {
    if on { key(ui, label, semi(14.), [INK, ACCENT, GOLD, FUR]) } else { button(ui, label) }
}

/// The main action of a page. At most one per view.
pub fn primary(ui: &mut Ui, label: &str) -> Response {
    if ui.is_enabled() { key(ui, label, heavy(14.5), [INK, ACCENT, GOLD, FUR]) } else { button(ui, label) }
}

/// A text-only action.
pub fn link(ui: &mut Ui, label: &str) -> Response {
    let resp = ui.add(egui::Label::new(RichText::new(label).font(semi(13.5)).color(ACCENT)).selectable(false).sense(Sense::click()));
    if resp.hovered() {
        ui.painter().hline(resp.rect.x_range(), resp.rect.bottom(), Stroke::new(1.0_f32, ACCENT));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ------------------------------------------------------------------ augment cards

/// The outline of an in-game augment card: a rectangle with its corners cut.
pub fn cut_corners(r: Rect, cut: f32) -> Vec<Pos2> {
    vec![
        pos2(r.left() + cut, r.top()),
        pos2(r.right() - cut, r.top()),
        pos2(r.right(), r.top() + cut),
        pos2(r.right(), r.bottom() - cut),
        pos2(r.right() - cut, r.bottom()),
        pos2(r.left() + cut, r.bottom()),
        pos2(r.left(), r.bottom() - cut),
        pos2(r.left(), r.top() + cut),
    ]
}

/// A card frame in its rarity's colour; prismatic shifts across the frame as it does in game.
pub fn card_frame(ui: &Ui, r: Rect, cut: f32, rarity: Option<usize>, fill: Color32, width: f32) {
    let (back, edge) = frame_shapes(r, cut, rarity, fill, width);
    ui.painter().add(back);
    ui.painter().add(edge);
}

pub fn frame_shapes(r: Rect, cut: f32, rarity: Option<usize>, fill: Color32, width: f32) -> (Shape, Shape) {
    let points = cut_corners(r, cut);
    let stroke = match rarity {
        Some(0) => PathStroke::new_uv(width, |rect: Rect, p: Pos2| {
            let t = ((p.x - rect.left()) / rect.width().max(1.) + (p.y - rect.top()) / rect.height().max(1.)) / 2.;
            let stops = [[255., 143., 208.], [190., 150., 255.], [112., 214., 255.]];
            let (a, b, t) = if t < 0.5 { (stops[0], stops[1], t * 2.) } else { (stops[1], stops[2], t * 2. - 1.) };
            let mix = |i: usize| egui::lerp(a[i]..=b[i], t.clamp(0., 1.)) as u8;
            Color32::from_rgb(mix(0), mix(1), mix(2))
        }),
        Some(i) => PathStroke::new(width, rgb(RARITIES[i.min(2)].2)),
        None => PathStroke::new(width, BORDER),
    };
    (Shape::convex_polygon(points.clone(), fill, Stroke::NONE), Shape::closed_line(points, stroke))
}

/// An augment's icon in its small card frame.
pub fn aug_token(ui: &Ui, r: Rect, tex: Option<egui::TextureId>, rarity: Option<usize>) {
    let line = (r.width() * 0.045).clamp(1.5, 3.);
    card_frame(ui, r.shrink(line / 2.), r.width() * 0.18, rarity, FIELD, line);
    if let Some(id) = tex {
        egui::Image::new(egui::load::SizedTexture::new(id, r.size() * 0.76)).paint_at(ui, r.shrink(r.width() * 0.12));
    }
}

/// How clearly the samples separate two cards: 1-3 bars.
pub fn confidence(ui: &Ui, right_bottom: Pos2, sure: u8, ink: Color32) {
    for i in 0..3u8 {
        let h = 7. + 5. * i as f32;
        let r = Rect::from_min_size(pos2(right_bottom.x - 24. + 9. * i as f32, right_bottom.y - h), vec2(6., h));
        ui.painter().rect_filled(r, 1., if i < sure { ink } else { ink.gamma_multiply(0.3) });
    }
}

pub fn progress_bar(ui: &Ui, r: Rect, frac: f64, color: Color32) {
    let round = Rounding::same(2.);
    ui.painter().rect_filled(r, round, FIELD);
    let grown = opening(ui.ctx(), 0.4);
    let fill = Rect::from_min_size(r.min, vec2(r.width() * frac.clamp(0., 1.) as f32 * grown, r.height()));
    if fill.width() > 0.5 {
        ui.painter().rect_filled(fill, round, color);
    }
}

/// A short message at the bottom of the window. `age` in seconds; it fades out after four.
pub fn toast(ctx: &egui::Context, text: &str, age: f32) {
    let fade = (1. - (age - 3.6) / 0.4).clamp(0., 1.);
    egui::Area::new("toast".into()).order(egui::Order::Foreground).anchor(Align2::CENTER_BOTTOM, vec2(0., -26.)).interactable(false).show(ctx, |ui| {
        ui.set_opacity(fade);
        // with an edge under it, like the yellow buttons
        let under = ui.painter().add(Shape::Noop);
        let all = egui::Frame::none().fill(ACCENT).rounding(INNER).inner_margin(egui::Margin::symmetric(16., 10.)).show(ui, |ui| {
            ui.set_max_width(560.);
            ui.label(RichText::new(text).font(semi(14.5)).color(INK));
        });
        ui.painter().set(under, Shape::rect_filled(all.response.rect.translate(vec2(0., DEEP)), INNER, FUR));
    });
}

// ------------------------------------------------------------------ driving the UI in tests

#[cfg(test)]
fn frame(ctx: &egui::Context, size: Vec2, events: Vec<egui::Event>, draw: &mut impl FnMut(&egui::Context)) -> Vec<(String, Rect)> {
    fn walk(shape: &Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), events, ..Default::default() };
    let mut out = vec![];
    ctx.run(input, |ctx| draw(ctx)).shapes.iter().for_each(|s| walk(&s.shape, &mut out));
    out
}

/// It's always dark, also when Windows isn't.
#[test]
fn windows_theme_changes_nothing() {
    let ctx = egui::Context::default();
    setup(&ctx);
    let light = egui::RawInput { system_theme: Some(egui::Theme::Light), ..Default::default() };
    let _ = ctx.run(light, |ctx| assert_eq!(ctx.style().visuals.override_text_color, Some(TEXT)));
}

/// Moves the pointer onto the first painted text that reads exactly `text` (tooltips paint last).
#[cfg(test)]
pub fn hover_text(ctx: &egui::Context, size: Vec2, text: &str, mut draw: impl FnMut(&egui::Context)) -> Pos2 {
    frame(ctx, size, vec![], &mut draw);
    let painted = frame(ctx, size, vec![], &mut draw);
    let at = painted.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text:?} isn't on screen: {painted:?}")).1.center();
    frame(ctx, size, vec![egui::Event::PointerMoved(at)], &mut draw);
    at
}

#[cfg(test)]
pub fn click_text(ctx: &egui::Context, size: Vec2, text: &str, mut draw: impl FnMut(&egui::Context)) {
    let pos = hover_text(ctx, size, text, &mut draw);
    for pressed in [true, false] {
        let button = egui::PointerButton::Primary;
        frame(ctx, size, vec![egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE }], &mut draw);
    }
}
