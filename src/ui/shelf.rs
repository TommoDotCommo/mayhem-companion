//! Everything of one kind on a card, beside a slab that says which and what the creature makes of it. The better
//! that is, the more goes on there. It's for the tiers, and for the rarities of a collection.
use super::*;
use crate::face::{mood, Face, FEET};
use crate::model::RARITIES;
use egui::{Mesh, Shape, Vec2};

/// The room around the tiles.
const EDGE: f32 = 8.;

/// What's on a slab: how big that is, the letter, the creature, the ledge it stands on and the words there.
struct Slab {
    size: Vec2,
    letter: f32,
    creature: f32,
    ledge: f32,
    words: f32,
}
const WIDE: Slab = Slab { size: vec2(176., 138.), letter: 68., creature: 76., ledge: 32., words: 14.5 };
const NARROW: Slab = Slab { size: vec2(116., 100.), letter: 44., creature: 52., ledge: 24., words: 12. };
/// How much less of it there is at the bottom, as on the yellow slab on Home.
const SLANT: f32 = 12.;

/// The one that suits a page this wide.
fn slab(room: f32) -> &'static Slab {
    if room > 960. { &WIDE } else { &NARROW }
}

/// How much of a page this wide isn't left for the tiles.
pub(super) fn beside(room: f32) -> f32 {
    slab(room).size.x + 2. * EDGE
}

/// What a slab says.
struct Sign {
    /// It tells its creature from the others.
    id: egui::Id,
    name: &'static str,
    count: String,
    mood: f64,
    /// Its right edge, and what color it is itself in full light.
    line: Color32,
    ink: Color32,
}

impl Sign {
    /// Its color in the dark: 0 is the card, 1 is full light.
    fn tint(&self, part: f32) -> Color32 {
        CARD.lerp_to_gamma(self.ink, part)
    }
}

/// Everything of one tier.
pub(super) fn shelf(ui: &mut Ui, tier: Tier, count: usize, add: impl FnOnce(&mut Ui)) {
    let sign = Sign { id: egui::Id::new(("shelf", tier)), name: ladder::word(tier), count: count.to_string(), mood: mood(tier, 0.5), line: rgb(tier.rgb()), ink: rgb(tier.edge_rgb()) };
    put(ui, sign, add, |ui, middle, slab| {
        // S+ is as wide as two of the others
        rank(ui, middle, tier, if tier == Tier::SPlus { slab.letter * 0.8 } else { slab.letter });
    });
}

/// The ones there's no letter for yet.
pub(super) fn unsure(ui: &mut Ui, count: usize, add: impl FnOnce(&mut Ui)) {
    let sign = Sign { id: egui::Id::new("unsure"), name: "Dunno", count: count.to_string(), mood: 0.5, line: FAINT, ink: BORDER };
    put(ui, sign, add, |ui, middle, slab| {
        text_at(ui, middle, Align2::CENTER_CENTER, UNSURE, heavy(slab.letter), DIM);
    });
}

/// What the figures for a rarity are made of, see `solid`, and the slab behind them.
const METALS: [[u32; 4]; 3] = [[0xffe0f6, 0xd08cff, 0x7434c8, 0xa945d8], [0xffeeb0, 0xffb52e, 0xa05c08, 0xb06c14], [0xffffff, 0xb4c0d4, 0x5c6a86, 0x66748f]];

/// Everything of one rarity, and how many of it have been played. Once that's all of them, the creature is on fire.
pub(super) fn collected(ui: &mut Ui, rarity: usize, found: usize, of: usize, add: impl FnOnce(&mut Ui)) {
    let [top, foot, under, ink] = METALS[rarity].map(|c| Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8));
    let part = found as f64 / of.max(1) as f64;
    let (_, name, line) = RARITIES[rarity];
    let sign = Sign { id: egui::Id::new(("rarity", rarity)), name, count: format!("{:.0}%", (part * 100.).floor()), mood: 0.2 + 0.8 * part, line: rgb(line), ink };
    put(ui, sign, add, |ui, middle, slab| {
        solid(ui, middle - vec2(0., slab.letter * 0.14), &found.to_string(), slab.letter * 0.62, [top, foot, under]);
        text_at(ui, middle + vec2(0., slab.letter * 0.34), Align2::CENTER_CENTER, &format!("of {of}"), semi(slab.words), TEXT);
    });
}

