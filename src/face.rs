//! The face on everything: a furry m whose arches are its eyebrows. The scripts in `art` make its
//! pictures, from nay to aye, with blank eyes. Here one is brought to size and its pupils go in.

use std::sync::OnceLock;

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
/// What it hangs on, and what's written there.
pub const YELLOW: [u8; 3] = [0xff, 0xc8, 0x14];
pub const INK: [u8; 3] = [0x2a, 0x0f, 0x5c];

/// Titles and numbers are set in this, in the window, over the game and on the page for OBS:
/// Bricolage Grotesque (OFL), as on the banner. `art/font.py` makes it.
pub const FONT: &[u8] = include_bytes!("../assets/fonts/BricolageGrotesque-ExtraBold.ttf");
pub const FONT_NAME: &str = "Bricolage Grotesque";

type Point = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    /// 0 is nay, a half is mayhaps, 1 is aye.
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

/// What it makes of a win rate this far from average. Five points either way is all it takes.
pub fn mood(delta: f64) -> f64 {
    (0.5 + delta / 0.1).clamp(0., 1.)
}

// These say how the pictures were made, so they go with the numbers in art/make.py and art/creature.py.

/// Pixels across a face on the sheet, how many moods are on it and how many go in a row. The one
/// after the moods is asleep.
pub const SIDE: usize = 320;
const MOODS: usize = 17;
const COLUMNS: usize = 6;
/// Where the eyes are and how far they reach, in face widths.
const EYES: [Point; 2] = [[34. / 107., 62. / 107.], [73. / 107., 62. / 107.]];
const EYE: f64 = 17.4 / 107.;
/// The rest of the word, beside a face 1 across: left, top, width and height.
pub const LETTERS: [f32; 4] = [105. / 107., 2. / 107., 384.5 / 107., 133. / 107.];

/// Red, green and blue multiplied by how solid the pixel is, then that, then how much of it is eye.
type Pixel = [f32; 5];

struct Picture {
    wide: usize,
    colors: Vec<u8>,
    /// How much is eye and how solid it is, or only the last.
    rest: Vec<u8>,
}

impl Picture {
    fn read(colors: &[u8], rest: &[u8]) -> Picture {
        let open = |file| image::load_from_memory(file).expect("the art is part of the app");
        let (colors, rest) = (open(colors).into_rgb8(), open(rest));
        assert_eq!((colors.width(), colors.height()), (rest.width(), rest.height()));
        Picture { wide: colors.width() as usize, colors: colors.into_raw(), rest: rest.into_bytes() }
    }

    fn high(&self) -> usize {
        self.colors.len() / 3 / self.wide
    }

    fn pixel(&self, x: usize, y: usize) -> Pixel {
        let (i, each) = (y * self.wide + x, self.rest.len() * 3 / self.colors.len());
        let solid = self.rest[(i + 1) * each - 1] as f32 / 255.;
        let eye = if each > 1 { self.rest[i * each] as f32 / 255. } else { 0. };
        let c = &self.colors[i * 3..][..3];
        [c[0] as f32 * solid, c[1] as f32 * solid, c[2] as f32 * solid, solid, eye]
    }

    /// A part of it, averaged down to this many pixels.
    fn part(&self, [left, top]: [usize; 2], from: [usize; 2], to: [usize; 2]) -> Vec<Pixel> {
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
}

/// For the screen: multiplied by how solid it is.
fn finish(p: &Pixel) -> [u8; 4] {
    [p[0], p[1], p[2], p[3] * 255.].map(|v| v.round() as u8)
}

/// The letters after the m, this many pixels across, and what size that made them. A pixel is red,
/// green and blue multiplied by how solid it is, and then that.
pub fn letters(wide: usize) -> (Vec<[u8; 4]>, [usize; 2]) {
    let p = Picture::read(include_bytes!("../assets/letters.jpg"), include_bytes!("../assets/letters.png"));
    let wide = wide.clamp(1, p.wide);
    let high = (wide * p.high()).div_ceil(p.wide);
    (p.part([0, 0], [p.wide, p.high()], [wide, high]).iter().map(finish).collect(), [wide, high])
}

/// One mood at one size, its eyes still blank.
pub struct Blank {
    size: usize,
    pixels: Vec<Pixel>,
}

/// Once the window has needed it. The service lets go of it again, as it's 9 MB.
static SHEET: OnceLock<Picture> = OnceLock::new();

fn sheet() -> Picture {
    Picture::read(include_bytes!("../assets/faces.jpg"), include_bytes!("../assets/faces.png"))
}

impl Blank {
    /// `which` is a face's number on the sheet. They aren't made bigger than they are there.
    fn from(sheet: &Picture, which: usize, size: usize) -> Blank {
        let size = size.clamp(1, SIDE);
        Blank { size, pixels: sheet.part([which % COLUMNS * SIDE, which / COLUMNS * SIDE], [SIDE; 2], [size; 2]) }
    }

