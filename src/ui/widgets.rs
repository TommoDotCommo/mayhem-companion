//! Look and feel + the shared controls of the companion window.
//!
//! Colour carries one meaning each: ACCENT = clickable or selected, GOOD/BAD = better or worse,
//! tier and rarity colours only on tiers and rarities. Pink is the logo and S+.
//! Augments always sit in the game's cut-corner card frame; nothing else has cut corners.

use crate::model::{Tier, RARITIES};
use egui::{
    epaint::PathStroke, pos2, vec2, Align, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Layout, Pos2, Rect,
    Response, RichText, Rounding, Sense, Shape, Stroke, TextStyle, Ui, UiBuilder, Vec2,
};

pub const BG: Color32 = Color32::from_rgb(0x09, 0x0d, 0x19);
pub const PANEL: Color32 = Color32::from_rgb(0x0e, 0x14, 0x24);
pub const CARD: Color32 = Color32::from_rgb(0x13, 0x1b, 0x2e);
pub const CARD_HI: Color32 = Color32::from_rgb(0x22, 0x2e, 0x49);
pub const BORDER: Color32 = Color32::from_rgb(0x26, 0x30, 0x4a);
pub const TEXT: Color32 = Color32::from_rgb(0xf4, 0xf6, 0xff);
pub const DIM: Color32 = Color32::from_rgb(0xaf, 0xbd, 0xd7);
pub const FAINT: Color32 = Color32::from_rgb(0x86, 0x96, 0xb7);
pub const ACCENT: Color32 = Color32::from_rgb(0x5e, 0xe7, 0xfb);
pub const GOOD: Color32 = Color32::from_rgb(0x54, 0xe8, 0xb6);
pub const BAD: Color32 = Color32::from_rgb(0xff, 0x80, 0x94);
pub const WARN: Color32 = Color32::from_rgb(0xfb, 0x92, 0x3c);
/// Sunken: text fields, tracks and segmented controls.
pub const FIELD: Color32 = Color32::from_rgb(0x06, 0x09, 0x13);
/// Every control on a toolbar is this tall, so rows line up.
pub const CONTROL: f32 = 32.0;

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn reg(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Segoe UI from Windows (falls back to egui's built-in fonts) + a dark theme.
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
    // Chakra Petch (OFL, assets/fonts): its clipped corners match the cards.
    fonts.font_data.insert("display".into(), FontData::from_static(include_bytes!("../../assets/fonts/ChakraPetch-Bold.ttf")));
    let base = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let family = |first: Option<&str>| {
        let mut v: Vec<String> = first.into_iter().map(String::from).collect();
        if has_reg {
            v.push("segoe".into());
        }
        if has_sym {
            v.push("segoe_sym".into());
        }
        v.extend(base.iter().cloned());
        v
    };
    let icons = family(has_icons.then_some("fluent"));
    let display = family(Some("display"));
    let proportional = family(None);
    let semibold = family(has_sb.then_some("segoe_sb"));
    let boldf = family(has_b.then_some("segoe_b"));
    fonts.families.insert(FontFamily::Proportional, proportional);
    fonts.families.insert(FontFamily::Name("semibold".into()), semibold);
    fonts.families.insert(FontFamily::Name("bold".into()), boldf);
    fonts.families.insert(FontFamily::Name("heavy".into()), display);
    fonts.families.insert(FontFamily::Name("icons".into()), icons);
    ctx.set_fonts(fonts);

    ctx.style_mut(|s| {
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
            dormant_handle_opacity: 0.3,
            active_handle_opacity: 0.5,
            interact_handle_opacity: 0.75,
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
        v.selection.bg_fill = Color32::from_rgb(44, 65, 101);
        v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        v.window_rounding = Rounding::same(10.0);
        v.window_stroke = Stroke::new(1.0_f32, BORDER);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.rounding = Rounding::same(6.0);
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        v.widgets.active.fg_stroke = Stroke::new(2.0_f32, ACCENT);
        v.widgets.inactive.weak_bg_fill = CARD_HI;
        v.widgets.inactive.bg_fill = CARD_HI;
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x30, 0x42, 0x66);
        v.widgets.hovered.bg_fill = Color32::from_rgb(0x30, 0x42, 0x66);
        v.widgets.active.weak_bg_fill = ACCENT.linear_multiply(0.5);
    });
}

