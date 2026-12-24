//! What's behind a page: the champion it's about, or the bridge. It fades into the background on the
//! left, where the words are, and away as the page scrolls. There, light comes from the creature on the bar,
//! in the color of its mood. On Home the bar's yellow comes in from the right for the name, cut off at an angle.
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
    /// The lowest corner of the yellow, on its left, how far it goes up from there, and the middle of what's
    /// on it.
    wall: Option<(egui::Pos2, f32, egui::Pos2)>,
}

/// How far the side of the yellow leans to the right on its way up, and how far its foot rises.
pub(super) const CUT: f32 = 0.3;
pub(super) const FOOT: f32 = 0.05;

pub(super) fn wall(screen: Rect, tip: egui::Pos2, high: f32, middle: egui::Pos2) -> Shape {
    let edge = |by: egui::Vec2| {
        let tip = tip + by;
        let right = screen.right().max(tip.x + high * CUT) + 2.;
        vec![tip, tip + vec2(high * CUT, -high), pos2(right, tip.y - high), pos2(right, tip.y - (right - tip.x) * FOOT)]
    };
    let front = edge(vec2(0., 0.));
    let part = |edge, ink| Shape::convex_polygon(edge, ink, Stroke::NONE);
    Shape::Vec(vec![part(edge(vec2(-22., 14.)), FUR), part(front.clone(), ACCENT), rays(middle, &front, rgb(crate::face::LIGHT), 0.25)])
}

/// Riot's art of a champion: `centered` to go behind a page, or as it's `loading`. Its file has the same name
/// as the icon's.
pub(super) fn riot_art(info: &ChampInfo, kind: &str) -> Option<String> {
    let key = info.image.rsplit('/').next()?.strip_suffix(".png").filter(|k| !k.is_empty())?;
    let key = if key == "Fiddlesticks" { "FiddleSticks" } else { key };
    Some(format!("https://ddragon.leagueoflegends.com/cdn/img/champion/{kind}/{key}_0.jpg"))
}

pub(super) fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// A picture whose strength differs from place to place.
pub(super) fn faded(tex: TextureId, r: Rect, uv: Rect, strength: impl Fn(egui::Pos2) -> f32) -> Shape {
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
        let art = meta.champs.get(&cid.to_string()).and_then(|c| riot_art(c, "centered")).filter(|_| self.cfg.champion_art);
        let Some(art) = art.filter(|a| !self.images.no_art(a)) else { return false };
        self.back.want = Some((art, strength));
        true
    }

    /// The bridge itself, for pages without a champion.
    pub(super) fn behind_bridge(&mut self, strength: f32) {
        self.back.want = Some((BRIDGE.into(), strength));
    }

    /// The yellow, down to this corner and this high, with something in the middle of its light.
    pub(super) fn hang_wall(&mut self, tip: egui::Pos2, high: f32, middle: egui::Pos2) {
        self.back.wall = Some((tip, high, middle));
    }

    /// Fills the place kept for it under everything else, once the page has said what it wants.
    pub(super) fn paint_backdrop(&mut self, ctx: &egui::Context, slot: ShapeIdx) {
        let screen = ctx.screen_rect();
        let mut shapes = vec![Shape::rect_filled(screen, 0., BG)];
        let (want, yellow) = (self.back.want.take(), self.back.wall.take());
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
        let light = mark::light(self.mark.mood).gamma_multiply((1. - scroll / 420.).max(0.25));
        shapes.push(burst(pos2(screen.left() + 34., screen.top() + shell::BAR), 1_000., light, turning(ctx, self.mark.mood)));
        let mut moving = false;
        for (name, level) in std::mem::take(&mut self.back.seen) {
            let on = want.as_ref().is_some_and(|w| w.0 == name);
            let tex = match name.as_str() {
                BRIDGE => Some(texture(ctx, &mut self.bridge, BRIDGE, include_bytes!("../../assets/bridge.jpg"))),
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
                let left = match yellow {
                    // or halfway between the words and the yellow
                    Some((tip, high, _)) => egui::lerp(words(ctx)..=tip.x + high * CUT / 2., 0.7) - w / 2.,
                    None => screen.right() - w + aside,
                };
                let r = Rect::from_min_size(pos2(left, screen.top() + shell::BAR * 0.6 - size.y * 0.05 - scroll * 0.5), size);
                let full = smooth(next) * self.back.strength * (1. - scroll / 420.).max(0.12);
                let end = size.y.min(600.);
                shapes.push(faded(tex, r, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), |p| {
                    // its right side only shows under the yellow
                    let right = if yellow.is_some() { smooth((r.right() - p.x) / (w * 0.3)) } else { 1. };
                    full * right * smooth((p.x - r.left()) / (w * 0.55)) * (1. - smooth((p.y - r.top() - end * 0.3) / (end * 0.66)))
                }));
            }
            if on || next > 0. {
                self.back.seen.push((name, next));
            }
        }
        if moving {
            ctx.request_repaint();
        }
        shapes.extend(shone(ctx));
        shapes.extend(yellow.map(|(tip, high, middle)| wall(screen, tip, high, middle)));
        ctx.layer_painter(LayerId::background()).set(slot, Shape::Vec(shapes));
    }
}

#[test]
fn art_is_named_after_the_icon() {
    let of = |image: &str| riot_art(&ChampInfo { image: image.into(), ..Default::default() }, "centered");
    let there = |key: &str| Some(format!("https://ddragon.leagueoflegends.com/cdn/img/champion/centered/{key}_0.jpg"));
    assert_eq!(of("https://ddragon.leagueoflegends.com/cdn/16.24.1/img/champion/MissFortune.png"), there("MissFortune"));
    // the one Riot spells differently there
    assert_eq!(of("https://ddragon.leagueoflegends.com/cdn/16.24.1/img/champion/Fiddlesticks.png"), there("FiddleSticks"));
    assert_eq!(of(""), None);
}
