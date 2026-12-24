//! The creature, the tiers' letters, the badges of challenges and a few words as textures. Each is made for
//! the size it's shown at and let go a while after it was last needed. egui keeps them, so anything that
//! paints can have them.
use super::*;
use crate::art::{pictures, rank_box, Levels, Ranks, Ready, Word, LEVEL};
use crate::face::{Blank, Face};
use egui::{Context, Id, Pos2, Shape, TextureHandle, Vec2};
use std::hash::Hash;
use std::sync::Mutex;

/// How long after that, in seconds.
const KEPT: f64 = 5.;

#[derive(Default)]
struct Art {
    /// There are no statistics to be had. Then the creature has nothing to go by, and sleeps.
    asleep: bool,
    ranks: Option<Ranks>,
    levels: Option<Levels>,
    made: HashMap<Key, Made>,
}

#[derive(PartialEq, Eq, Hash)]
enum Key {
    /// Which one on the page, and which picture of it.
    Face(Id, usize),
    /// Which picture of it, and its size in tenths of a pixel.
    Rank(Tier, usize, u32),
    /// Which one, and how many pixels high.
    Level(usize, usize),
    /// How many pixels across, and how far a glint has gone over it.
    Word(Word, usize, usize),
}

struct Made {
    texture: TextureHandle,
    /// When it was last needed.
    used: f64,
    /// Of a face, the picture it was made from and where it looks.
    face: Option<(Blank, [f64; 2])>,
}

fn art<R>(ctx: &Context, with: impl FnOnce(&mut Art) -> R) -> R {
    let art = ctx.data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<Art>>>(Id::new("art")).clone());
    let mut art = art.lock().unwrap();
    with(&mut art)
}

/// Once a frame.
pub fn tidy(ctx: &Context, asleep: bool) {
    let now = ctx.input(|i| i.time);
    art(ctx, |a| {
        a.asleep = asleep;
        a.made.retain(|_, m| now - m.used < KEPT);
    });
}

pub fn image((pixels, size): Ready) -> egui::ColorImage {
    egui::ColorImage { size, pixels: pixels.into_iter().map(|[r, g, b, a]| Color32::from_rgba_premultiplied(r, g, b, a)).collect() }
}

/// Pixel on pixel, or the fur goes soft.
pub fn sharp(ctx: &Context, texture: &TextureHandle, r: Rect) -> Shape {
    let scale = ctx.pixels_per_point();
    let whole = |v: Vec2| (v * scale).round() / scale;
    let size = texture.size_vec2() / scale;
    // as big as it was made, unless there isn't one that big
    let size = if (size - r.size()).length() * scale < 3. { size } else { whole(r.size()) };
    Shape::image(texture.id(), Rect::from_min_size(whole(r.min.to_vec2()).to_pos2(), size), Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE)
}

/// It stands at the bottom of `r`. Its hair, flames and lightning stick out at the top and the sides. `name`
/// tells it from others.
pub fn creature(ctx: &Context, name: impl Hash, r: Rect, face: Face) -> Shape {
    let now = ctx.input(|i| i.time);
    let size = (r.width() * ctx.pixels_per_point()).round() as usize;
    art(ctx, |a| {
        let face = if a.asleep { Face { asleep: true, ..Default::default() } } else { face };
        let which = if face.still() { face.which() } else { ticking(ctx, face.loops().1).map_or(face.which(), |now| face.at(now)) };
        let gaze = face.gaze.map(|g| (g * 16.).round() / 16.);
        let paint = |blank: &Blank| image((blank.looking(gaze), [blank.size(); 2]));
        let wide = (size as f32 * face.room()).round() as usize;
        let drawn = a.made.entry(Key::Face(Id::new(name), which)).or_insert_with(|| {
            let blank = Blank::new(which, size);
            Made { texture: ctx.load_texture("face", paint(&blank), Default::default()), used: now, face: Some((blank, gaze)) }
        });
        drawn.used = now;
        if let Some((blank, looks)) = &mut drawn.face {
            let resized = blank.size() != wide.min(crate::face::SIDE);
            if resized {
                *blank = Blank::new(which, size);
            }
            if resized || *looks != gaze {
                *looks = gaze;
                drawn.texture.set(paint(blank), Default::default());
            }
        }
        let more = r.width() * (face.room() - 1.);
        sharp(ctx, &drawn.texture, Rect::from_min_max(pos2(r.left() - more / 2., r.bottom() - r.height() * face.room()), pos2(r.right() + more / 2., r.bottom())))
    })
}

