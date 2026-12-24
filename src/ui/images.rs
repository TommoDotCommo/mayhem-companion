//! Icon loader: background download + decode, disk cache, GPU textures uploaded once. Champion art goes
//! through it too, at its full size, with only the last few kept.

use super::widgets::wake;
use crate::config::data_dir;
use egui::{ColorImage, Context, TextureHandle, TextureId, TextureOptions};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

enum State {
    Loading,
    Ready(TextureHandle),
    /// It couldn't be had so many times in a row. It's asked for again at this time, or right now.
    Failed(u32, Option<Instant>),
}

/// So many pictures are fetched at once.
const LOADERS: usize = 6;
/// How long until one that couldn't be had is asked for again. It's twice as long every time, up to an hour.
const AGAIN: Duration = Duration::from_secs(15);

/// Pictures that aren't shrunk: art to go behind a page, 4 MB each, and portraits, 700 kB each. This comes
/// before their address, and so many of them stay loaded.
const WHOLE: [(&str, usize); 2] = [("art ", 4), ("portrait ", 10)];
const ART: usize = 0;
const PORTRAIT: usize = 1;

pub struct Images {
    tex: HashMap<String, State>,
    /// The whole pictures of each kind, the one used last at the end.
    whole: [VecDeque<String>; WHOLE.len()],
    /// So many are on their way.
    asked: usize,
    req: Sender<String>,
    done: Receiver<(String, Option<ColorImage>)>,
}

fn cache_path(url: &str) -> PathBuf {
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    data_dir().join("img").join(format!("{:016x}.img", h.finish()))
}

