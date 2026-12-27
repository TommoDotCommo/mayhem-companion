//! Your match before there's anything to compare: the ten champions on the two sides of a slab, what the draft
//! gives you under them, and in between the creature with what it makes of that.
use super::*;
use crate::art::Word;
use crate::face::{Face, FEET};
use crate::matchup::Matchup;
use egui::{Mesh, Pos2, Response, Shape, TextureId, Vec2};

pub(super) const CHANCE: &str = "From arammeta's model of both teams' champions, damage and roles. It knows nothing about the players or what has happened since.";
/// How far everything leans to the right on its way up, for each point of that.
const LEAN: f32 = 0.2;
/// How high the bar with the chance is.
const BAR: f32 = 44.;
/// What your side and theirs are painted in, and the light on that.
const SIDES: [[Color32; 2]; 2] =
    [[Color32::from_rgb(0x3a, 0x16, 0x96), Color32::from_rgb(0x55, 0x28, 0xcc)], [Color32::from_rgb(0x7a, 0x12, 0x33), Color32::from_rgb(0xa6, 0x1d, 0x46)]];
/// The lines on them, and their parts of the bar.
const EDGES: [Color32; 2] = [Color32::from_rgb(0x7d, 0x3c, 0xf0), Color32::from_rgb(0xc9, 0x25, 0x47)];

/// What it makes of a chance to win.
fn mood(chance: f64) -> f64 {
    (0.5 + (chance - 0.5) * 3.5).clamp(0., 1.)
}

/// The slab without its bar, or the bar.
struct Slab {
    r: Rect,
    /// How round its upper and its lower corners are.
    round: [f32; 2],
}

impl Slab {
    /// Where something is at this height if it's at `x` halfway down. The ends of the slab don't lean.
    fn at(&self, x: f32, y: f32) -> f32 {
        if x <= self.r.left() || x >= self.r.right() { x } else { x + (self.r.center().y - y) * LEAN }
    }

    /// The outline of what's between these two.
    fn part(&self, left: f32, right: f32) -> Vec<Pos2> {
        let [a, b] = [left <= self.r.left(), right >= self.r.right()].map(|end| if end { self.round } else { [0., 0.] });
        let r = Rect::from_x_y_ranges(left..=right, self.r.y_range());
        let lean = |p: Pos2| if p.x < r.center().x { p.x - left + self.at(left, p.y) } else { p.x - right + self.at(right, p.y) };
        outline(r, [a[0], b[0], b[1], a[1]]).into_iter().map(|p| pos2(lean(p), p.y)).collect()
    }
}

/// One of the ten.
struct Stand {
    side: usize,
    cid: u32,
    /// Its part of the slab, and how far that still has to go.
    ends: [f32; 2],
    away: f32,
    edge: Vec<Pos2>,
    resp: Response,
}

/// A name in two lines, if it would have to be small for one.
fn in_lines<'a>(ui: &Ui, name: &'a str, size: f32, room: f32) -> Vec<&'a str> {
    match name.rsplit_once(' ') {
        Some((a, b)) if size_for(ui, name, size, room) < size * 0.8 => vec![a, b],
        _ => vec![name],
    }
}

/// The part of a portrait that covers a box. Its edges are dark, and the face is near the top.
fn covering(size: Vec2) -> Rect {
    const WHOLE: Vec2 = vec2(308., 560.);
    const EDGE: f32 = 0.03;
    let part = size / WHOLE / ((size / WHOLE).max_elem() / (1. - 2. * EDGE));
    Rect::from_min_size(pos2(0.5 - part.x / 2., EDGE), part)
}

/// A portrait cut to this outline, which has no dents.
fn cut_out(tex: TextureId, edge: &[Pos2]) -> Shape {
    let box_ = Rect::from_points(edge);
    let part = covering(box_.size());
    let mut mesh = Mesh::with_texture(tex);
    let vertex = |p: &Pos2| egui::epaint::Vertex { pos: *p, uv: part.lerp_inside((*p - box_.min) / box_.size()), color: Color32::WHITE };
    mesh.vertices.extend(edge.iter().map(vertex));
    (1..edge.len() as u32 - 1).for_each(|i| mesh.add_triangle(0, i, i + 1));
    Shape::mesh(mesh)
}

