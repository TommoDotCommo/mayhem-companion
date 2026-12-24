//! The face on everything: a furry m whose arches are its eyebrows. The scripts in `art` make its
//! pictures, from nay to aye, with blank eyes. Here one is brought to size and its pupils go in. The better
//! something is, the more there is to see: its color comes back, its hair stands up, there's lightning
//! around it, and at the top it's on fire.

use crate::art::{open, Picture, Pixel, RATE, SPARKS};
use crate::model::Tier;
use std::sync::{Arc, Mutex};

/// What the app is, wherever somebody may only know its name.
pub const TAGLINE: &str = "Your ARAM: Mayhem sidekick";
/// What the sticker under the name says in the window, one after the other. Those that begin with a
/// small letter read on from "mayhaps".
pub const LINES: [&str; 16] = [
    TAGLINE,
    "you'll win more ARAM: Mayhem",
    "buy anti-heal",
    "it was the augments",
    "Method to the Mayhem",
    "reroll that one",
    "wait for your team",
    "hit the turret",
    "don't follow that snowball",
    "ARAM: Mayhem, sort of solved",
    "pick a tank this time",
    "dodge the next hook",
    "share the heal relics",
    "read the card first",
    "it's a skill issue",
    "one more game",
];
/// What it says when it's clicked over and over, and its mood then.
pub const POKED: [(&str, f64); 4] = [("what?", 0.5), ("stop poking me", 0.25), ("last warning", 0.06), ("that's it", 1.)];
/// What it hangs on, what's written there, and `rays` on it.
pub const YELLOW: [u8; 3] = [0xff, 0xc8, 0x14];
pub const INK: [u8; 3] = [0x1d, 0x0a, 0x45];
pub const LIGHT: [u8; 3] = [0xff, 0xdd, 0x5c];

/// Everything is set in Bricolage Grotesque (OFL), as on the banner: in the window, over the game and on
/// the page for OBS. The first is for titles and numbers, the others for names and for the rest.
/// `art/font.py` makes them.
pub const FONT: &[u8] = include_bytes!("../assets/fonts/BricolageGrotesque-ExtraBold.ttf");
pub const SEMI: &[u8] = include_bytes!("../assets/fonts/BricolageGrotesque-SemiBold.ttf");
pub const MEDIUM: &[u8] = include_bytes!("../assets/fonts/BricolageGrotesque-Medium.ttf");
pub const FONT_NAME: &str = "Bricolage Grotesque";

type Point = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    /// 0 is nay, a half is mayhaps, `AYE` is aye, and at 1 its hair is on fire.
    pub mood: f64,
    /// Where it looks: across and down, no more than 1 from the middle.
    pub gaze: Point,
    /// Then the other two don't matter.
    pub asleep: bool,
}

/// As on the icon.
impl Default for Face {
    fn default() -> Self {
        Face { mood: 0.5, gaze: [1., 0.05], asleep: false }
    }
}

/// What it makes of a card or a champion. That goes by the letter it's shown beside. How good it is,
/// from 0 to 1, only tells it from others in the same tier.
pub fn mood(tier: Tier, good: f64) -> f64 {
    let (least, most) = match tier {
        Tier::SPlus => (1., 1.),
        Tier::S => (AYE, AYE + 0.02),
        Tier::A => (0.66, 0.78),
        Tier::B => (0.47, 0.6),
        Tier::C => (0.29, 0.41),
        Tier::D => (0.1, 0.24),
        Tier::F => (0., 0.06),
    };
    good.clamp(least, most)
}

/// How good a win rate this far from average is. Five points either way is all it takes.
pub fn good(delta: f64) -> f64 {
    (0.5 + delta / 0.1).clamp(0., 1.)
}

/// What it makes of a card that was dealt this many seconds ago, and how far it's off the ground, in widths of
/// it: it has a look, makes up its mind, and jumps if that's good.
pub fn reacts(mood: f64, age: f64) -> (f64, f64) {
    let part = ((age - 0.15) / 0.25).clamp(0., 1.);
    let up = ((age - 0.2) / (REACTS - 0.2)).clamp(0., 1.);
    let start = Face::default().mood;
    (start + (mood - start) * (1. - (1. - part).powi(3)), (mood - 0.6).max(0.) * up * (1. - up) * 4. * 0.5)
}
/// How long that takes.
pub const REACTS: f64 = 0.6;

