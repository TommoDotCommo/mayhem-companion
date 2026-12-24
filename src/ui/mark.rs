//! The face in the corner. It makes up its mind about the win rate in view or under the pointer, and
//! watches the pointer. Without statistics it has nothing to go by, and sleeps. It's only painted again
//! when something changes how it looks.
use super::*;
use crate::art::Word;
use crate::face::{Face, LETTERS, LINES, POKED};
use egui::{emath::TSTransform, layers::ShapeIdx, Painter, Shape};

/// How long the label says one thing, in seconds.
const STAYS: f64 = 8.;
/// It takes this many clicks in a row, with at most so many seconds between them. Then it has something to say.
const PATIENCE: usize = 3;
const IN_A_ROW: f64 = 0.8;

#[derive(Default)]
pub(super) struct Mark {
    /// There are no statistics to be had.
    pub(super) asleep: bool,
    /// What it makes of whatever the page is about, and of what's under the pointer.
    about: Option<f64>,
    over: Option<f64>,
    /// Where it goes this frame.
    places: Vec<Place>,
    /// Which of the lines is on the label, counting on past the last one, and since when.
    pub(super) line: Option<usize>,
    since: f64,
    /// Clicks on it in a row, and when the last one was.
    pokes: usize,
    poked: f64,
    /// Its mood on the last frame.
    pub(super) mood: f64,
}

struct Place {
    /// It tells it from the others.
    name: &'static str,
    r: Rect,
    /// If that isn't the same as everywhere.
    mood: Option<f64>,
    painter: Painter,
    slot: ShapeIdx,
}

/// The light from it: stronger the better its mood, blue with its lightning and red with its fire.
pub(super) fn light(mood: f64) -> Color32 {
    const COLORS: [(f64, [u8; 3]); 7] = [
        (0., [16, 9, 26]),
        (0.35, [26, 15, 56]),
        (0.5, [40, 20, 80]),
        (0.72, [76, 22, 98]),
        (crate::face::AYE, [22, 58, 136]),
        (0.92, [22, 58, 136]),
        (1., [146, 44, 24]),
    ];
    let next = COLORS.iter().position(|c| c.0 >= mood).unwrap_or(COLORS.len() - 1).max(1);
    let ((from, a), (to, b)) = (COLORS[next - 1], COLORS[next]);
    rgb(a).lerp_to_gamma(rgb(b), ((mood - from) / (to - from)).clamp(0., 1.) as f32)
}

impl Mark {
    pub(super) fn about(&mut self, mood: f64) {
        self.about = Some(mood).filter(|m| m.is_finite());
    }
    pub(super) fn over(&mut self, mood: f64) {
        self.over = Some(mood).filter(|m| m.is_finite());
    }

    /// Somebody clicked on it.
    pub(super) fn poke(&mut self, now: f64) {
        self.pokes = if now - self.poked < IN_A_ROW { self.pokes + 1 } else { 1 };
        self.poked = now;
    }

    /// Which of `POKED` it's at, and for how many seconds more.
    fn fed_up(&self, now: f64) -> Option<(usize, f64)> {
        let which = self.pokes.checked_sub(PATIENCE + 1)?.min(POKED.len() - 1);
        let left = self.poked + if which + 1 == POKED.len() { 4. } else { 1.6 } - now;
        (left > 0.).then_some((which, left))
    }

    /// Keeps a place for it. Once the page is drawn, it knows what to make of it.
    pub(super) fn place(&mut self, ui: &Ui, name: &'static str, r: Rect) {
        self.places.push(Place { name, r, mood: None, painter: ui.painter().clone(), slot: ui.painter().add(Shape::Noop) });
    }

    /// The same, for one that stays in this mood.
    pub(super) fn place_in(&mut self, ui: &Ui, name: &'static str, r: Rect, mood: f64) {
        self.place(ui, name, r);
        self.places.last_mut().unwrap().mood = Some(mood);
    }