impl App {
    /// `mine` is your champion, which stands in the middle.
    pub(super) fn versus(&mut self, ui: &mut Ui, meta: &Meta, m: &Matchup, mine: Option<u32>) {
        ui.add_space(14.);
        let w = ui.available_width();
        let high = (w * 0.25).clamp(250., 400.);
        let bar = if m.chance.is_some() { BAR } else { 0. };
        let (all, _) = ui.allocate_exact_size(vec2(w, high + bar), Sense::hover());
        let slab = Slab { r: all.with_max_y(all.top() + high), round: [ROUND, if bar > 0. { 0. } else { ROUND }] };
        let (r, middle, gap) = (slab.r, all.center().x, (w * 0.17).clamp(160., 300.));

        // the ten come in from the sides, then the rest lands in between
        let age = age_of(ui.ctx(), "versus", (&m.ours, &m.theirs));
        if age < 1. {
            ui.ctx().request_repaint();
        }

        for (edge, [back, light]) in [slab.part(r.left(), middle), slab.part(middle, r.right())].into_iter().zip(SIDES) {
            ui.painter().add(Shape::convex_polygon(edge.clone(), back, Stroke::NONE));
            ui.painter().add(rays(r.center(), &edge, light, 0.25));
        }
        let mut stands = vec![];
        for (side, team) in [&m.ours, &m.theirs].into_iter().enumerate() {
            let mut team = team.clone();
            team.sort_by_key(|c| Some(*c) != mine);
            // those at the ends lose some of their room to the lean
            let cell = ((w - gap) / 2. - high * LEAN * 0.35) / team.len().max(3) as f32;
            let reach = |i: usize| if i == team.len().max(3) { w / 2. } else { gap / 2. + cell * i as f32 };
            for (i, cid) in team.iter().enumerate() {
                let to = |by: f32| if side == 0 { middle - by } else { middle + by };
                let (a, b) = (to(reach(i)), to(reach(i + 1)));
                let ends = [a.min(b), a.max(b)];
                let late = i as f32 * 0.03;
                let away = (1. - done(age, late, late + 0.22)) * w / 2. * [-1., 1.][side];
                let edge = slab.part(ends[0], ends[1]).into_iter().map(|p| p + vec2(away, 0.)).collect();
                let resp = ui.interact(Rect::from_x_y_ranges(ends[0]..=ends[1], r.y_range()), ui.id().with(("line-up", side, i)), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, meta.champ_name(*cid)));
                stands.push(Stand { side, cid: *cid, ends, away, edge, resp });
            }
        }

        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(r));
        inside.set_clip_rect(r.intersect(ui.clip_rect()));
        for s in &stands {
            let info = meta.champs.get(&s.cid.to_string());
            let portrait = info.filter(|_| self.cfg.champion_art).and_then(|c| backdrop::riot_art(c, "loading"));
            if let Some(tex) = portrait.and_then(|url| self.images.portrait(ui.ctx(), &url)) {
                inside.painter().add(cut_out(tex, &s.edge));
                continue;
            }
            inside.painter().add(Shape::convex_polygon(s.edge.clone(), SIDES[s.side][0].lerp_to_gamma(BG, 0.5), Stroke::NONE));
            let (size, y) = (((s.ends[1] - s.ends[0]) / (1. + LEAN) - 10.).min(high * 0.34), r.top() + high * 0.38);
            let at = pos2((slab.at(s.ends[0], y) + slab.at(s.ends[1], y)) / 2. + s.away, y);
            let tex = self.tex(ui.ctx(), &info.map(|c| c.image.clone()).unwrap_or_default());
            paint_icon(&inside, Rect::from_center_size(at, Vec2::splat(size)), tex, INNER);
        }
        let k = (high / 300.).max(0.9);
        let mut open = None;
        // the letters stay in a row when there's a name in two lines
        let folded = stands.iter().any(|s| in_lines(ui, meta.champ_name(s.cid), 15. * k, s.ends[1] - s.ends[0] - 14.).len() > 1);
        let lift = if folded { 13. * k } else { 0. };
        for s in stands {
            let [left, right] = s.ends;
            let x = |y: f32| [slab.at(left, y) + s.away, slab.at(right, y) + s.away];
            let mid = |y: f32| pos2((x(y)[0] + x(y)[1]) / 2., y);
            // dark towards its foot, where the name is
            let mut dark = Mesh::default();
            for (y, ink) in [(r.bottom() - high * 0.5, Color32::TRANSPARENT), (r.bottom(), BG.gamma_multiply(0.94))] {
                x(y).into_iter().for_each(|x| dark.colored_vertex(pos2(x, y), ink));
            }
            dark.add_triangle(0, 1, 2);
            dark.add_triangle(1, 2, 3);
            inside.painter().add(Shape::mesh(dark));
            let rating = meta.champs.get(&s.cid.to_string()).map(|c| champion_rating(c, &self.cfg));
            if s.resp.hovered() || s.resp.has_focus() {
                inside.painter().add(Shape::convex_polygon(s.edge.clone(), Color32::from_rgba_premultiplied(0x2a, 0x20, 0x3c, 0), Stroke::NONE));
                self.mark.over(rating.map_or(f64::NAN, |r| r.mood()));
            }
            let me = Some(s.cid) == mine;
            let line = if me { Stroke::new(4_f32, ACCENT) } else { Stroke::new(3_f32, EDGES[s.side]) };
            inside.painter().add(Shape::closed_line(s.edge, line));
            let (name, y) = (meta.champ_name(s.cid), r.bottom() - 19. * k);
            let room = x(y)[1] - x(y)[0] - 14.;
            let lines = in_lines(ui, name, 15. * k, room);
            let size = lines.iter().map(|line| size_for(ui, line, 15. * k, room)).fold(f32::MAX, f32::min);
            for (i, line) in lines.iter().rev().enumerate() {
                text_at(&inside, mid(y - size * 1.05 * i as f32), Align2::CENTER_CENTER, line, heavy(size), TEXT);
            }
            if let Some(rating) = rating {
                let at = mid(y - 32. * k - lift);
                match rating.tier() {
                    Some(tier) => rank(&inside, at, tier, 32. * k),
                    None => drop(text_at(&inside, at, Align2::CENTER_CENTER, UNSURE, heavy(32. * k), FAINT)),
                }
            }
            let tip = rating.map_or(name.to_string(), |r| format!("{name}, {} win rate", pct(r.wr)));
            if s.resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                open = Some(s.cid);
            }
        }

        let y = r.top() + high * 0.27;
        let vs = pos2(slab.at(middle, y), y);
        inside.painter().add(art::landing(art::word_at(ui.ctx(), Word::Versus, vs, gap * 0.88), vs, done(age, 0.3, 0.46)));
        let face = Face { mood: m.chance.map_or(Face::default().mood, mood), ..Default::default() };
        self.mark.about(face.mood);
        let side = (high * 0.4).min(gap * 0.62);
        let top = r.bottom() - side * (1. - FEET) + side * 1.5 * (1. - done(age, 0.36, 0.56));
        let place = Rect::from_min_size(pos2(slab.at(middle, r.bottom() - side / 2.) - side / 2., top), Vec2::splat(side));
        inside.painter().add(art::creature(ui.ctx(), "versus", place, face));

        if let Some(c) = m.chance {
            odds(ui, all.with_min_y(r.bottom()), c, egui::lerp(0.5..=c as f32, done(age, 0.4, 0.8)));
        }
        if let Some(cid) = open {
            self.show_champion(cid);
        }
    }
}

