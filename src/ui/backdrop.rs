//! The art behind a page: the champion it's about, or the bridge. It fades into the background on the
//! left, where the words are, and away as the page scrolls.
use super::*;
use egui::{epaint::Vertex, layers::ShapeIdx, LayerId, Mesh, Shape, TextureId};

const BRIDGE: &str = "bridge";

#[derive(Default)]
pub(super) struct Backdrop {
    /// What this frame's page asked for, and how strong.
    want: Option<(String, f32)>,
    /// What can be seen, each on its way in or out.
    seen: Vec<(String, f32)>,
    strength: f32,
}

/// Riot's art of a champion. Its file has the same name as the icon's.
fn splash(info: &ChampInfo) -> Option<String> {
    let key = info.image.rsplit('/').next()?.strip_suffix(".png").filter(|k| !k.is_empty())?;
    let key = if key == "Fiddlesticks" { "FiddleSticks" } else { key };
    Some(format!("https://ddragon.leagueoflegends.com/cdn/img/champion/centered/{key}_0.jpg"))
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// A picture whose strength differs from place to place.
fn faded(tex: TextureId, r: Rect, uv: Rect, strength: impl Fn(egui::Pos2) -> f32) -> Shape {
    const N: u32 = 20;
    let mut mesh = Mesh::with_texture(tex);
    for i in 0..=N {
        for k in 0..=N {
            let (u, v) = (k as f32 / N as f32, i as f32 / N as f32);
            let pos = r.lerp_inside(vec2(u, v));
            let ink = (strength(pos).clamp(0., 1.) * 255.).round() as u8;
            mesh.vertices.push(Vertex { pos, uv: uv.lerp_inside(vec2(u, v)), color: Color32::from_rgba_premultiplied(ink, ink, ink, ink) });
        }
    }
    for i in 0..N {
        for k in 0..N {
            let a = i * (N + 1) + k;
            mesh.add_triangle(a, a + 1, a + N + 1);
            mesh.add_triangle(a + 1, a + N + 1, a + N + 2);
        }
    }
    Shape::mesh(mesh)
}

impl App {
    /// Put a champion behind this page. Returns false when there's no art of it, so the page has to
    /// show who it's about some other way.
    pub(super) fn behind(&mut self, meta: &Meta, cid: u32, strength: f32) -> bool {
        let art = meta.champs.get(&cid.to_string()).and_then(splash).filter(|_| self.cfg.champion_art);
        let Some(art) = art.filter(|a| !self.images.no_art(a)) else { return false };
        self.back.want = Some((art, strength));
        true
    }

    /// The bridge itself, for pages without a champion.
    pub(super) fn behind_bridge(&mut self, strength: f32) {
        self.back.want = Some((BRIDGE.into(), strength));
    }

    /// Fills the place kept for it under everything else, once the page has said what it wants.
    pub(super) fn paint_backdrop(&mut self, ctx: &egui::Context, slot: ShapeIdx) {
        let screen = ctx.screen_rect();
        let mut shapes = vec![Shape::rect_filled(screen, 0., BG)];
        let want = self.back.want.take();
        if let Some((name, strength)) = &want {
            self.back.strength = *strength;
            if self.back.seen.iter().all(|s| s.0 != *name) {
                self.back.seen.push((name.clone(), 0.));
            }
        }
        let step = match pace(ctx, 0.3) {
            0. => 1.,
            t => ctx.input(|i| i.stable_dt).min(0.1) / t,
        };
        let scroll = scrolled(ctx);
        let mut moving = false;
        for (name, level) in std::mem::take(&mut self.back.seen) {
            let on = want.as_ref().is_some_and(|w| w.0 == name);
            let tex = match name.as_str() {
                BRIDGE => Some(texture(ctx, &mut self.bridge, BRIDGE, include_bytes!("../../assets/bridge.png"))),
                url => self.images.art(ctx, url),
            };
            let goal = if on && tex.is_some() { 1. } else { 0. };
            let next = if level < goal { (level + step).min(goal) } else { (level - step).max(goal) };
            moving |= next != goal;
            if let Some(tex) = tex.filter(|_| next > 0.) {
                // champions stand in the middle of theirs, so this puts them right of the words
                let w = (screen.width() * 0.74).clamp(720., 1_700.);
                let size = vec2(w, if name == BRIDGE { w / 3. } else { w * 9. / 16. });
                // and right of a list beside the page too
                let aside = ((words(ctx) - screen.left() - 26.) * 0.45).clamp(0., 260.);
                let r = Rect::from_min_size(pos2(screen.right() - w + aside, screen.top() - size.y * 0.05 - scroll * 0.5), size);
                let full = smooth(next) * self.back.strength * (1. - scroll / 420.).max(0.12);
                let end = size.y.min(600.);
                shapes.push(faded(tex, r, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), |p| {
                    full * smooth((p.x - r.left()) / (w * 0.55)) * (1. - smooth((p.y - r.top() - end * 0.3) / (end * 0.66)))
                }));
            }
            if on || next > 0. {
                self.back.seen.push((name, next));
            }
        }
        if moving {
            ctx.request_repaint();
        }
        ctx.layer_painter(LayerId::background()).set(slot, Shape::Vec(shapes));
    }
}

#[test]
fn art_is_named_after_the_icon() {
    let of = |image: &str| splash(&ChampInfo { image: image.into(), ..Default::default() });
    let there = |key: &str| Some(format!("https://ddragon.leagueoflegends.com/cdn/img/champion/centered/{key}_0.jpg"));
    assert_eq!(of("https://ddragon.leagueoflegends.com/cdn/16.24.1/img/champion/MissFortune.png"), there("MissFortune"));
    // the one Riot spells differently there
    assert_eq!(of("https://ddragon.leagueoflegends.com/cdn/16.24.1/img/champion/Fiddlesticks.png"), there("FiddleSticks"));
    assert_eq!(of(""), None);
}