fn put(ui: &mut Ui, sign: Sign, add: impl FnOnce(&mut Ui), says: impl FnOnce(&Ui, egui::Pos2, &Slab)) {
    let back = ui.painter().add(Shape::Noop);
    let r = ui.available_rect_before_wrap();
    let slab = slab(r.width());
    let inner = Rect::from_min_max(r.min + vec2(slab.size.x + EDGE, EDGE), pos2(r.right() - EDGE, r.bottom()));
    let used = ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), add).response.rect.bottom();
    let all = r.with_max_y((used + EDGE).max(r.top() + slab.size.y));
    // the good ones shine onto the card
    let bright = crate::face::glow(sign.mood) * 0.4;
    let lit = |i: usize| CARD[i].saturating_add((sign.ink[i] as f32 * bright) as u8);
    let shine = Rect::from_min_max(all.min + vec2(slab.size.x - SLANT, 0.), all.max - vec2(ROUND, 0.));
    let shine = shine.with_max_x(shine.right().min(shine.left() + 420.));
    ui.painter().set(back, Shape::Vec(vec![Shape::rect_filled(all, ROUND, CARD), fade(shine, Color32::from_rgb(lit(0), lit(1), lit(2)), CARD)]));
    paint(ui, all.with_max_x(all.left() + slab.size.x), slab, &sign, says);
    ui.add_space(all.bottom() - used + 10.);
}

/// From one color on the left to another on the right.
fn fade(r: Rect, from: Color32, to: Color32) -> Shape {
    let mut mesh = Mesh::default();
    for (at, ink) in [(r.left_top(), from), (r.right_top(), to), (r.right_bottom(), to), (r.left_bottom(), from)] {
        mesh.colored_vertex(at, ink);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    Shape::mesh(mesh)
}

/// The slab down the left side of the card. What's on it stays in view while the tiles scroll past.
fn paint(ui: &Ui, all: Rect, slab: &Slab, sign: &Sign, says: impl FnOnce(&Ui, egui::Pos2, &Slab)) {
    if !ui.is_rect_visible(all) {
        return;
    }
    let p = ui.painter();
    // when the card is as high as the slab these two can be the wrong way around by a rounding error, which
    // is too much for `clamp`
    let top = ui.clip_rect().top().max(all.top()).min(all.bottom() - slab.size.y);
    let ledge = Rect::from_min_size(pos2(all.left(), top + slab.size.y - slab.ledge), vec2(all.width(), slab.ledge));
    // its right edge at some height
    let right = |y: f32| all.right() - SLANT * (y - all.top()) / all.height();
    let slanted = |r: Rect, corners: [f32; 4], less: f32| -> Vec<egui::Pos2> {
        let edge = outline(r, corners).into_iter();
        edge.map(|at| if at.x > r.center().x { pos2(right(at.y) - less, at.y) } else { at }).collect()
    };
    let round = [ROUND, 0., 0., ROUND];
    p.add(Shape::convex_polygon(slanted(all, round, 0.), sign.line, Stroke::NONE));
    let edge = slanted(all, round, 3.);
    p.add(Shape::convex_polygon(edge.clone(), sign.tint(0.6), Stroke::NONE));
    // it looks at what's beside it
    let face = Face { mood: sign.mood, gaze: [0.9, 0.25], asleep: false };
    let stands = Rect::from_min_size(pos2(ledge.right() - SLANT - 8. - slab.creature, ledge.top() - slab.creature * (1. - FEET)), Vec2::splat(slab.creature));
    p.add(glow(ui.ctx(), face.mood, stands.center(), &edge, [sign.tint(0.6), sign.tint(1.)]));
    let foot = if ledge.bottom() > all.bottom() - ROUND { ROUND } else { 0. };
    p.add(Shape::convex_polygon(slanted(ledge, [0., 0., 0., foot], 3.), sign.tint(0.2), Stroke::NONE));
    p.add(art::creature(ui.ctx(), sign.id, stands, face));
    says(ui, pos2((all.left() + stands.left()) / 2. + 2., (top + ledge.top()) / 2. + 4.), slab);
    let y = ledge.center().y;
    let name = text_at(ui, pos2(all.left() + 12., y), Align2::LEFT_CENTER, sign.name, semi(slab.words), TEXT);
    let until = right(y) - 12.;
    if until - name.right() > slab.words * (0.7 + 0.6 * sign.count.len() as f32) {
        text_at(ui, pos2(until, y), Align2::RIGHT_CENTER, &sign.count, semi(slab.words), DIM);
    }
}
