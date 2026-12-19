//! Look and feel + small painted widgets for the companion window.

use crate::model::Tier;
use egui::{
    vec2, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Rect, Response, Rounding, Sense, Stroke,
    TextStyle, Ui, Vec2,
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
pub const PINK: Color32 = Color32::from_rgb(255, 100, 168);
pub const WARN: Color32 = Color32::from_rgb(0xfb, 0x92, 0x3c);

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
    let has_black = add("heavy", "seguibl.ttf");
    let has_icons = add("fluent", "SegoeIcons.ttf") || add("fluent", "segmdl2.ttf");
    let has_reg = add("segoe", "segoeui.ttf");
    let has_sb = add("segoe_sb", "seguisb.ttf");
    let has_b = add("segoe_b", "segoeuib.ttf");
    let has_sym = add("segoe_sym", "seguisym.ttf");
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
    let heavy = family(has_black.then_some("heavy"));
    let proportional = family(None);
    let semibold = family(has_sb.then_some("segoe_sb"));
    let boldf = family(has_b.then_some("segoe_b"));
    fonts.families.insert(FontFamily::Proportional, proportional);
    fonts.families.insert(FontFamily::Name("semibold".into()), semibold);
    fonts.families.insert(FontFamily::Name("bold".into()), boldf);
    fonts.families.insert(FontFamily::Name("heavy".into()), heavy);
    fonts.families.insert(FontFamily::Name("icons".into()), icons);
    ctx.set_fonts(fonts);

    ctx.style_mut(|s| {
        s.text_styles.insert(TextStyle::Body, reg(14.0));
        s.text_styles.insert(TextStyle::Button, semi(14.0));
        s.text_styles.insert(TextStyle::Small, reg(12.0));
        s.text_styles.insert(TextStyle::Heading, bold(23.0));
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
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
        v.extreme_bg_color = Color32::from_rgb(0x0a, 0x0c, 0x11);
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
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, PINK);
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

pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(14.0);
    ui.label(egui::RichText::new(title).font(bold(13.)).color(ACCENT));
    ui.add_space(4.0);
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::none()
        .fill(CARD)
        .rounding(Rounding::same(13.0))
        .stroke(Stroke::new(1.0_f32, BORDER))
        .inner_margin(egui::Margin::same(12.0))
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

pub fn row_background(ui: &Ui, rect: Rect, selected: bool) {
    ui.painter().rect_filled(rect, 9., if selected { CARD_HI } else { CARD });
    if selected {
        ui.painter().rect_filled(
            Rect::from_center_size(egui::pos2(rect.left() + 1.5, rect.center().y), vec2(3., rect.height() * 0.55)),
            1.5,
            ACCENT,
        );
    }
}

pub fn empty_state(ui: &mut Ui, glyph: &str, title: &str, detail: &str) {
    ui.add_space(12.);
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical_centered(|ui| {
            ui.add_space(40.);
            ui.label(egui::RichText::new(glyph).font(symbol(36.)).color(ACCENT));
            ui.add_space(5.);
            ui.label(egui::RichText::new(title).font(bold(21.)).color(TEXT));
            ui.colored_label(DIM, detail);
            ui.add_space(40.);
        });
    });
}

/// A compact page heading that keeps the data refresh action in view.
pub fn data_heading(ui: &mut Ui, title: &str, status: &str) -> bool {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).font(heavy(27.)).color(TEXT));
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
