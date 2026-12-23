//! Turns a drawn frame into a picture without a window or a graphics card, to look at.
use egui::epaint::{textures::TexturesDelta, ClippedPrimitive, ImageData, Mesh, Primitive, Vertex};
use egui::{Rgba, TextureId};
use std::collections::HashMap;

/// Width, height and premultiplied colours.
type Picture = (usize, usize, Vec<Rgba>);

#[derive(Default)]
pub struct Canvas {
    textures: HashMap<TextureId, Picture>,
}

fn over(top: [f32; 4], under: &mut [f32; 4]) {
    for i in 0..4 {
        under[i] = top[i] + under[i] * (1. - top[3]);
    }
}

impl Canvas {
    pub fn update(&mut self, delta: &TexturesDelta) {
        for (id, d) in &delta.set {
            let [w, h] = d.image.size();
            // blending happens in gamma space, like the real window
            let raw = |c: egui::Color32| Rgba::from_rgba_premultiplied(c.r() as f32 / 255., c.g() as f32 / 255., c.b() as f32 / 255., c.a() as f32 / 255.);
            let px: Vec<Rgba> = match &d.image {
                ImageData::Color(i) => i.pixels.iter().map(|c| raw(*c)).collect(),
                ImageData::Font(i) => i.srgba_pixels(None).map(raw).collect(),
            };
            match d.pos {
                None => drop(self.textures.insert(*id, (w, h, px))),
                Some([x, y]) => {
                    let (tw, _, all) = self.textures.get_mut(id).expect("a texture to change");
                    for row in 0..h {
                        all[(y + row) * *tw + x..][..w].copy_from_slice(&px[row * w..][..w]);
                    }
                }
            }
        }
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    fn sample(&self, id: TextureId, u: f32, v: f32) -> [f32; 4] {
        let Some((w, h, px)) = self.textures.get(&id) else { return [0.; 4] };
        let (x, y) = ((u * *w as f32 - 0.5).clamp(0., *w as f32 - 1.), (v * *h as f32 - 0.5).clamp(0., *h as f32 - 1.));
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1, fx, fy) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1), x.fract(), y.fract());
        let at = |x: usize, y: usize| px[y * w + x];
        (at(x0, y0) * ((1. - fx) * (1. - fy)) + at(x1, y0) * (fx * (1. - fy)) + at(x0, y1) * ((1. - fx) * fy) + at(x1, y1) * (fx * fy)).to_array()
    }

    fn mesh(&self, m: &Mesh, clip: [i32; 4], scale: f32, w: usize, out: &mut [[f32; 4]]) {
        for t in m.indices.chunks_exact(3) {
            let v: [&Vertex; 3] = [0, 1, 2].map(|i| &m.vertices[t[i] as usize]);
            let p = v.map(|v| (v.pos.x * scale, v.pos.y * scale));
            let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
            if area.abs() < 1e-6 {
                continue;
            }
            let min = |f: fn(&(f32, f32)) -> f32| p.iter().map(f).fold(f32::MAX, f32::min).floor() as i32;
            let max = |f: fn(&(f32, f32)) -> f32| p.iter().map(f).fold(f32::MIN, f32::max).ceil() as i32;
            let colors = v.map(|v| v.color.to_array().map(|c| c as f32 / 255.));
            for y in min(|p| p.1).max(clip[1])..max(|p| p.1).min(clip[3]) {
                for x in min(|p| p.0).max(clip[0])..max(|p| p.0).min(clip[2]) {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let edge = |a: usize, b: usize| ((p[b].0 - p[a].0) * (py - p[a].1) - (p[b].1 - p[a].1) * (px - p[a].0)) / area;
                    let k = [edge(1, 2), edge(2, 0), edge(0, 1)];
                    // a pixel on a shared edge belongs to one triangle only
                    let inside = (0..3).all(|i| {
                        let (a, b) = (p[(i + 1) % 3], p[(i + 2) % 3]);
                        let (dx, dy) = if area > 0. { (b.0 - a.0, b.1 - a.1) } else { (a.0 - b.0, a.1 - b.1) };
                        k[i] > 0. || k[i] == 0. && (dy < 0. || dy == 0. && dx > 0.)
                    });
                    if !inside {
                        continue;
                    }
                    let mix = |f: &dyn Fn(usize) -> f32| k[0] * f(0) + k[1] * f(1) + k[2] * f(2);
                    let tex = self.sample(m.texture_id, mix(&|i| v[i].uv.x), mix(&|i| v[i].uv.y));
                    let color = [0, 1, 2, 3].map(|c| mix(&|i| colors[i][c]) * tex[c]);
                    over(color, &mut out[y as usize * w + x as usize]);
                }
            }
        }
    }

    pub fn draw(&self, all: &[ClippedPrimitive], size: egui::Vec2, scale: f32) -> image::RgbImage {
        let (w, h) = ((size.x * scale).round() as usize, (size.y * scale).round() as usize);
        let mut out = vec![[0., 0., 0., 1.]; w * h];
        for p in all {
            let c = p.clip_rect;
            let edge = |v: f32, max: usize| ((v * scale).round() as i32).clamp(0, max as i32);
            let clip = [edge(c.min.x, w), edge(c.min.y, h), edge(c.max.x, w), edge(c.max.y, h)];
            if let Primitive::Mesh(m) = &p.primitive {
                self.mesh(m, clip, scale, w, &mut out);
            }
        }
        image::RgbImage::from_fn(w as u32, h as u32, |x, y| {
            let c = out[y as usize * w + x as usize];
            image::Rgb([0, 1, 2].map(|i| (c[i] * 255.).round().clamp(0., 255.) as u8))
        })
    }
}