/// How bright the light behind it is, from 0 to 1. There's none for what's below B.
pub fn glow(mood: f64) -> f32 {
    ((mood - 0.36) / 0.52).clamp(0., 1.) as f32
}

// These say how the pictures were made, so they go with the numbers in art/make.py and art/creature.py.

/// Pixels across a face on the sheet, how many moods are on it and how many go in a row. The one
/// after the moods is asleep. Then there are more pictures of the two moods that don't keep still.
pub const SIDE: usize = 320;
const MOODS: usize = 17;
const COLUMNS: usize = 6;
const CELLS: usize = 30;
/// At this mood its eyes are wide open and there's lightning around it. At 1 they pop out and it's on fire.
pub const AYE: f64 = 7. / 8.;
const CHARGED: usize = 14;
const ABLAZE: usize = MOODS - 1;
/// Those pictures in turn, and how many of them a second takes.
const CRACKLE: ([usize; 4], f64) = ([CHARGED, 19, 18, 20], SPARKS);
const FLICKER: ([usize; 10], f64) = ([ABLAZE, 21, 22, 23, 24, 25, 26, 27, 28, 29], RATE);
/// What's in a picture, on a drawing where the m is 100 wide: left, top and width. From this mood on its hair
/// needs more, but it stands in the same place.
const UP: usize = 11;
const FRAME: [f64; 3] = [-3.5, -3., 107.];
const WIDER: [f64; 3] = [-21., -38., 142.];

/// Which mood a picture on the sheet is of.
fn stage(which: usize) -> usize {
    match which {
        _ if CRACKLE.0.contains(&which) => CHARGED,
        _ if FLICKER.0.contains(&which) => ABLAZE,
        _ => which,
    }
}

fn frame(which: usize) -> [f64; 3] {
    if stage(which) >= UP && which != MOODS { WIDER } else { FRAME }
}

/// How many times as wide as an ordinary one a picture on the sheet has to be for the m to be as big.
fn room(which: usize) -> f64 {
    frame(which)[2] / FRAME[2]
}

/// The left and the right eye of a face on the sheet: where they are and how far they reach, in widths of
/// that picture. Then how big their pupils are, in degrees.
fn eyes(which: usize) -> ([(Point, f64); 2], f64) {
    const OPEN: ([[f64; 3]; 2], f64) = ([[30.5, 59., 17.4], [69.5, 59., 17.4]], 35.);
    const AWAKE: ([[f64; 3]; 2], f64) = ([[30., 58., 19.5], [70., 58., 19.5]], 33.);
    const AGOG: ([[f64; 3]; 2], f64) = ([[25.5, 57., 27.], [72.5, 60., 23.]], 18.);
    let stage = stage(which);
    let (both, pupil) = match stage {
        CHARGED..=ABLAZE => {
            let part = (stage - CHARGED) as f64 / (ABLAZE - CHARGED) as f64;
            let mix = |a: f64, b: f64| a + (b - a) * part;
            (std::array::from_fn(|i| std::array::from_fn(|k| mix(AWAKE.0[i][k], AGOG.0[i][k]))), mix(AWAKE.1, AGOG.1))
        }
        _ => OPEN,
    };
    let [left, top, wide] = frame(which);
    (both.map(|[x, y, r]| ([(x - left) / wide, (y - top) / wide], r / wide)), pupil)
}
/// How far its feet are from the bottom of an ordinary picture, in widths of that.
pub const FEET: f32 = 4.5 / 107.;
/// The rest of the word, beside a face 1 across: left, top, width and height.
pub const LETTERS: [f32; 4] = [105. / 107., 2. / 107., 384.5 / 107., 133. / 107.];

/// One picture at one size, its eyes still blank.
pub struct Blank {
    which: usize,
    size: usize,
    /// Red, green and blue multiplied by how solid it is, then that, then how much of it is eye.
    pixels: Vec<[u8; 5]>,
}

/// Once somebody has needed it.
static SHEET: Mutex<Option<Arc<Picture>>> = Mutex::new(None);