/// A coloured rounded label, painted at `pos` (left-centre). Returns its width.
pub fn paint_pill(ui: &Ui, pos: egui::Pos2, text: &str, font: FontId, bg: Color32, fg: Color32) -> f32 {
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let pad = vec2(galley.size().y * 0.38, galley.size().y * 0.08);
    let size = galley.size() + pad * 2.0;
    let rect = Rect::from_min_size(egui::pos2(pos.x, pos.y - size.y / 2.0), size);
    ui.painter().rect_filled(rect, Rounding::same(6.0), bg);
    ui.painter().galley(rect.min + pad, galley, fg);
    size.x
}

pub fn tier_pill_at(ui: &Ui, pos: egui::Pos2, tier: Tier, size: f32) -> f32 {
    let t = tier.text_rgb();
    paint_pill(ui, pos, tier.label(), bold(size), rgb(tier.rgb()), rgb(t))
}

/// Tier pill as a layout widget.
pub fn tier_pill(ui: &mut Ui, tier: Tier, size: f32) -> Response {
    let galley = ui.painter().layout_no_wrap(tier.label().into(), bold(size), Color32::BLACK);
    let w = galley.size().x + galley.size().y * 0.76;
    let (rect, resp) = ui.allocate_exact_size(vec2(w.max(size * 1.7), galley.size().y * 1.16), Sense::hover());
    let painted = tier_pill_at(ui, rect.left_center(), tier, size);
    let _ = painted;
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
    ui.add_space(16.0);
    ui.label(RichText::new(title).font(heavy(18.0)).color(TEXT));
    ui.add_space(2.0);
}

/// A heading with something at the right-hand end of the same line.
pub fn section_with(ui: &mut Ui, title: &str, right: impl FnOnce(&mut Ui)) {
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(heavy(18.0)).color(TEXT));
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
    ui.add_space(2.0);
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::none()
        .fill(PANEL)
        .rounding(Rounding::same(10.0))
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
    ui.painter().rect_filled(rect, Rounding::same(5.0), bg);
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
        Color32::from_rgb(0xa3, 0xe6, 0xb5)
    } else if delta > -0.008 {
        TEXT
    } else if delta > -0.025 {
        WARN
    } else {
        BAD
    }
}

/// A full-width vertical page scroller. The bar sits at the window edge, and a fade at the bottom
/// shows when there's more below.
pub fn page_scroll(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    let out = egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, add);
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

pub fn page_frame() -> egui::Frame {
    egui::Frame::none().fill(BG).inner_margin(egui::Margin::symmetric(26., 22.))
}

pub fn empty_state(ui: &mut Ui, glyph: &str, title: &str, detail: &str) {
    ui.add_space(70.);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(glyph).font(symbol(34.)).color(FAINT));
        ui.add_space(6.);
        ui.label(RichText::new(title).font(heavy(21.)).color(TEXT));
        ui.colored_label(DIM, detail);
    });
}

