//! The pictures the scripts in `art` make. Colours are in a JPEG, and how solid each pixel is in a PNG beside
//! it. Here they're read and brought to size: the tiers' letters, the badges of challenges and a few words. The
//! creature is in `face.rs`.
use crate::model::Tier;

/// Red, green and blue multiplied by how solid the pixel is, then that, then how much of it is eye.
pub type Pixel = [f32; 5];
/// For the screen: pixels, each red, green and blue multiplied by how solid it is and then that, and how many
/// there are across and down.
pub type Ready = (Vec<[u8; 4]>, [usize; 2]);

pub struct Picture {
    wide: usize,
    colors: Vec<u8>,
    /// How much is eye and how solid it is, or only the last, and how many numbers that is for each pixel.
    rest: Vec<u8>,
    each: usize,
}

macro_rules! open {
    ($name:literal) => {
        $crate::art::Picture::read(include_bytes!(concat!("../assets/", $name, ".jpg")), include_bytes!(concat!("../assets/", $name, ".png")))
    };
}
pub(crate) use open;

impl Picture {
    pub fn read(colors: &[u8], rest: &[u8]) -> Picture {
        let open = |file| image::load_from_memory(file).expect("the art is part of the app");
        let (colors, rest) = (open(colors).into_rgb8(), open(rest));
        assert_eq!((colors.width(), colors.height()), (rest.width(), rest.height()));
        Picture { wide: colors.width() as usize, colors: colors.into_raw(), each: rest.color().channel_count().into(), rest: rest.into_bytes() }
    }

    pub fn size(&self) -> [usize; 2] {
        [self.wide, self.colors.len() / 3 / self.wide]
    }

    fn pixel(&self, x: usize, y: usize) -> Pixel {
        let i = y * self.wide + x;
        let rest = &self.rest[i * self.each..][..self.each];
        let solid = rest[self.each - 1] as f32 / 255.;
        let eye = if self.each > 1 { rest[0] as f32 / 255. } else { 0. };
        let c = &self.colors[i * 3..][..3];
        [c[0] as f32 * solid, c[1] as f32 * solid, c[2] as f32 * solid, solid, eye]
    }

    /// A part of it, averaged down to this many pixels.
    pub fn part(&self, [left, top]: [usize; 2], from: [usize; 2], to: [usize; 2]) -> Vec<Pixel> {
        // for each new pixel, the old ones under it and how much of each
        let under = |k: usize| {
            let step = from[k] as f32 / to[k] as f32;
            let covers = move |i: usize| {
                let (a, b) = (i as f32 * step, ((i + 1) as f32 * step).min(from[k] as f32));
                (a as usize..b.ceil() as usize).map(move |at| (at, (b.min(at as f32 + 1.) - a.max(at as f32)) / step)).collect::<Vec<_>>()
            };
            (0..to[k]).map(covers).collect::<Vec<_>>()
        };
        let (across, down) = (under(0), under(1));
        let mut out = Vec::with_capacity(to[0] * to[1]);
        for rows in &down {
            for columns in &across {
                let mut sum = [0.; 5];
                for (y, a) in rows {
                    for (x, b) in columns {
                        let p = self.pixel(left + x, top + y);
                        sum = std::array::from_fn(|k| sum[k] + p[k] * a * b);
                    }
                }
                out.push(sum);
            }
        }
        out
    }

    /// All of it, this many pixels across. It isn't made bigger than it is.
    fn whole(&self, wide: usize) -> (Vec<Pixel>, [usize; 2]) {
        let size = self.size();
        let wide = wide.clamp(1, size[0]);
        let to = [wide, (wide * size[1]).div_ceil(size[0])];
        (self.part([0, 0], size, to), to)
    }
}

/// For the screen: multiplied by how solid it is.
pub fn finish(p: &Pixel) -> [u8; 4] {
    [p[0], p[1], p[2], p[3] * 255.].map(|v| v.round() as u8)
}