fn sheet() -> Arc<Picture> {
    SHEET.lock().unwrap().get_or_insert_with(|| Arc::new(open!("faces"))).clone()
}

/// It's 15 MB. The window keeps it, as it needs many sizes. The service has what it needs after a moment.
pub fn let_go() {
    *SHEET.lock().unwrap() = None;
}

impl Blank {
    /// `which` is a picture's number on the sheet, and `size` how wide an ordinary one is: some have `room` for
    /// more. They aren't made bigger than they are on the sheet.
    fn from(sheet: &Picture, which: usize, size: usize) -> Blank {
        let size = ((size as f64 * room(which)).round() as usize).clamp(1, SIDE);
        let part = sheet.part([which % COLUMNS * SIDE, which / COLUMNS * SIDE], [SIDE; 2], [size; 2]);
        let small = |p: &Pixel| [p[0], p[1], p[2], p[3] * 255., p[4] * 255.].map(|v| v.round() as u8);
        Blank { which, size, pixels: part.iter().map(small).collect() }
    }

    pub fn new(which: usize, size: usize) -> Blank {
        Blank::from(&sheet(), which, size)
    }

    /// Every one of them at one size.
    pub fn all(size: usize) -> Vec<Blank> {
        let sheet = sheet();
        (0..CELLS).map(|which| Blank::from(&sheet, which, size)).collect()
    }

    pub fn size(&self) -> usize {
        self.size
    }

    /// Its picture, looking there. Pixels are as in `Ready`.
    pub fn looking(&self, gaze: Point) -> Vec<[u8; 4]> {
        // The eyes are balls. This is the way they point, y going up and z towards you.
        let [x, y] = [gaze[0] * 0.56, gaze[1] * -0.56];
        let way = [x, y, (1. - x * x - y * y).max(0.).sqrt()];
        let (eyes, pupil) = eyes(self.which);
        let (reach, edge) = (pupil.to_radians().sin(), pupil.to_radians().cos());
        // the light stays above, whatever they look at
        let glint = [x * 0.55 + 0.157 * reach, y * 0.55 + 0.497 * reach];
        /// Each pixel is looked at in this many places across and down.
        const FINE: usize = 4;
        let mut out: Vec<[u8; 4]> = self.pixels.iter().map(|p| [p[0], p[1], p[2], p[3]]).collect();
        for (i, p) in self.pixels.iter().enumerate().filter(|(_, p)| p[4] > 0) {
            let (mut black, mut white) = (0, 0);
            for n in 0..FINE * FINE {
                let place = |at: usize, n: usize| (at as f64 + (n as f64 + 0.5) / FINE as f64) / self.size as f64;
                let [px, py] = [place(i % self.size, n % FINE), place(i / self.size, n / FINE)];
                let (at, eye) = eyes[usize::from(px > 0.5)];
                let [a, b] = [(px - at[0]) / eye, (at[1] - py) / eye];
                let c = (1. - a * a - b * b).max(0.).sqrt();
                if a * way[0] + b * way[1] + c * way[2] > edge {
                    black += 1;
                    white += usize::from((a - glint[0]).hypot(b - glint[1]) < 0.218 * reach);
                }
            }
            let (solid, eye) = (p[3] as f32 / 255., p[4] as f32 / 255.);
            for (k, c) in out[i][..3].iter_mut().enumerate() {
                let mix = |c: f32, ink: f32, n: usize| c + (ink * solid - c) * eye * n as f32 / (FINE * FINE) as f32;
                *c = mix(mix(*c as f32, [18., 12., 34.][k], black), 255., white).round() as u8;
            }
        }
        out
    }
}

impl Face {
    /// Its number on the sheet.
    pub fn which(&self) -> usize {
        if self.asleep {
            MOODS
        } else {
            (self.mood.clamp(0., 1.) * (MOODS - 1) as f64).round() as usize
        }
    }