/// A tier's letter with its middle there, in type of this size.
pub fn rank(ctx: &Context, middle: Pos2, tier: Tier, size: f32) -> Shape {
    let now = ctx.input(|i| i.time);
    let px = size * ctx.pixels_per_point();
    // small ones would only be restless
    let moves = pictures(tier) > 1 && size >= 30.;
    let which = clock(ctx).filter(|_| moves).map_or(0, |now| {
        let (which, more) = crate::art::at(tier, now);
        wake(ctx, more);
        which
    });
    let [left, top, wide, high] = rank_box(middle.into(), size);
    art(ctx, |a| {
        let ranks = a.ranks.get_or_insert_with(Ranks::open);
        let made = a.made.entry(Key::Rank(tier, which, (px * 10.) as u32));
        let made = made.or_insert_with(|| Made { texture: ctx.load_texture("rank", image(ranks.at(tier, which, px)), Default::default()), used: now, face: None });
        made.used = now;
        sharp(ctx, &made.texture, Rect::from_min_size(pos2(left, top), vec2(wide, high)))
    })
}

/// The badge for a level of a challenge, this high, with the middle of its stone there.
pub fn level(ctx: &Context, middle: Pos2, level: &str, high: f32) -> Shape {
    let now = ctx.input(|i| i.time);
    let which = crate::challenges::rank(level);
    let px = (high * ctx.pixels_per_point()).round() as usize;
    art(ctx, |a| {
        let levels = a.levels.get_or_insert_with(Levels::open);
        let made = a.made.entry(Key::Level(which, px));
        let made = made.or_insert_with(|| Made { texture: ctx.load_texture("level", image(levels.at(which, px)), Default::default()), used: now, face: None });
        made.used = now;
        let size = high * vec2(LEVEL[0], 1.);
        sharp(ctx, &made.texture, Rect::from_min_size(middle - size * vec2(0.5, LEVEL[1]), size))
    })
}

/// Something with its middle there comes down from high up. `landed` goes from 0 to 1.
pub fn landing(mut all: Shape, middle: Pos2, landed: f32) -> Shape {
    if landed <= 0. {
        return Shape::Noop;
    }
    let grown = 1. + 1.4 * (1. - landed);
    all.transform(egui::emath::TSTransform::new(middle.to_vec2() * (1. - grown), grown));
    all
}

/// A word this wide, with its middle there.
pub fn word_at(ctx: &Context, word: Word, middle: Pos2, wide: f32) -> Shape {
    lit_word(ctx, word, middle, wide, 0.)
}

/// The same, and a glint has gone so much of the way over it, from 0 to 1.
pub fn lit_word(ctx: &Context, word: Word, middle: Pos2, wide: f32, lit: f32) -> Shape {
    const STEPS: f32 = 24.;
    let now = ctx.input(|i| i.time);
    let px = (wide * ctx.pixels_per_point()).round() as usize;
    let lit = (lit * STEPS) as usize % STEPS as usize;
    art(ctx, |a| {
        let made = a.made.entry(Key::Word(word, px, lit));
        let made = made.or_insert_with(|| Made { texture: ctx.load_texture("word", image(word.at(px, lit as f32 / STEPS)), Default::default()), used: now, face: None });
        made.used = now;
        let high = wide * word.shape();
        let more = if lit > 0 { 2. * high * Word::ROOM } else { 0. };
        sharp(ctx, &made.texture, Rect::from_center_size(middle, vec2(wide + more, high + more)))
    })
}

/// A word this wide, from its left top corner.
pub fn word(ctx: &Context, word: Word, at: Pos2, wide: f32) -> Shape {
    word_at(ctx, word, at + vec2(wide, wide * word.shape()) / 2., wide)
}