/// Pictures of the same size side by side, as a PNG.
pub fn png(all: &[Ready]) -> Vec<u8> {
    use image::ImageEncoder as _;
    let [wide, high] = all[0].1;
    // in here colors aren't multiplied by how solid they are
    let loose = |[r, g, b, a]: [u8; 4]| {
        let whole = |c: u8| (c as u32 * 255 / (a as u32).max(1)).min(255) as u8;
        [whole(r), whole(g), whole(b), a]
    };
    let rgba: Vec<u8> = (0..high).flat_map(|y| all.iter().flat_map(move |p| &p.0[y * wide..][..wide])).flat_map(|p| loose(*p)).collect();
    let mut out = vec![];
    let made = image::codecs::png::PngEncoder::new(&mut out).write_image(&rgba, (wide * all.len()) as u32, high as u32, image::ExtendedColorType::Rgba8);
    debug_assert!(made.is_ok());
    out
}

/// What's written once and large.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Word {
    /// The name after its m.
    Letters,
    Victory,
    Defeat,
    Versus,
}

impl Word {
    /// How high it is for each pixel across.
    pub fn shape(self) -> f32 {
        let [wide, high] = match self {
            Word::Letters => [923., 319.],
            Word::Victory => [755., 215.],
            Word::Defeat => [680., 179.],
            Word::Versus => [285., 170.],
        };
        high / wide
    }

    /// How much room there is on every side while something glints on it, for each pixel of its height.
    pub const ROOM: f32 = 0.25;

    /// This many pixels across. `lit` is how far a glint has gone over it: 0 is not at all, and at 1 it's gone.
    pub fn at(self, wide: usize, lit: f32) -> Ready {
        let (mut all, size) = match self {
            Word::Letters => open!("letters"),
            Word::Victory => open!("victory"),
            Word::Defeat => open!("defeat"),
            Word::Versus => open!("versus"),
        }
        .whole(wide);
        if lit <= 0. || lit >= 1. {
            return (all.iter().map(finish).collect(), size);
        }
        // the flash sticks out
        let more = (size[1] as f32 * Word::ROOM) as usize;
        let to = size.map(|k| k + 2 * more);
        let mut roomy = vec![[0.; 5]; to[0] * to[1]];
        for (y, row) in all.chunks_exact_mut(size[0]).enumerate() {
            roomy[(y + more) * to[0] + more..][..size[0]].copy_from_slice(row);
        }
        glint(&mut roomy, to[0], lit);
        (roomy.iter().map(finish).collect(), to)
    }
}

// These go with the numbers in art/make.py, art/ranks.py and art/levels.py.

/// How many pixels a tier's letter or a level's badge has on its sheet, and how many go in a row.
const RANK: [usize; 2] = [220, 200];
const COLUMNS: usize = 4;
const LEVEL_COLUMNS: usize = 5;
/// Where a letter is in its picture, for type of size 1: how wide and high the picture is, and how far down the
/// middle of the letter. There's more room above it than below, for the flames.
const BOX: [f32; 3] = [110. / 75., 100. / 75., 62. / 75.];
/// How many pictures of flames a second takes, and how many of lightning. Where there's both, one goes into the
/// other, or everything would be drawn that much more often.
pub const RATE: f64 = 12.;
pub const SPARKS: f64 = 6.;
/// In type smaller than this many pixels they're hard to make out, and drawn ones are better.
pub const LEAST: f32 = 18.;

/// What a tier's letter does over and over, and the better it is the more: in how many pictures, how many of them a
/// second takes, and for how many more it then rests at the first.
const fn moves(tier: Tier) -> (usize, f64, usize) {
    match tier {
        // it burns
        Tier::SPlus => (10, RATE, 0),
        // it glows, in time with the lightning around the creature
        Tier::S => (12, SPARKS, 0),
        // something glints on it now and then
        Tier::A => (10, RATE, 30),
        _ => (1, 1., 0),
    }
}

/// How many pictures there are of it that aren't the same.
pub const fn pictures(tier: Tier) -> usize {
    moves(tier).0
}

/// How many it takes until it starts over, and how many a second takes.
pub fn lap(tier: Tier) -> (usize, f64) {
    let (count, rate, rests) = moves(tier);
    (count + rests, rate)
}