    /// All of its pictures, and how many of them a second takes. Most moods have one.
    pub fn loops(&self) -> (&'static [usize], f64) {
        const STILL: [usize; MOODS + 1] = {
            let mut all = [0; MOODS + 1];
            let mut i = 0;
            while i <= MOODS {
                all[i] = i;
                i += 1;
            }
            all
        };
        match self.which() {
            CHARGED => (&CRACKLE.0, CRACKLE.1),
            ABLAZE => (&FLICKER.0, FLICKER.1),
            which => (&STILL[which..=which], 0.),
        }
    }

    /// Whether it keeps still.
    pub fn still(&self) -> bool {
        self.loops().0.len() == 1
    }

    /// Its number on the sheet at some time, in seconds.
    pub fn at(&self, time: f64) -> usize {
        let (all, rate) = self.loops();
        all[(time.max(0.) * rate) as usize % all.len()]
    }

    /// How many times as wide as an ordinary one its picture is. The rest is above it and on both sides, as
    /// it still stands in the same place.
    pub fn room(&self) -> f32 {
        room(self.which()) as f32
    }

    /// All of its pictures side by side as a PNG with nothing behind them, for one this many pixels across.
    pub fn png(&self, size: usize) -> Vec<u8> {
        let one = |which: &usize| Blank::new(*which, size);
        crate::art::png(&self.loops().0.iter().map(one).map(|b| (b.looking(self.gaze), [b.size(); 2])).collect::<Vec<_>>())
    }
}

/// A box's outline, clockwise. That's its left, top, right and bottom, and how round its corners are: the top
/// left one, the top right one, the bottom right one and the bottom left one.
pub fn outline([left, top, right, bottom]: [f32; 4], round: [f32; 4]) -> Vec<[f32; 2]> {
    let [a, b, c, d] = round;
    let corners = [(left + a, top + a, a, 180.), (right - b, top + b, b, 270.), (right - c, bottom - c, c, 0.), (left + d, bottom - d, d, 90.)];
    let corner = |(x, y, round, from): (f32, f32, f32, f32)| {
        let steps = if round > 0. { 6 } else { 0 };
        (0..=steps).map(move |i| (from + i as f32 * 15f32).to_radians().sin_cos()).map(move |(sin, cos)| [x + round * cos, y + round * sin])
    };
    corners.into_iter().flat_map(corner).collect()
}

/// The light behind it: every other one of the wedges around `middle`, as far as the edge of a shape that has
/// no dents and goes around clockwise. `turn` is how far they've turned, in wedges.
pub fn rays(middle: [f32; 2], edge: &[[f32; 2]], turn: f32) -> Vec<Vec<[f32; 2]>> {
    const RAYS: usize = 15;
    let far = 4. * edge.iter().map(|p| (p[0] - middle[0]).hypot(p[1] - middle[1])).fold(1., f32::max);
    let wedge = |i: usize| {
        let way = |k: f32| {
            let (sin, cos) = ((i as f32 + k + turn) * std::f32::consts::TAU / RAYS as f32).sin_cos();
            [middle[0] + far * cos, middle[1] + far * sin]
        };
        within(vec![middle, way(0.), way(0.5)], edge)
    };
    (0..RAYS).map(wedge).filter(|w| w.len() > 2).collect()
}