/// Your part of the bar and theirs. `share` is what it shows on its way to the chance.
fn odds(ui: &mut Ui, bar: Rect, chance: f64, share: f32) {
    let split = bar.left() + bar.width() * share;
    let both = Slab { r: bar, round: [0., ROUND] };
    for (edge, ink) in [both.part(bar.left(), split), both.part(split, bar.right())].into_iter().zip(EDGES) {
        ui.painter().add(Shape::convex_polygon(edge, ink, Stroke::NONE));
    }
    let (y, yours) = (bar.center().y, (chance * 100.).round());
    let own = text_at(ui, pos2(bar.left() + 16., y), Align2::LEFT_CENTER, &format!("{yours}%"), heavy(25.), TEXT);
    text_at(ui, pos2(bar.right() - 16., y), Align2::RIGHT_CENTER, &format!("{}%", 100. - yours), heavy(25.), TEXT);
    const WHAT: &str = "to win on champions alone";
    let room = ui.painter().layout_no_wrap(WHAT.into(), semi(14.), TEXT).size().x;
    if own.right() + 10. + room < split - 14. {
        text_at(ui, pos2(own.right() + 10., y), Align2::LEFT_CENTER, WHAT, semi(14.), TEXT);
    }
    ui.interact(bar, ui.id().with("chance"), Sense::hover()).on_hover_text(CHANCE);
}