fn load(key: &str) -> Option<ColorImage> {
    let whole = WHOLE.iter().position(|(kind, _)| key.starts_with(kind));
    let url = whole.map_or(key, |kind| &key[WHOLE[kind].0.len()..]);
    let path = cache_path(url);
    let kept = std::fs::read(&path).ok().and_then(|b| image::load_from_memory(&b).ok());
    let img = match kept {
        Some(img) => img,
        // it isn't here yet, or not all of it
        None => {
            let bytes = crate::net::get_bytes(url).ok()?;
            let img = image::load_from_memory(&bytes).ok()?;
            let _ = std::fs::write(&path, &bytes);
            img
        }
    };
    // icons are drawn at <= 72 px; keep textures small
    let img = if img.width() > 128 && whole.is_none() { img.thumbnail(128, 128) } else { img };
    let mut rgba = img.to_rgba8();
    if whole == Some(ART) {
        calm(&mut rgba);
    }
    Some(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

/// Some art is mostly white or on fire. Words have to stay readable on it, so it's brought down to
/// about the same brightness as the rest, the highlights most.
fn calm(art: &mut image::RgbaImage) {
    let sum: u64 = art.pixels().step_by(7).map(|p| p.0[..3].iter().map(|v| *v as u64).sum::<u64>()).sum();
    let mean = sum as f32 / (art.pixels().len().div_ceil(7) * 3 * 255).max(1) as f32;
    let down = (0.3 / mean.max(0.01)).min(1.);
    let to: Vec<u8> = (0..256).map(|v| v as f32 / 255. * down).map(|v| (v * (1. - 0.3 * v) * 255.) as u8).collect();
    for p in art.pixels_mut() {
        for v in &mut p.0[..3] {
            *v = to[*v as usize];
        }
    }
}

impl Images {
    pub fn new() -> Images {
        let _ = std::fs::create_dir_all(data_dir().join("img"));
        let (req, req_rx) = channel::<String>();
        let (done_tx, done) = channel();
        let req_rx = Arc::new(Mutex::new(req_rx));
        for i in 0..LOADERS {
            let rx = req_rx.clone();
            let tx = done_tx.clone();
            std::thread::Builder::new()
                .name(format!("img{i}"))
                .spawn(move || loop {
                    let url = match rx.lock().unwrap().recv() {
                        Ok(u) => u,
                        Err(_) => return,
                    };
                    let img = load(&url);
                    if tx.send((url, img)).is_err() {
                        return;
                    }
                    crate::state::repaint();
                })
                .expect("spawn image loader");
        }
        Images { tex: HashMap::new(), whole: Default::default(), asked: 0, req, done }
    }

    /// Something is still on its way.
    pub fn busy(&self) -> bool {
        self.tex.values().any(|t| matches!(t, State::Loading))
    }

    /// Champion art at its full size, or None while it loads. It's dark enough for words.
    pub fn art(&mut self, ctx: &Context, url: &str) -> Option<TextureId> {
        self.whole(ctx, ART, url)
    }

    /// The art couldn't be downloaded, so for now something else has to show the champion.
    pub fn no_art(&mut self, url: &str) -> bool {
        let key = format!("{}{url}", WHOLE[ART].0);
        self.again(&key);
        matches!(self.tex.get(&key), Some(State::Failed(..)))
    }

    /// A champion as on the game's loading screen, or None while it isn't there.
    pub fn portrait(&mut self, ctx: &Context, url: &str) -> Option<TextureId> {
        self.whole(ctx, PORTRAIT, url)
    }

    fn whole(&mut self, ctx: &Context, kind: usize, url: &str) -> Option<TextureId> {
        let (mark, most) = WHOLE[kind];
        let key = format!("{mark}{url}");
        let kept = &mut self.whole[kind];
        kept.retain(|k| *k != key);
        kept.push_back(key.clone());
        if kept.len() > most {
            let old = kept.pop_front().unwrap();
            // one still on its way would come back as a picture nobody counts
            match self.tex.get(&old) {
                Some(State::Loading | State::Failed(_, None)) => kept.push_front(old),
                _ => drop(self.tex.remove(&old)),
            }
        }
        self.get(ctx, &key)
    }

    fn ask(&mut self, url: &str) {
        self.asked += 1;
        let _ = self.req.send(url.to_string());
    }

    /// Asks once more for one that couldn't be had, if it's time and there's nothing better to do. Says how
    /// long it is until then.
    fn again(&mut self, url: &str) -> Option<Duration> {
        let Some(State::Failed(_, when)) = self.tex.get_mut(url) else { return None };
        let left = when.as_ref()?.saturating_duration_since(Instant::now());
        if !left.is_zero() {
            return Some(left);
        }
        if self.asked < LOADERS {
            *when = None;
            self.ask(url);
        }
        None
    }

    /// Texture for a URL, or None while it isn't there. It's asked for by itself.
    pub fn get(&mut self, ctx: &Context, url: &str) -> Option<TextureId> {
        if url.is_empty() {
            return None;
        }
        while let Ok((u, img)) = self.done.try_recv() {
            self.asked -= 1;
            let state = match (img, self.tex.get(&u)) {
                (Some(img), _) => State::Ready(ctx.load_texture(&u, img, TextureOptions::LINEAR)),
                (None, Some(State::Failed(times, _))) => State::Failed(times + 1, Some(Instant::now() + AGAIN * (1 << times.min(&8)))),
                (None, _) => State::Failed(1, Some(Instant::now() + AGAIN)),
            };
            self.tex.insert(u, state);
        }
        match self.tex.get(url) {
            Some(State::Ready(t)) => return Some(t.id()),
            Some(State::Loading) => {}
            Some(State::Failed(..)) => {
                if let Some(left) = self.again(url) {
                    wake(ctx, left.as_secs_f64());
                }
            }
            None => {
                self.tex.insert(url.to_string(), State::Loading);
                self.ask(url);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// Some page instead of a picture isn't kept, and it's asked for again. Neither is half a picture any good.
    #[test]
    fn a_picture_that_could_not_be_had_is_asked_for_again() {
        super::super::tests::home();
        let mut png = std::io::Cursor::new(vec![]);
        image::RgbaImage::from_pixel(40, 40, image::Rgba([255, 200, 20, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let png = png.into_inner();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/icon.png", listener.local_addr().unwrap());
        let answers = [b"<html>back soon</html>".to_vec(), b"<html>soon</html>".to_vec(), png.clone(), png.clone()];
        let server = std::thread::spawn(move || {
            for body in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.read(&mut [0; 4096]).unwrap();
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                stream.write_all(&body).unwrap();
            }
        });
        let (ctx, mut images, file) = (egui::Context::default(), Images::new(), cache_path(&url));
        let until = |images: &mut Images, there: &dyn Fn(&State) -> bool| {
            let from = Instant::now();
            loop {
                let seen = images.get(&ctx, &url);
                if there(&images.tex[&url]) {
                    return seen.is_some();
                }
                assert!(from.elapsed().as_secs() < 20);
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        for times in 1..=2 {
            assert!(!until(&mut images, &|s| matches!(s, State::Failed(n, Some(_)) if *n == times)));
            assert!(!file.exists() && !images.busy() && images.asked == 0);
            // not before it's time
            let Some(State::Failed(_, Some(when))) = images.tex.get_mut(&url) else { unreachable!() };
            let left = when.saturating_duration_since(Instant::now());
            assert!(left > AGAIN * times - Duration::from_secs(5) && left <= AGAIN * times, "{left:?}");
            *when = Instant::now();
        }
        assert!(until(&mut images, &|s| matches!(s, State::Ready(_))));
        assert_eq!(std::fs::read(&file).unwrap(), png);
        // the PC went off while it was being saved
        std::fs::write(&file, &png[..png.len() / 2]).unwrap();
        assert!(load(&url).is_some());
        assert_eq!(std::fs::read(&file).unwrap(), png);
        server.join().unwrap();
    }
}
