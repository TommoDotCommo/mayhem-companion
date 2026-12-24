//! The face in the corner. It makes up its mind about the win rate in view or under the pointer, and
//! watches the pointer. Without statistics it has nothing to go by, and sleeps. It's only painted again
//! when something changes how it looks.
use super::*;
use crate::face::{letters, mood, Blank, Face, INK, LETTERS, LINES, YELLOW};
use egui::{emath::{Rot2, TSTransform}, epaint, layers::ShapeIdx, Painter, Shape, TextureHandle};

/// How long the sticker says one thing, in seconds.
const STAYS: f64 = 8.;

#[derive(Default)]
pub(super) struct Mark {
    /// There are no statistics to be had.
    pub(super) asleep: bool,
    /// How far from average the win rate is that the page is about, and the one under the pointer.
    about: Option<f64>,
    over: Option<f64>,
    /// Where it goes this frame.
    places: Vec<(&'static str, Rect, Painter, ShapeIdx)>,
    drawn: HashMap<egui::Id, Drawn>,
    /// The rest of the word, for this many pixels across.
    letters: Option<(usize, TextureHandle)>,
    /// Which of the lines is on the sticker, counting on past the last one, and since when.
    pub(super) line: Option<usize>,
    since: f64,
}

struct Drawn {
    /// Which face, how many pixels across and where it looks.
    is: (usize, usize, [f64; 2]),
    blank: Blank,
    texture: TextureHandle,
}

impl Mark {
    pub(super) fn about(&mut self, delta: f64) {
        self.about = Some(delta).filter(|d| d.is_finite());
    }
    pub(super) fn over(&mut self, delta: f64) {
        self.over = Some(delta).filter(|d| d.is_finite());
    }

    /// Keeps a place for it. Once the page is drawn, it knows what to make of it.
    pub(super) fn place(&mut self, ui: &Ui, name: &'static str, r: Rect) {
        self.places.push((name, r, ui.painter().clone(), ui.painter().add(Shape::Noop)));
    }

    /// The whole name in fur, its m this wide and a face like any other, with a line on a sticker. The
    /// next line comes by itself after a while, or with a click. `first` is the one to begin with.
    pub(super) fn word(&mut self, ui: &mut Ui, side: f32, first: usize) {
        let (r, resp) = ui.allocate_exact_size(word_size(side), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let line = self.line.get_or_insert(first % LINES.len());
        let now = ui.input(|i| i.time);
        // it waits while it's being read or nobody is looking, and with animations turned off
        let waits = resp.hovered() || resp.has_focus() || !ui.input(|i| i.focused) || pace(ui.ctx(), 1.) == 0.;
        if resp.clicked() || !waits && now - self.since > STAYS {
            *line += 1;
            self.since = now;
        } else if waits {
            self.since = now;
        }
        if !waits {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((STAYS - (now - self.since)).max(0.) + 0.01));
        }
        let (n, says) = (*line, LINES[*line % LINES.len()]);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{} {says}", crate::NAME)));

        self.place(ui, "word", Rect::from_min_size(r.min, vec2(side, side)));
        let at = Rect::from_min_size(r.min + side * vec2(LETTERS[0], LETTERS[1]), side * vec2(LETTERS[2], LETTERS[3]));
        let wide = (at.width() * ui.ctx().pixels_per_point()).round() as usize;
        if self.letters.as_ref().map_or(true, |(w, _)| *w != wide) {
            let (pixels, size) = letters(wide);
            self.letters = Some((wide, ui.ctx().load_texture("letters", image(size, pixels), Default::default())));
        }
        if let Some((_, texture)) = &self.letters {
            ui.painter().add(sharp(ui.ctx(), texture, at));
        }
        // how much of its way down the new sticker still has to go
        let left = (n as f32 - ui.ctx().animate_value_with_time(resp.id.with("line"), n as f32, pace(ui.ctx(), 0.18))).clamp(0., 1.);
        ui.painter().add(sticker(ui, r.min + vec2(side * 2.3, side * STICKS), says, side, left, resp.has_focus()));
    }

    pub(super) fn paint(&mut self, ctx: &egui::Context) {
        let go = |key: (&str, &str), to: f32, secs| ctx.animate_value_with_time(egui::Id::new(("face", key)), to, pace(ctx, secs)) as f64;
        let (about, over) = (self.about.take(), self.over.take());
        let mood = go(("", "mood"), mood(over.or(about).unwrap_or(0.)) as f32, 0.25);
        // with animations turned off its eyes stay where they are
        let pointer = ctx.input(|i| i.pointer.latest_pos()).filter(|_| pace(ctx, 1.) > 0.);
        for (name, r, painter, slot) in std::mem::take(&mut self.places) {
            let [x, y] = pointer.map_or(Face::default().gaze.map(|g| g as f32), |at| {
                let to = at - r.center();
                (to / to.length().max(r.width() * 1.5)).into()
            });
            let gaze = [go((name, "x"), x, 0.1), go((name, "y"), y, 0.1)];
            painter.set(slot, self.picture(ctx, name, r, Face { mood, gaze, asleep: false }));
        }
    }