    /// For the window, which needs many sizes: the sheet stays in memory.
    pub fn new(which: usize, size: usize) -> Blank {
        Blank::from(SHEET.get_or_init(sheet), which, size)
    }

    /// Every one of them at one size. That's all that is kept, unless the sheet was in memory already.
    pub fn all(size: usize) -> Vec<Blank> {
        let all = |sheet: &Picture| (0..=MOODS).map(|which| Blank::from(sheet, which, size)).collect();
        SHEET.get().map_or_else(|| all(&sheet()), all)
    }

    pub fn size(&self) -> usize {
        self.size
    }

    /// Its picture, looking there. Pixels are like those of the letters.
    pub fn looking(&self, gaze: Point) -> Vec<[u8; 4]> {
        // The eyes are balls. This is the way they point, y going up and z towards you.
        let [x, y] = [gaze[0] * 0.56, gaze[1] * -0.56];
        let way = [x, y, (1. - x * x - y * y).max(0.).sqrt()];
        // the light stays above, whatever they look at
        let glint = [x * 0.55 + 0.09, y * 0.55 + 0.285];
        let edge = 35_f64.to_radians().cos();
        /// Each pixel is looked at in this many places across and down.
        const FINE: usize = 4;
        let mut out = self.pixels.clone();
        for (i, p) in out.iter_mut().enumerate().filter(|(_, p)| p[4] > 0.) {
            let (mut black, mut white) = (0, 0);
            for n in 0..FINE * FINE {
                let place = |at: usize, n: usize| (at as f64 + (n as f64 + 0.5) / FINE as f64) / self.size as f64;
                let [px, py] = [place(i % self.size, n % FINE), place(i / self.size, n / FINE)];
                let eye = EYES[usize::from(px > 0.5)];
                let [a, b] = [(px - eye[0]) / EYE, (eye[1] - py) / EYE];
                let c = (1. - a * a - b * b).max(0.).sqrt();
                if a * way[0] + b * way[1] + c * way[2] > edge {
                    black += 1;
                    white += usize::from((a - glint[0]).hypot(b - glint[1]) < 0.125);
                }
            }
            for (ink, n) in [([18., 12., 34.], black), ([255.; 3], white)] {
                let part = p[4] * n as f32 / (FINE * FINE) as f32;
                for k in 0..3 {
                    p[k] += (ink[k] * p[3] - p[k]) * part;
                }
            }
        }
        out.iter().map(finish).collect()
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

    /// Its picture as a JPEG on this color, as big as there is.
    pub fn jpeg(&self, on: [u8; 3]) -> Vec<u8> {
        let rgb: Vec<u8> = Blank::new(self.which(), SIDE)
            .looking(self.gaze)
            .into_iter()
            .flat_map(|[r, g, b, a]| [(r, on[0]), (g, on[1]), (b, on[2])].map(|(c, on)| (c as u32 + on as u32 * (255 - a as u32) / 255).min(255) as u8))
            .collect();
        let mut out = vec![];
        let made = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode(&rgb, SIDE as u32, SIDE as u32, image::ExtendedColorType::Rgb8);
        debug_assert!(made.is_ok());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: usize = 107;
    fn picture(face: Face) -> Vec<[u8; 4]> {
        Blank::new(face.which(), SIZE).looking(face.gaze)
    }
    /// Where the pixels like this are, on average, and how many.
    fn middle(of: &[[u8; 4]], like: impl Fn([u8; 4]) -> bool) -> (f64, f64, usize) {
        let at: Vec<_> = of.iter().enumerate().filter(|(_, p)| like(**p)).map(|(i, _)| (i % SIZE, i / SIZE)).collect();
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

    #[test]
    fn a_part_is_averaged() {
        let p = Picture { wide: 4, colors: [10, 20, 30].repeat(8), rest: vec![255, 255, 0, 0, 255, 255, 0, 0] };
        // the right half isn't there, and doesn't darken the edge either
        let half = p.part([0, 0], [4, 2], [2, 1]);
        assert_eq!(half, [[10., 20., 30., 1., 0.], [0.; 5]]);
        let third = p.part([0, 0], [3, 2], [1, 1]);
        assert!((third[0][3] - 2. / 3.).abs() < 1e-6 && (third[0][0] / third[0][3] - 10.).abs() < 1e-4);
        assert_eq!(p.part([2, 0], [2, 2], [2, 2]), [[0.; 5]; 4]);
    }

    #[test]
    fn eyebrows_go_up_as_the_odds_do() {
        let tops = |mood: f64| {
            let p = picture(Face { mood, ..Default::default() });
            // the first row with fur in it, left of the middle and right of it
            [5..SIZE / 2 - 12, SIZE / 2 + 12..SIZE - 5].map(|half| (0..SIZE).find(|y| half.clone().any(|x| p[y * SIZE + x][3] > 128)).unwrap())
        };
        let [nay, mayhaps, aye] = [0., 0.5, 1.].map(tops);
        assert!(nay[0] > 24 && nay[1] > 24, "both down: {nay:?}");
        assert!(mayhaps[0] > 24 && mayhaps[1] < 12, "one up: {mayhaps:?}");
        assert!(aye[0] < 12 && aye[1] < 12, "both up: {aye:?}");
        assert_eq!([mood(-0.2), mood(-0.05), mood(0.), mood(0.05), mood(0.2)], [0., 0., 0.5, 1., 1.]);
    }

    #[test]
    fn it_looks_where_told_and_sleeps() {
        let look = |gaze| middle(&picture(Face { mood: 1., gaze, asleep: false }), dark);
        let (ahead, right, down) = (look([0., 0.]), look([1., 0.]), look([0., 1.]));
        assert!(right.0 - ahead.0 > 5. && (right.1 - ahead.1).abs() < 1.5, "{ahead:?} {right:?}");
        assert!(down.1 - ahead.1 > 5. && (down.0 - ahead.0).abs() < 1.5, "{ahead:?} {down:?}");
        assert!(right.2 * 2 > ahead.2, "most of a pupil shows from the side");
        let open = |face: Face| Blank::new(face.which(), SIZE).pixels.iter().map(|p| p[4]).sum::<f32>();
        assert_eq!(open(Face { asleep: true, ..Default::default() }), 0.);
        let [nay, aye] = [0., 1.].map(|mood| open(Face { mood, ..Default::default() }));
        assert!(nay > 300. && aye > nay * 1.6, "{nay} {aye}");
    }

    #[test]
    fn nothing_is_cut_off_and_every_size_has_eyes() {
        for which in 0..=MOODS {
            let whole = Blank::new(which, SIDE);
            let rim = (0..SIDE).flat_map(|i| [i, i * SIDE, i * SIDE + SIDE - 1, (SIDE - 1) * SIDE + i]);
            let most = rim.map(|i| whole.pixels[i][3]).fold(0., f32::max);
            assert!(most < 0.2, "{which} touches the edge: {most}");
        }
        for size in [42, 53, 63, 84, 150, 225] {
            let p = Blank::new(MOODS / 2, size).looking(Face::default().gaze);
            assert_eq!(p.len(), size * size);
            let part = |like: fn([u8; 4]) -> bool| p.iter().filter(|p| like(**p)).count() as f64 / p.len() as f64;
            assert!(part(white) > 0.04 && part(dark) > 0.015, "{size}: {} white, {} dark", part(white), part(dark));
        }
        assert_eq!(Blank::new(0, 4 * SIDE).size(), SIDE);
        let (p, [wide, high]) = letters(700);
        assert_eq!((p.len(), wide), (700 * high, 700));
        assert!((high as f32 / 700. - LETTERS[3] / LETTERS[2]).abs() < 0.01);
        let made = image::load_from_memory(&Face::default().jpeg(YELLOW)).unwrap().into_rgb8();
        assert!(made.get_pixel(1, 1).0.iter().zip(YELLOW).all(|(a, b)| a.abs_diff(b) < 3));
    }
}