/// Which one it is by then, and for how many seconds more. Without end if it keeps still.
pub fn at(tier: Tier, time: f64) -> (usize, f64) {
    let ((count, rate), more) = (lap(tier), pictures(tier));
    let now = (time.max(0.) * rate) % count as f64;
    match now as usize {
        _ if more == 1 => (0, f64::INFINITY),
        i if i < more => (i, (i as f64 + 1. - now) / rate),
        // it starts with the first too
        _ => (0, (count as f64 + 1. - now) / rate),
    }
}

/// Light goes over it from the left to the right, and flashes at the top right corner. `far` is how much of the way that is.
pub fn glint(all: &mut [Pixel], wide: usize, far: f32) {
    let high = (all.len() / wide) as f32;
    let place = |i: usize| [(i % wide) as f32, (i / wide) as f32];
    // it leans
    let along = |[x, y]: [f32; 2]| x + y * 0.5;
    let (mut from, mut to, mut corner) = (f32::MAX, f32::MIN, [f32::MIN, 0.]);
    for at in all.iter().enumerate().filter(|(_, p)| p[3] > 0.5).map(|(i, _)| place(i)) {
        (from, to) = (from.min(along(at)), to.max(along(at)));
        if at[0] - at[1] > corner[0] - corner[1] {
            corner = at;
        }
    }
    let half = high * 0.11;
    let now = from - half + (to - from + 2. * half) * far;
    let flash = (1. - (along(corner) - now).abs() / (half * 3.)).max(0.) * high * 0.3;
    for (i, p) in all.iter_mut().enumerate() {
        let at = place(i);
        let bright = (1.2 - (along(at) - now).abs() / half).clamp(0., 0.9);
        // a star of four points
        let [x, y] = [0, 1].map(|k| (at[k] - corner[k]).abs().sqrt());
        let star = (flash.sqrt() - x - y).clamp(0., 1.);
        let white = |p: f32, solid: f32| p + (solid - p) * bright;
        *p = [white(p[0], 255. * p[3]), white(p[1], 255. * p[3]), white(p[2], 255. * p[3]), p[3], p[4]];
        for (c, all) in p.iter_mut().zip([255., 255., 255., 1.]) {
            *c += (all - *c) * star;
        }
    }
}

pub struct Ranks(Picture);

impl Ranks {
    pub fn open() -> Ranks {
        Ranks(open!("ranks"))
    }

    /// The letter in type of this many pixels, and which picture of it.
    pub fn at(&self, tier: Tier, which: usize, size: f32) -> Ready {
        let to = [BOX[0], BOX[1]].map(|k| ((size * k).round() as usize).max(1));
        let to = [to[0].min(RANK[0]), to[1].min(RANK[1])];
        let part = |which: usize| self.0.part([which % COLUMNS * RANK[0], which / COLUMNS * RANK[1]], RANK, to);
        let more = pictures(tier);
        let which = if which < more { which } else { 0 };
        let mut all = part(match tier {
            Tier::SPlus if which > 0 => Tier::F as usize + which,
            _ => tier as usize,
        });
        if which > 0 && tier == Tier::S {
            // the last one on the sheet is as hot as it gets
            let hot = 0.5 - 0.5 * (which as f32 / more as f32 * std::f32::consts::TAU).cos();
            for (p, to) in all.iter_mut().zip(part(Tier::F as usize + pictures(Tier::SPlus))) {
                *p = std::array::from_fn(|k| p[k] + (to[k] - p[k]) * hot);
            }
        }
        if which > 0 && tier == Tier::A {
            glint(&mut all, to[0], which as f32 / more as f32);
        }
        (all.iter().map(finish).collect(), to)
    }
}

/// Where its picture goes, with the middle of the letter there: left, top, width and height.
pub fn rank_box(middle: [f32; 2], size: f32) -> [f32; 4] {
    [middle[0] - size * BOX[0] / 2., middle[1] - size * BOX[2], size * BOX[0], size * BOX[1]]
}

/// The badges for the levels of challenges, in the order of `challenges::LEVELS`.
pub struct Levels(Picture);