    /// Looks around for the statistics while they're on their way.
    pub(super) fn waiting(&mut self, ctx: &egui::Context, r: Rect) -> Shape {
        let mut face = Face::default();
        if !self.asleep && pace(ctx, 1.) > 0. {
            let round = ctx.input(|i| i.time) * 2.4;
            face.gaze = [round.cos(), round.sin() * 0.6];
            ctx.request_repaint();
        }
        self.picture(ctx, "waiting", r, face)
    }

    /// One face. `name` tells it from the others.
    pub(super) fn picture(&mut self, ctx: &egui::Context, name: impl std::hash::Hash, r: Rect, face: Face) -> Shape {
        let face = if self.asleep { Face { asleep: true, ..Default::default() } } else { face };
        let size = (r.width() * ctx.pixels_per_point()).round() as usize;
        let is = (face.which(), size, face.gaze.map(|g| (g * 16.).round() / 16.));
        let paint = |blank: &Blank| image([blank.size(); 2], blank.looking(is.2));
        let drawn = self.drawn.entry(egui::Id::new(name)).or_insert_with(|| {
            let blank = Blank::new(is.0, size);
            Drawn { is, texture: ctx.load_texture("face", paint(&blank), Default::default()), blank }
        });
        if drawn.is != is {
            if (drawn.is.0, drawn.is.1) != (is.0, is.1) {
                drawn.blank = Blank::new(is.0, size);
            }
            drawn.is = is;
            drawn.texture.set(paint(&drawn.blank), Default::default());
        }
        sharp(ctx, &drawn.texture, r)
    }
}

/// Where the middle of the sticker is, in face widths from the top.
const STICKS: f32 = 1.4;

/// What it's written in: like the letters, but still readable under a small name.
fn written(side: f32) -> f32 {
    (side * 0.19).max(15.)
}

/// The room the name and its sticker need, with the m this wide.
pub(super) fn word_size(side: f32) -> egui::Vec2 {
    vec2(side * (LETTERS[0] + LETTERS[2]), side * STICKS + written(side) * 1.16)
}

/// A line on yellow, stuck on a little crooked. `left` goes from 1 to 0 as it lands.
fn sticker(ui: &Ui, middle: egui::Pos2, says: &str, side: f32, left: f32, ring: bool) -> Shape {
    let size = written(side);
    let fade = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b).gamma_multiply(1. - left);
    let text = ui.painter().layout_no_wrap(says.into(), heavy(size), fade(INK));
    let turn = Rot2::from_angle(-0.05);
    let mut edge = vec![];
    let around = Rect::from_center_size(pos2(0., 0.), text.size() + size * vec2(1.25, 0.46));
    epaint::tessellator::path::rounded_rectangle(&mut edge, around, egui::Rounding::same(size * 0.36));
    let edge = edge.into_iter().map(|p| middle + turn * p.to_vec2()).collect();
    let line = if ring { Stroke::new(2_f32, TEXT) } else { Stroke::NONE };
    let mut all = Shape::Vec(vec![
        Shape::convex_polygon(edge, fade(YELLOW), line),
        epaint::TextShape::new(middle - turn * (text.size() / 2.), text, fade(INK)).with_angle(turn.angle()).into(),
    ]);
    let grown = 1. + 0.5 * left * left;
    all.transform(TSTransform::new(middle.to_vec2() * (1. - grown), grown));
    all
}

pub(super) fn image(size: [usize; 2], pixels: Vec<[u8; 4]>) -> egui::ColorImage {
    egui::ColorImage { size, pixels: pixels.into_iter().map(|[r, g, b, a]| Color32::from_rgba_premultiplied(r, g, b, a)).collect() }
}

/// Pixel on pixel, or the fur goes soft.
pub(super) fn sharp(ctx: &egui::Context, texture: &TextureHandle, r: Rect) -> Shape {
    let scale = ctx.pixels_per_point();
    let whole = |v: egui::Vec2| (v * scale).round() / scale;
    Shape::image(texture.id(), Rect::from_min_size(whole(r.min.to_vec2()).to_pos2(), whole(r.size())), Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE)
}
