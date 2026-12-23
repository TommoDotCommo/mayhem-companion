//! Icon loader: background download + decode, disk cache, GPU textures uploaded once. Splash art goes
//! through it too, at its full size, with only the last few kept.

use crate::config::data_dir;
use egui::{ColorImage, Context, TextureHandle, TextureId, TextureOptions};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

enum State {
    Loading,
    Ready(TextureHandle),
    Failed,
}

/// Comes before the address of a picture that shouldn't be shrunk.
const WHOLE: &str = "whole ";
/// How many of those stay loaded: 4 MB each.
const KEPT: usize = 4;

pub struct Images {
    tex: HashMap<String, State>,
    /// The whole pictures, the one used last at the end.
    whole: VecDeque<String>,
    req: Sender<String>,
    done: Receiver<(String, Option<ColorImage>)>,
}

fn cache_path(url: &str) -> PathBuf {
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    data_dir().join("img").join(format!("{:016x}.img", h.finish()))
}

fn load(key: &str) -> Option<ColorImage> {
    let url = key.strip_prefix(WHOLE).unwrap_or(key);
    let path = cache_path(url);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(_) => {
            let b = crate::net::get_bytes(url).ok()?;
            let _ = std::fs::write(&path, &b);
            b
        }
    };
    let img = image::load_from_memory(&bytes).ok()?;
    // icons are drawn at <= 72 px; keep textures small
    let img = if img.width() > 128 && url.len() == key.len() { img.thumbnail(128, 128) } else { img };
    let mut rgba = img.to_rgba8();
    if url.len() != key.len() {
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
        for i in 0..6 {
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
        Images { tex: HashMap::new(), whole: VecDeque::new(), req, done }
    }

    #[cfg(test)]
    pub fn busy(&self) -> bool {
        self.tex.values().any(|t| matches!(t, State::Loading))
    }

    /// Champion art at its full size, or None while it loads.
    pub fn art(&mut self, ctx: &Context, url: &str) -> Option<TextureId> {
        let key = format!("{WHOLE}{url}");
        self.whole.retain(|k| *k != key);
        self.whole.push_back(key.clone());
        if self.whole.len() > KEPT {
            let old = self.whole.pop_front().unwrap();
            // one still on its way would come back as a picture nobody counts
            match self.tex.get(&old) {
                Some(State::Loading) => self.whole.push_front(old),
                _ => drop(self.tex.remove(&old)),
            }
        }
        self.get(ctx, &key)
    }

    /// The art couldn't be downloaded, so something else has to show the champion.
    pub fn no_art(&self, url: &str) -> bool {
        matches!(self.tex.get(&format!("{WHOLE}{url}")), Some(State::Failed))
    }

    /// Texture for a URL, or None while it loads (a request is queued once).
    pub fn get(&mut self, ctx: &Context, url: &str) -> Option<TextureId> {
        if url.is_empty() {
            return None;
        }
        while let Ok((u, img)) = self.done.try_recv() {
            let state = match img {
                Some(img) => State::Ready(ctx.load_texture(&u, img, TextureOptions::LINEAR)),
                None => State::Failed,
            };
            self.tex.insert(u, state);
        }
        match self.tex.get(url) {
            Some(State::Ready(t)) => Some(t.id()),
            Some(_) => None,
            None => {
                self.tex.insert(url.to_string(), State::Loading);
                let _ = self.req.send(url.to_string());
                None
            }
        }
    }
}