/// The part of a shape that's inside another. Neither has dents, and the other goes around clockwise.
fn within(mut shape: Vec<[f32; 2]>, edge: &[[f32; 2]]) -> Vec<[f32; 2]> {
    for (i, a) in edge.iter().enumerate() {
        let b = edge[(i + 1) % edge.len()];
        // how far a point is on the inside of this line
        let depth = |p: [f32; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        let mut kept = vec![];
        for (k, p) in shape.iter().enumerate() {
            let q = shape[(k + 1) % shape.len()];
            let (here, there) = (depth(*p), depth(q));
            if here >= 0. {
                kept.push(*p);
            }
            if (here >= 0.) != (there >= 0.) {
                let part = here / (here - there);
                kept.push([p[0] + (q[0] - p[0]) * part, p[1] + (q[1] - p[1]) * part]);
            }
        }
        shape = kept;
    }
    shape
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: usize = 107;
    const TIERS: [Tier; 7] = [Tier::F, Tier::D, Tier::C, Tier::B, Tier::A, Tier::S, Tier::SPlus];
    /// One that would be `SIZE` across, and how wide it is with the room it needs.
    fn picture(face: Face) -> (Vec<[u8; 4]>, usize) {
        let blank = Blank::new(face.which(), SIZE);
        (blank.looking(face.gaze), blank.size())
    }
    fn of(mood: f64) -> Face {
        Face { mood, ..Default::default() }
    }
    /// Where the pixels like this are, on average, and how many.
    fn middle((of, wide): &(Vec<[u8; 4]>, usize), like: impl Fn([u8; 4]) -> bool) -> (f64, f64, usize) {
        let at: Vec<_> = of.iter().enumerate().filter(|(_, p)| like(**p)).map(|(i, _)| (i % wide, i / wide)).collect();
        let mean = |f: fn(&(usize, usize)) -> usize| at.iter().map(f).sum::<usize>() as f64 / at.len().max(1) as f64;
        (mean(|p| p.0), mean(|p| p.1), at.len())
    }
    fn dark([r, g, b, a]: [u8; 4]) -> bool {
        a > 250 && r < 60 && g < 60 && b < 60
    }
    /// The fur has next to no green in it, and the eyes are a little darker under a lid.
    fn white([_, g, _, a]: [u8; 4]) -> bool {
        a > 250 && g > 190
    }
    /// What only its hair and what's around it have: pink spikes, blue ones with lightning, and fire.
    fn pink([r, g, b, a]: [u8; 4]) -> bool {
        a > 200 && r > 220 && g < 150 && b > 120
    }
    fn blue([r, g, b, a]: [u8; 4]) -> bool {
        a > 200 && r < 160 && g > 140 && b > 200
    }
    fn orange([r, g, b, a]: [u8; 4]) -> bool {
        a > 200 && r > 230 && g > 70 && g < 200 && b < 110
    }

    #[test]
    fn eyebrows_go_up_as_the_odds_do() {
        let tops = |mood: f64| {
            let (p, wide) = picture(of(mood));
            assert_eq!(wide, SIZE);
            // the first row with fur in it, left of the middle and right of it
            [5..SIZE / 2 - 12, SIZE / 2 + 12..SIZE - 5].map(|half| (0..SIZE).find(|y| half.clone().any(|x| p[y * SIZE + x][3] > 128)).unwrap())
        };
        let [nay, mayhaps] = [0., 0.5].map(tops);
        assert!(nay[0] > 24 && nay[1] > 24, "both down: {nay:?}");
        assert!(mayhaps[0] > 24 && mayhaps[1] < 12, "one up: {mayhaps:?}");
    }

    #[test]
    fn better_tiers_excite_it_more() {
        assert_eq!([good(-0.2), good(-0.05), good(0.), good(0.05), good(0.2)], [0., 0., 0.5, 1., 1.]);
        // whatever else there is to say about them, and it shows
        let which = |tier, good| of(mood(tier, good)).which();
        for two in TIERS.windows(2) {
            assert!(which(two[0], 1.) < which(two[1], 0.), "{two:?}");
            assert!(glow(mood(two[0], 1.)) <= glow(mood(two[1], 0.)), "{two:?}");
        }
        assert_eq!((glow(mood(Tier::D, 1.)), glow(mood(Tier::SPlus, 0.))), (0., 1.));
        assert!(which(Tier::B, 0.4) < which(Tier::B, 0.6));
        // wide open for S, and more than that for S+: next to an ordinary face, how much is eye and how much could be
        let open = |tier| {
            let which = which(tier, 0.9);
            let whole: f64 = eyes(which).0.iter().map(|(_, r)| std::f64::consts::PI * (r * room(which)).powi(2)).sum();
            let blank = Blank::new(which, SIZE);
            (blank.pixels.iter().map(|p| p[4] as f64 / 255.).sum::<f64>() / (SIZE * SIZE) as f64, whole)
        };
        let [(a, _), (s, whole), (more, popped)] = [Tier::A, Tier::S, Tier::SPlus].map(open);
        assert!(a < s && s > whole * 0.93 && more > popped * 0.93 && more > s * 1.5, "{a} {s} of {whole}, {more} of {popped}");
    }

    #[test]
    fn every_tier_has_more_going_on_than_the_one_below() {
        // how much color there is in its fur
        let color = |tier| {
            let (p, _) = picture(of(mood(tier, 0.5)));
            let fur: Vec<_> = p.iter().filter(|p| p[3] > 250 && p[2] > p[1] && !white(**p) && !dark(**p)).collect();
            fur.iter().map(|p| 1. - p[1] as f64 / p[2] as f64).sum::<f64>() / fur.len() as f64
        };
        let [f, d, c, b] = [Tier::F, Tier::D, Tier::C, Tier::B].map(color);
        assert!(f + 0.05 < d && d + 0.05 < c && c < b, "{f:.2} {d:.2} {c:.2} {b:.2}");
        // then its hair stands up, gets charged, and is on fire
        for tier in TIERS {
            let face = of(mood(tier, 0.5));
            let shown = picture(face);
            assert_eq!(shown.1, (SIZE as f32 * face.room()).round() as usize);
            let much = [pink as fn([u8; 4]) -> bool, blue, orange].map(|like| middle(&shown, like).2);
            let want = match tier {
                Tier::A => much[0] > 150 && much[1] < 5 && much[2] < 60,
                Tier::S => much[1] > 200 && much[0] < 20 && much[2] < 5,
                Tier::SPlus => much[2] > 200,
                _ => much.iter().sum::<usize>() < 5,
            };
            assert!(want, "{tier:?} {much:?}");
            assert_eq!(face.still(), !matches!(tier, Tier::S | Tier::SPlus));
        }
    }

    #[test]
    fn it_stands_in_the_same_place_with_or_without_hair() {
        let feet = |mood| {
            let (p, wide) = picture(of(mood));
            let row = |up: usize| p[(wide - up) * wide..][..wide].iter().filter(|p| p[3] > 128).count();
            ((1..wide).find(|up| row(*up) > 0).unwrap(), row(12))
        };
        let plain = feet(0.5);
        for mood in [0.72, AYE, 1.] {
            let hairy = feet(mood);
            assert!(plain.0.abs_diff(hairy.0) <= 1 && plain.1.abs_diff(hairy.1) <= 6, "{mood}: {plain:?} {hairy:?}");
        }
    }

    #[test]
    fn lightning_and_flames_go_on_and_the_rest_keeps_still() {
        assert_eq!([0., 0.1, 7.3].map(|t| of(0.5).at(t)), [8; 3]);
        assert_eq!([0., 1.].map(|t| Face { asleep: true, ..of(1.) }.at(t)), [MOODS; 2]);
        for mood in [AYE, 1.] {
            let face = of(mood);
            let (all, rate) = face.loops();
            let seen: Vec<_> = (0..all.len() * 2).map(|i| face.at((i as f64 + 0.5) / rate)).collect();
            assert_eq!(seen, all.repeat(2));
            // all of them have the same eyes, and something else around them
            let looks: Vec<_> = all.iter().map(|which| Blank::new(*which, SIZE)).collect();
            let eye = |b: &Blank| b.pixels.iter().map(|p| p[4] as f64 / 255.).sum::<f64>();
            assert!(looks.iter().all(|b| b.size() == looks[0].size() && (eye(b) / eye(&looks[0]) - 1.).abs() < 0.02));
            assert!(looks.windows(2).all(|two| two[0].pixels.iter().zip(&two[1].pixels).filter(|(a, b)| a[3].abs_diff(b[3]) > 100).count() > 60));
            let strip = image::load_from_memory(&face.png(100)).unwrap();
            assert_eq!((strip.width(), strip.height()), (133 * all.len() as u32, 133));
        }
    }

    #[test]
    fn it_makes_up_its_mind_and_jumps_when_its_good() {
        for goal in [0., 0.5, 0.72, 1.] {
            assert_eq!((reacts(goal, 0.), reacts(goal, REACTS)), ((0.5, 0.), (goal, 0.)));
            let high = (0..=60).map(|i| reacts(goal, i as f64 / 100.).1).fold(0., f64::max);
            assert!(if goal > 0.6 { high > 0.05 && high <= 0.21 } else { high == 0. }, "{goal}: {high}");
        }
        assert!(reacts(1., 0.3).0 > 0.7);
    }

    #[test]
    fn rays_stay_in_their_box() {
        let area = |shape: &Vec<[f32; 2]>| (0..shape.len()).map(|i| (shape[i], shape[(i + 1) % shape.len()])).map(|(a, b)| (a[0] * b[1] - b[0] * a[1]) / 2.).sum::<f32>();
        let edge = outline([10., 5., 210., 65.], [8., 8., 0., 0.]);
        assert!((area(&edge) / (200. * 60.) - 1.).abs() < 0.01 && edge.contains(&[210., 65.]) && edge.contains(&[10., 65.]));
        for turn in [0., 0.3] {
            let all = rays([60., 50.], &edge, turn);
            assert_eq!(all.len(), 15);
            assert!(all.iter().flatten().all(|p| p[0] > 9.99 && p[0] < 210.01 && p[1] > 4.99 && p[1] < 65.01), "{all:?}");
            // every other wedge is about half of it
            let half = all.iter().map(area).sum::<f32>() / (200. * 60.);
            assert!(all.iter().all(|s| area(s) > 0.) && (0.4..0.6).contains(&half), "{half}");
            // and nothing's outside the round corners
            let past = |p: &[f32; 2]| (p[0] - p[0].clamp(18., 202.)).hypot((p[1] - 13.).min(0.));
            assert!(all.iter().flatten().all(|p| past(p) < 8.01), "{all:?}");
        }
        // from somewhere else, only those that reach it
        let below = rays([110., 400.], &edge, 0.);
        assert!(!below.is_empty() && below.len() < 5);
    }

    #[test]
    fn it_looks_where_told_and_sleeps() {
        let look = |gaze| middle(&picture(Face { gaze, ..of(1.) }), dark);
        let (ahead, right, down) = (look([0., 0.]), look([1., 0.]), look([0., 1.]));
        assert!(right.0 - ahead.0 > 5. && (right.1 - ahead.1).abs() < 1.5, "{ahead:?} {right:?}");
        assert!(down.1 - ahead.1 > 5. && (down.0 - ahead.0).abs() < 1.5, "{ahead:?} {down:?}");
        assert!(right.2 * 2 > ahead.2, "most of a pupil shows from the side");
        let open = |face: Face| Blank::new(face.which(), SIZE).pixels.iter().map(|p| p[4] as f64 / 255.).sum::<f64>();
        assert_eq!(open(Face { asleep: true, ..Default::default() }), 0.);
        let [nay, aye] = [0., 1.].map(|mood| open(of(mood)));
        assert!(nay > 300. && aye > nay * 1.6, "{nay} {aye}");
    }

    #[test]
    fn nothing_is_cut_off_and_every_size_has_eyes() {
        assert_eq!(sheet().size(), [COLUMNS * SIDE, CELLS.div_ceil(COLUMNS) * SIDE]);
        for which in 0..CELLS {
            let whole = Blank::new(which, SIDE);
            let rim = (0..SIDE).flat_map(|i| [i, i * SIDE, i * SIDE + SIDE - 1, (SIDE - 1) * SIDE + i]);
            let most = rim.map(|i| whole.pixels[i][3]).max().unwrap();
            assert!(most < 50, "{which} touches the edge: {most}");
        }
        for size in [42, 53, 63, 84, 150, 225] {
            let p = Blank::new(MOODS / 2, size).looking(Face::default().gaze);
            assert_eq!(p.len(), size * size);
            let part = |like: fn([u8; 4]) -> bool| p.iter().filter(|p| like(**p)).count() as f64 / p.len() as f64;
            assert!(part(white) > 0.04 && part(dark) > 0.015, "{size}: {} white, {} dark", part(white), part(dark));
        }
        assert_eq!(Blank::new(0, 4 * SIDE).size(), SIDE);
        assert!((crate::art::Word::Letters.shape() - LETTERS[3] / LETTERS[2]).abs() < 0.001);
        let made = image::load_from_memory(&Face::default().png(150)).unwrap().into_rgba8();
        assert_eq!((made.dimensions(), made.get_pixel(0, 0).0[3]), ((150, 150), 0));
        assert!(made.pixels().any(|p| p.0 == [255; 4]), "the white of an eye");
    }
}
