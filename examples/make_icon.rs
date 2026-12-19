//! From the repo root: cargo run --locked --example make_icon
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::{ExtendedColorType, Rgba, RgbaImage};
use std::fs::File;

type Color = [f32; 3];

fn mix(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
}

// Fold the design along its vertical axis. All measures are in a 100-unit square.
fn sample(x: f32, y: f32, small: bool) -> Option<Color> {
    let u = (x - 50.).abs();
    let v = (y - 50.).abs();
    let edge = 23. - (u - 27.).max(0.).hypot((v - 27.).max(0.));
    if edge < 0. {
        return None;
    }
    let mut bg = mix([37., 26., 77.], [8., 10., 31.], y / 90.);
    if edge < 1.5 && !small {
        bg = mix([129., 107., 201.], [51., 40., 97.], y / 88.);
    }

    // Floating gem, with a larger single-colour face at tray scale.
    let dy = y - 26.;
    if u / (if small { 12. } else { 10. }) + dy.abs() / 13. <= 1. {
        return Some(if small {
            [98., 251., 255.]
        } else if dy < 0. {
            if x < 50. {
                [230., 255., 255.]
            } else {
                [109., 255., 254.]
            }
        } else if x < 50. {
            [45., 221., 255.]
        } else {
            [47., 154., 255.]
        });
    }

    // Two tapered legs with a central downward chevron. The diagonal ridge runs
    // from the outer shoulder to the valley in the middle of the M.
    let top = 50. - u * 0.86;
    let bottom = 76. - u * 0.91;
    let outer = 40. - (y - 16.) * 0.067;
    let inner = if small { 18. } else { 20. };
    if y < top || u > outer || (u < inner && y > bottom) || y > 85. - (u - inner) * 0.68 {
        return Some(bg);
    }
    let ridge = 63. - u * 0.85;
    let color = if small {
        mix([255., 159., 179.], [255., 37., 153.], (y - 24.) / 51.)
    } else if y < top + 1.9 {
        [255., 222., 207.]
    } else if y < ridge {
        mix([255., 168., 157.], [255., 56., 146.], (y - 17.) / 47.)
    } else if u < inner || y < bottom {
        mix([255., 53., 141.], [179., 22., 148.], u / 25.)
    } else if u < inner + (85. - y) * 0.31 {
        mix([201., 19., 131.], [121., 31., 183.], (y - 42.) / 43.)
    } else {
        mix([255., 105., 153.], [251., 32., 164.], (y - 30.) / 50.)
    };
    Some(color)
}

// A large crescent and the cyan brand gem remain legible at 16 px.
fn dormant(x: f32, y: f32, _: bool) -> Option<Color> {
    if (x - 72.).abs() / 12. + (y - 28.).abs() / 16. <= 1. {
        return Some([98., 251., 255.]);
    }
    if (x - 47.).hypot(y - 52.) < 38. && (x - 67.).hypot(y - 33.) > 32. {
        return Some(mix([232., 245., 255.], [133., 158., 231.], y / 100.));
    }
    ((x - 50.).abs().max(27.) - 27.).hypot((y - 50.).abs().max(27.) - 27.)
        .le(&23.).then_some([14., 21., 43.])
}

fn render(size: u32, sample: fn(f32, f32, bool) -> Option<Color>) -> RgbaImage {
    const SS: u32 = 6;
    let step = 100. / (size * SS) as f32;
    RgbaImage::from_fn(size, size, |x, y| {
        let mut sum = [0.; 3];
        let mut count: f32 = 0.;
        for j in 0..SS {
            for i in 0..SS {
                let pos = |n| (n as f32 + 0.5) * step;
                if let Some(rgb) = sample(pos(x * SS + i), pos(y * SS + j), size <= 24) {
                    for k in 0..3 {
                        sum[k] += rgb[k];
                    }
                    count += 1.;
                }
            }
        }
        let [r, g, b] = sum.map(|v| (v / count.max(1.)).round() as u8);
        Rgba([r, g, b, (255. * count / (SS * SS) as f32).round() as u8])
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    write_icon("app", sample)?;
    write_icon("dormant", dormant)
}

fn write_icon(name: &str, shape: fn(f32, f32, bool) -> Option<Color>) -> Result<(), Box<dyn std::error::Error>> {
    let mut frames = vec![];
    for size in [16, 20, 24, 32, 40, 48, 64, 96, 128, 256] {
        let image = render(size, shape);
        if size == 128 && name == "app" {
            image.save("assets/app.png")?;
        }
        frames.push(IcoFrame::as_png(
            &image,
            size,
            size,
            ExtendedColorType::Rgba8,
        )?);
    }
    IcoEncoder::new(File::create(format!("assets/{name}.ico"))?).encode_images(&frames)?;
    Ok(())
}