/// How wide one is for each pixel down, and how far down the middle of its stone is. Blades stick out above it.
pub const LEVEL: [f32; 2] = [RANK[0] as f32 / RANK[1] as f32, 0.6];

impl Levels {
    pub fn open() -> Levels {
        Levels(open!("levels"))
    }

    /// This many pixels high.
    pub fn at(&self, which: usize, high: usize) -> Ready {
        let high = high.clamp(1, RANK[1]);
        let to = [(high as f32 * LEVEL[0]).round() as usize, high];
        let part = self.0.part([which % LEVEL_COLUMNS * RANK[0], which / LEVEL_COLUMNS * RANK[1]], RANK, to);
        (part.iter().map(finish).collect(), to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_level_has_its_badge() {
        let levels = Levels::open();
        let count = crate::challenges::LEVELS.len();
        assert_eq!(levels.0.size(), [LEVEL_COLUMNS * RANK[0], count.div_ceil(LEVEL_COLUMNS) * RANK[1]]);
        let solid = |which: usize| {
            let (pixels, [wide, high]) = levels.at(which, 100);
            assert_eq!((pixels.len(), wide, high), (11_000, 110, 100));
            // nothing sticks out of its picture, and the stone is where it says
            assert!((0..wide).all(|x| pixels[x][3] < 40) && (0..high).all(|y| pixels[y * wide][3] < 90 && pixels[(y + 1) * wide - 1][3] < 90), "{which}");
            assert_eq!(pixels[(LEVEL[1] * 100.) as usize * wide + wide / 2][3], 255);
            pixels.iter().filter(|p| p[3] > 128).count()
        };
        // from silver on there's more to every one than to the last
        let all: Vec<usize> = (0..count).map(solid).collect();
        assert!(all[2..].windows(2).all(|w| w[0] < w[1]), "{all:?}");
    }

    #[test]
    fn a_part_is_averaged() {
        let p = Picture { wide: 4, colors: [10, 20, 30].repeat(8), rest: vec![255, 255, 0, 0, 255, 255, 0, 0], each: 1 };
        // the right half isn't there, and doesn't darken the edge either
        let half = p.part([0, 0], [4, 2], [2, 1]);
        assert_eq!(half, [[10., 20., 30., 1., 0.], [0.; 5]]);
        let third = p.part([0, 0], [3, 2], [1, 1]);
        assert!((third[0][3] - 2. / 3.).abs() < 1e-6 && (third[0][0] / third[0][3] - 10.).abs() < 1e-4);
        assert_eq!(p.part([2, 0], [2, 2], [2, 2]), [[0.; 5]; 4]);
    }

    #[test]
    fn words_have_the_shape_they_say() {
        for word in [Word::Letters, Word::Victory, Word::Defeat, Word::Versus] {
            let (pixels, [wide, high]) = word.at(9_999, 0.);
            assert_eq!(pixels.len(), wide * high);
            assert!((high as f32 / wide as f32 - word.shape()).abs() < 0.002, "{word:?} is {wide} x {high}");
            let [wide, high] = word.at(100, 1.).1;
            assert_eq!((wide, word.at(100, 0.5).1), (100, [wide, high].map(|k| k + high / 4 * 2)));
        }
    }

    /// Red, green and blue of the solid part of a letter, on average, and where that is.
    fn look(ranks: &Ranks, tier: Tier, flicker: usize) -> ([f32; 3], [f32; 4]) {
        let (pixels, [wide, high]) = ranks.at(tier, flicker, 75.);
        assert_eq!([wide, high], [110, 100]);
        let there: Vec<_> = pixels.iter().enumerate().filter(|(_, p)| p[3] > 128).map(|(i, p)| (i % wide, i / wide, p)).collect();
        let mean = |k: usize| there.iter().map(|p| p.2[k] as f32).sum::<f32>() / there.len() as f32;
        let end = |f: fn(f32, f32) -> f32, at: fn(&(usize, usize, &[u8; 4])) -> usize| there.iter().map(|p| at(p) as f32).reduce(f).unwrap();
        ([mean(0), mean(1), mean(2)], [end(f32::min, |p| p.0), end(f32::min, |p| p.1), end(f32::max, |p| p.0), end(f32::max, |p| p.1)])
    }

    #[test]
    fn every_tier_has_its_letter_in_its_color() {
        let ranks = Ranks::open();
        assert_eq!(ranks.0.size(), [COLUMNS * RANK[0], (7 + pictures(Tier::SPlus)).div_ceil(COLUMNS) * RANK[1]]);
        for tier in [Tier::S, Tier::A, Tier::B, Tier::C, Tier::D, Tier::F] {
            let ([r, g, b], [left, top, right, bottom]) = look(&ranks, tier, 0);
            let fits = match tier {
                Tier::B => g > r && r > b,
                Tier::C => b > g && g > r,
                Tier::D => (r - b).abs() < 40.,
                Tier::F => r > g + 60. && r > b + 60.,
                _ => r > g && g >= b,
            };
            assert!(fits, "{tier:?} is {r:.0} {g:.0} {b:.0}");
            // in the middle, and as high as the drawn one: a capital and the edge under it
            assert!(((left + right) / 2. - 54.5).abs() < 3. && ((top + bottom) / 2. - 62.).abs() < 3., "{tier:?} {left} {top} {right} {bottom}");
            assert!((bottom - top - 0.745 * 75.).abs() < 5., "{tier:?} is {} high", bottom - top);
        }
        // the flames are above it, and never the same twice
        let burns: Vec<_> = (0..pictures(Tier::SPlus)).map(|i| ranks.at(Tier::SPlus, i, 75.).0).collect();
        assert!(burns.iter().enumerate().all(|(i, a)| burns[..i].iter().all(|b| a != b)));
        assert!(look(&ranks, Tier::SPlus, 0).1[1] < look(&ranks, Tier::S, 0).1[1] - 10.);
    }

    #[test]
    fn the_better_ones_move() {
        let ranks = Ranks::open();
        let light = |tier, which| ranks.at(tier, which, 75.).0.iter().map(|p| p[..3].iter().map(|c| *c as u32).sum::<u32>()).sum::<u32>();
        // B and below keep still
        for tier in [Tier::B, Tier::C, Tier::D, Tier::F] {
            assert_eq!((lap(tier).0, at(tier, 7.3)), (1, (0, f64::INFINITY)));
            assert_eq!(ranks.at(tier, 0, 20.), ranks.at(tier, 7, 20.));
        }
        // it glints on A for less than a second, and that's over for longer than it took
        let (count, rate) = lap(Tier::A);
        assert!(pictures(Tier::A) as f64 / rate < 1. && count > 3 * pictures(Tier::A));
        assert!((1..pictures(Tier::A)).all(|i| light(Tier::A, i) > light(Tier::A, 0)) && light(Tier::A, count - 1) == light(Tier::A, 0));
        // S goes up to its hottest and back
        let glows: Vec<_> = (0..=12).map(|i| light(Tier::S, i)).collect();
        assert!(glows[..7].windows(2).all(|w| w[0] < w[1]) && glows[6..].windows(2).all(|w| w[0] > w[1]), "{glows:?}");
        // in step with the creature beside it, or a badge would need many more pictures
        for tier in Tier::ALL {
            let (all, rate) = crate::face::Face { mood: crate::face::mood(tier, 0.5), ..Default::default() }.loops();
            assert!(lap(tier).0 % all.len() == 0 && (all.len() == 1 || rate == lap(tier).1), "{tier:?}");
        }
    }

    #[test]
    fn a_picture_stays_until_the_next() {
        for tier in [Tier::SPlus, Tier::S, Tier::A] {
            let (count, rate) = lap(tier);
            let (mut time, mut seen) = (0.001, vec![]);
            while time < count as f64 / rate {
                let (which, more) = at(tier, time);
                seen.push(which);
                assert!(more > 0. && at(tier, time + more * 0.99).0 == which && at(tier, time + more + 1e-6).0 != which, "{tier:?} {time}");
                time += more + 1e-6;
            }
            assert_eq!(seen, if tier == Tier::A { (0..pictures(tier)).chain([0]).collect() } else { (0..count).collect::<Vec<_>>() });
        }
    }
}