    /// The whole name in fur, its m this wide and a face like any other, with a line on a label. It goes
    /// on yellow. The next line comes by itself after a while, or with a click. `first` is the one to
    /// begin with.
    pub(super) fn word(&mut self, ui: &mut Ui, side: f32, first: usize) {
        let (r, resp) = ui.allocate_exact_size(word_size(side), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let now = ui.input(|i| i.time);
        if resp.clicked() {
            self.poke(now);
        }
        let fed_up = self.fed_up(now);
        let calm = self.pokes > PATIENCE && fed_up.is_none();
        if calm {
            self.pokes = 0;
        }
        let line = self.line.get_or_insert(first % LINES.len());
        // it waits while it's being read or nobody is looking, and with animations turned off
        let waits = resp.hovered() || resp.has_focus() || !ui.input(|i| i.focused) || pace(ui.ctx(), 1.) == 0.;
        if resp.clicked() || calm || !waits && now - self.since > STAYS {
            *line += 1;
            self.since = now;
        } else if waits {
            self.since = now;
        }
        if !waits {
            wake(ui.ctx(), STAYS - (now - self.since));
        }
        let (n, says) = (*line, fed_up.map_or(LINES[*line % LINES.len()], |f| POKED[f.0].0));
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{} {says}", crate::NAME)));

        self.place(ui, "word", Rect::from_min_size(r.min, vec2(side, side)));
        ui.painter().add(art::word(ui.ctx(), Word::Letters, r.min + side * vec2(LETTERS[0], LETTERS[1]), side * LETTERS[2]));
        // how much of its way down the new label still has to go: the first one waits for the name to be there
        let left = (n as f32 - ui.ctx().animate_value_with_time(resp.id.with("line"), n as f32, pace(ui.ctx(), 0.18))).clamp(0., 1.);
        let left = left.max(1. - since_opened(ui.ctx(), 0.26, 0.42));
        ui.painter().add(line_under(ui, r.min + vec2(side * 2.3, side * STICKS), says, side, left, resp.has_focus()));
    }

    pub(super) fn paint(&mut self, ctx: &egui::Context) {
        let go = |key: (&str, &str), to: f32, secs| ctx.animate_value_with_time(egui::Id::new(("face", key)), to, pace(ctx, secs)) as f64;
        let (about, over) = (self.about.take(), self.over.take());
        let now = ctx.input(|i| i.time);
        let fed_up = self.fed_up(now).map(|(which, left)| {
            wake(ctx, left);
            POKED[which].1
        });
        let mood = go(("", "mood"), fed_up.or(over).or(about).unwrap_or(Face::default().mood) as f32, 0.25);
        self.mood = mood;
        // a click makes it hop, and the last straw makes it jump
        let part = if self.pokes > 0 && pace(ctx, 1.) > 0. { ((now - self.poked) / 0.32).clamp(0., 1.) as f32 } else { 1. };
        let hop = part * (1. - part) * if fed_up == Some(1.) { 1.4 } else { 0.28 };
        if part < 1. {
            ctx.request_repaint();
        }
        // with animations turned off its eyes stay where they are
        let pointer = ctx.input(|i| i.pointer.latest_pos()).filter(|_| pace(ctx, 1.) > 0.);
        for Place { name, r, mood: stays, painter, slot } in std::mem::take(&mut self.places) {
            let mood = stays.unwrap_or(mood);
            let [x, y] = pointer.map_or(Face::default().gaze.map(|g| g as f32), |at| {
                let to = at - r.center();
                (to / to.length().max(r.width() * 1.5)).into()
            });
            let gaze = [go((name, "x"), x, 0.1), go((name, "y"), y, 0.1)];
            painter.set(slot, art::creature(ctx, name, r.translate(vec2(0., -hop * r.width())), Face { mood, gaze, asleep: false }));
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
        art::creature(ctx, "waiting", r, face)
    }
}

/// Where the middle of the label is, in face widths from the top.
const STICKS: f32 = 1.4;

/// What it's written in: like the letters, but still readable under a small name.
fn written(side: f32) -> f32 {
    (side * 0.19).max(15.)
}

/// The room the name and its label need, with the m this wide.
pub(super) fn word_size(side: f32) -> egui::Vec2 {
    vec2(side * (LETTERS[0] + LETTERS[2]), side * STICKS + written(side) * 1.16)
}

/// A line on its label. `left` goes from 1 to 0 as it lands.
fn line_under(ui: &Ui, middle: egui::Pos2, says: &str, side: f32, left: f32, ring: bool) -> Shape {
    let size = written(side);
    let fade = |ink: Color32| ink.gamma_multiply(1. - left);
    let words = ui.painter().layout_no_wrap(says.into(), heavy(size), ACCENT).size();
    let edge = label_edge(middle, words + size * vec2(1.25, 0.5), size * 0.24);
    let mut all = Shape::Vec(vec![
        Shape::convex_polygon(edge, fade(INK), if ring { Stroke::new(2_f32, TEXT) } else { Stroke::NONE }),
        leaning_text(ui, middle, says, heavy(size), fade(ACCENT)),
    ]);
    let grown = 1. + 0.5 * left * left;
    all.transform(TSTransform::new(middle.to_vec2() * (1. - grown), grown));
    all
}