/// A compact page heading that keeps the data refresh action in view.
pub fn data_heading(ui: &mut Ui, title: &str, status: &str) -> bool {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).font(heavy(26.)).color(TEXT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let refresh = ui.button("Refresh").clicked();
            ui.add(egui::Label::new(egui::RichText::new(status).font(reg(13.)).color(DIM)).truncate()).on_hover_text(status);
            refresh
        }).inner
    }).inner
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
    ui.painter().rect(frame, 6., FIELD, Stroke::new(1.0_f32, if focused { ACCENT } else { BORDER }));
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
    ui.painter().rect_filled(r, 7., FIELD);
    let mut x = r.left() + 3.;
    let mut changed = false;
    for (i, ((option, label), w)) in options.iter().zip(widths).enumerate() {
        let cell = Rect::from_min_size(pos2(x, r.top() + 3.), vec2(w, r.height() - 6.));
        x += w;
        let resp = ui.interact(cell, ui.id().with(("segment", *label, i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = *value == *option;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, *label));
        if on {
            ui.painter().rect_filled(cell, 5., CARD_HI);
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(cell, 5., Stroke::new(1.0_f32, ACCENT));
        }
        let ink = if on { ACCENT } else if resp.hovered() { TEXT } else { DIM };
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
    let edge = if open || resp.hovered() || resp.has_focus() { ACCENT } else { BORDER };
    ui.painter().rect(r, 6., PANEL, Stroke::new(1.0_f32, edge));
    clipped_text(ui, pos2(r.left() + 12., r.center().y - 9.), label, semi(13.5), TEXT, width - 40.);
    text_at(ui, pos2(r.right() - 15., r.center().y), Align2::CENTER_CENTER, "\u{e70d}", symbol(10.), DIM);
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

/// The main action of a page. At most one per view.
pub fn primary(ui: &mut Ui, label: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(label).font(bold(14.)).color(BG)).fill(ACCENT).min_size(vec2(0., CONTROL)))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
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
fn cut_corners(r: Rect, cut: f32) -> Vec<Pos2> {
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
    card_frame(ui, r.shrink(0.75), r.width() * 0.18, rarity, FIELD, 1.5);
    if let Some(id) = tex {
        egui::Image::new(egui::load::SizedTexture::new(id, r.size() * 0.76)).paint_at(ui, r.shrink(r.width() * 0.12));
    }
}

/// The tier letter that heads a shelf.
pub fn shelf_label(ui: &Ui, r: Rect, tier: Tier, count: usize) {
    let color = rgb(tier.rgb());
    ui.painter().rect_filled(r, 8., PANEL);
    // the letter stays in view while its shelf scrolls past
    let top = r.top().max(ui.clip_rect().top()).min(r.bottom() - 62.).max(r.top());
    text_at(ui, pos2(r.center().x, top + 26.), Align2::CENTER_CENTER, tier.label(), heavy(26.), color);
    text_at(ui, pos2(r.center().x, top + 49.), Align2::CENTER_CENTER, &count.to_string(), reg(12.), DIM);
}

/// How clearly the samples separate two cards: 1-3 bars.
pub fn confidence(ui: &Ui, right_bottom: Pos2, sure: u8, ink: Color32) {
    for i in 0..3u8 {
        let h = 6. + 4. * i as f32;
        let r = Rect::from_min_size(pos2(right_bottom.x - 21. + 8. * i as f32, right_bottom.y - h), vec2(5., h));
        ui.painter().rect_filled(r, 1., if i < sure { ink } else { ink.linear_multiply(0.28) });
    }
}

pub fn progress_bar(ui: &Ui, r: Rect, frac: f64, color: Color32) {
    let round = Rounding::same(r.height() / 2.);
    ui.painter().rect_filled(r, round, CARD_HI);
    let fill = Rect::from_min_size(r.min, vec2(r.width() * frac.clamp(0., 1.) as f32, r.height()));
    if fill.width() > 0.5 {
        ui.painter().rect_filled(fill, round, color);
    }
}

/// A short message at the bottom of the window. `age` in seconds; it fades out after four.
pub fn toast(ctx: &egui::Context, text: &str, age: f32) {
    let fade = (1. - (age - 3.6) / 0.4).clamp(0., 1.);
    egui::Area::new("toast".into()).order(egui::Order::Foreground).anchor(Align2::CENTER_BOTTOM, vec2(0., -26.)).interactable(false).show(ctx, |ui| {
        ui.set_opacity(fade);
        egui::Frame::none().fill(CARD_HI).rounding(8.).stroke(Stroke::new(1.0_f32, ACCENT)).inner_margin(egui::Margin::symmetric(16., 10.)).show(ui, |ui| {
            ui.set_max_width(560.);
            ui.label(RichText::new(text).font(semi(14.)).color(TEXT));
        });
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
