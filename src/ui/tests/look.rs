//! What a person would notice on a drawn page: text cut off, running into other text or out of its
//! box, characters the fonts don't have, hard-to-read colours and clumsy wording.
use super::*;
use egui::epaint::{ClippedShape, Shape, TextShape};

/// A filled shape. One with sides that lean also has an outline.
#[derive(Clone)]
struct Area {
    r: Rect,
    edge: Vec<egui::Pos2>,
    color: Color32,
}

impl Area {
    /// From where to where it goes at this height.
    fn across(&self, y: f32) -> egui::Rangef {
        if self.edge.is_empty() {
            return self.r.x_range();
        }
        let ends = self.edge.iter().zip(self.edge.iter().cycle().skip(1)).filter(|(a, b)| (a.y <= y) != (b.y <= y));
        ends.map(|(a, b)| a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y)).fold(egui::Rangef::NOTHING, |all, x| egui::Rangef::new(all.min.min(x), all.max.max(x)))
    }

    fn has(&self, p: egui::Pos2) -> bool {
        self.r.contains(p) && self.across(p.y).contains(p.x)
    }

    fn has_all(&self, r: Rect) -> bool {
        [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()].into_iter().all(|p| self.has(p))
    }

    /// Whether it's in front of more than the edge of this.
    fn hides(&self, r: Rect) -> bool {
        let both = self.r.intersect(r);
        both.size().min_elem() > 1.5 && (0..15).any(|i| self.has(both.shrink(0.7).lerp_inside(vec2((i % 5) as f32 / 4., (i / 5) as f32 / 2.))))
    }
}

struct Line {
    text: String,
    /// The ink itself, not the line's height.
    ink: Rect,
    clip: Rect,
    /// The filled shape it was written on.
    on: Option<Area>,
    /// A tooltip or the like is in front of part of it.
    covered: bool,
    /// Something on the page itself is.
    hidden: bool,
}

/// Light from 0 to 1, the way contrast is measured on the web.
fn light(c: Color32) -> f32 {
    let one = |v: u8| {
        let v = v as f32 / 255.;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * one(c.r()) + 0.7152 * one(c.g()) + 0.0722 * one(c.b())
}
fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (light(a) + 0.05, light(b) + 0.05);
    a.max(b) / a.min(b)
}

fn wording(text: &str) -> Option<&'static str> {
    let words: Vec<_> = text.split_whitespace().collect();
    let bare = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    if words.iter().any(|w| ["NaN", "inf", "None", "Some", "null"].contains(&bare(w).as_str()) || w.contains("NaN") || w.starts_with("Some(")) {
        return Some("a value that isn't a number or a word");
    }
    // "s" and "pts" are units, "is" and the like aren't plurals
    let plural = |w: &str| w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") && !["pts", "this", "was", "has", "plus", "versus"].contains(&w);
    if words.windows(2).any(|w| w[0] == "1" && plural(&bare(w[1]))) {
        return Some("one of something, in the plural");
    }
    if ["-0%", "-0.0", "\u{2212}0%", "\u{2212}0.0", "+0.0%", "()", " ,", " .", ", ,", "  "].iter().any(|bad| {
        let at = text.find(bad);
        at.is_some_and(|i| !text[i + bad.len()..].starts_with(|c: char| c.is_ascii_digit()))
    }) {
        return Some("a leftover sign, gap or bracket");
    }
    None
}

/// One word several times, as `rank` draws a tier: only the one on top is there to be read.
fn layers(all: &[Shape]) -> bool {
    let same = |s: &Shape| matches!((s, &all[0]), (Shape::Text(a), Shape::Text(b)) if a.galley.text() == b.galley.text());
    all.len() > 1 && all.iter().all(same)
}

/// Rays of light, which all begin in one place.
fn shines(all: &[Shape]) -> bool {
    let from = |s: &Shape| match s {
        Shape::Path(p) if p.closed => p.points.first().copied(),
        _ => None,
    };
    all.len() > 2 && from(&all[0]).is_some() && all.iter().all(|s| from(s) == from(&all[0]))
}

struct Page<'a> {
    ctx: &'a egui::Context,
    lines: Vec<Line>,
    /// Filled shapes so far, newest last.
    boxes: Vec<Area>,
    /// Where tooltips, menus and messages float.
    floating: Vec<Rect>,
    out: Vec<String>,
}

impl Page<'_> {
    fn filled(&mut self, area: Area, clip: Rect) {
        let seen = area.r.intersect(clip);
        if area.color.a() < 255 || !seen.is_positive() {
            return;
        }
        // whatever is under it can't be seen any more
        self.lines.retain(|l| !(seen.contains_rect(l.ink.intersect(l.clip)) && area.has_all(l.ink.intersect(l.clip))));
        let floats = self.floating.iter().any(|f| f.expand(4.).contains_rect(seen));
        for l in &mut self.lines {
            let over = seen.intersect(l.ink).intersect(l.clip);
            l.covered |= floats && over.is_positive();
            l.hidden |= !floats && over.is_positive() && area.hides(over);
        }
        self.boxes.push(area);
    }

    /// `loose` words have an outline of their own, and may hang over the edge of what they're on.
    fn text(&mut self, t: &TextShape, clip: Rect, loose: bool) {
        let say = |out: &mut Vec<String>, what: &str, text: &str| out.push(format!("{what}: \u{201c}{}\u{201d}", text.trim()));
        let whole = &t.galley.job.text;
        if whole.contains(" use of ") && whole.contains(" ID ") {
            return say(&mut self.out, "two controls share an id", whole);
        }
        if t.angle != 0. {
            return;
        }
        if let Some(why) = wording(whole) {
            say(&mut self.out, why, whole);
        }
        for s in &t.galley.job.sections {
            let part = &whole[s.byte_range.clone()];
            if let Some(c) = part.chars().find(|c| !c.is_whitespace() && !self.ctx.fonts(|f| f.has_glyph(&s.format.font_id, *c))) {
                say(&mut self.out, &format!("no picture for {c:?} (U+{:04X})", c as u32), whole);
            }
        }
        // fading changes the drawn letters, not the job they came from
        let drawn = t.galley.rows.iter().find_map(|r| r.visuals.mesh.vertices.first()).map(|v| v.color);
        let color = drawn.filter(|c| *c != Color32::PLACEHOLDER);
        let color = t.override_text_color.or(color).unwrap_or(t.fallback_color);
        if color.a() < 255 || t.opacity_factor < 1. {
            return; // on its way in or out
        }
        // icons are in the private range; a dim one means it can't be used right now
        let icon = whole.chars().all(|c| ('\u{e000}'..='\u{f8ff}').contains(&c));
        let mut on = None;
        for row in &t.galley.rows {
            let ink = row.visuals.mesh_bounds.translate(t.pos.to_vec2());
            if !ink.is_positive() || !ink.is_finite() {
                continue;
            }
            on = on.or_else(|| self.boxes.iter().rev().filter(|_| clip.contains(ink.left_center())).find(|b| b.has(ink.left_center()) && b.r.height() > ink.height()).cloned());
            if !clip.intersects(ink) {
                continue;
            }
            self.lines.push(Line { text: row.text(), ink, clip, on: on.clone().filter(|_| !loose), covered: false, hidden: false });
            if let Some(back) = on.as_ref().filter(|_| !icon).map(|b| b.color) {
                if contrast(color, back) < 3. {
                    say(&mut self.out, &format!("hard to read, {:?} on {:?}", &color.to_array()[..3], &back.to_array()[..3]), &row.text());
                }
            }
        }
    }

    fn shape(&mut self, s: &Shape, clip: Rect) {
        match s {
            Shape::Vec(all) if layers(all) => match all.last() {
                Some(Shape::Text(t)) => self.text(t, clip, true),
                _ => unreachable!(),
            },
            Shape::Vec(all) => {
                let boxes = self.boxes.len();
                all.iter().for_each(|s| self.shape(s, clip));
                if shines(all) {
                    self.boxes.truncate(boxes); // nothing is written on a ray, only on what it's shining on
                }
            }
            Shape::Rect(r) if r.fill_texture_id == egui::TextureId::default() => self.filled(Area { r: r.rect, edge: vec![], color: r.fill }, clip),
            Shape::Path(p) if p.closed => self.filled(Area { r: Rect::from_points(&p.points), edge: p.points.clone(), color: p.fill }, clip),
            Shape::Text(t) => self.text(t, clip, false),
            _ => {}
        }
    }
}

/// Everything wrong with one drawn frame, each thing once.
pub fn problems(ctx: &egui::Context, shapes: &[ClippedShape]) -> Vec<String> {
    let floating = ctx.memory(|m| {
        let layers = m.areas().visible_layer_ids();
        layers.into_iter().filter(|l| l.order > egui::Order::Background).filter_map(|l| m.area_rect(l.id)).collect()
    });
    let mut page = Page { ctx, lines: vec![], boxes: vec![], floating, out: vec![] };
    for s in shapes {
        page.shape(&s.shape, s.clip_rect);
    }
    let Page { lines, mut out, .. } = page;
    let lines: Vec<_> = lines.into_iter().filter(|l| !l.covered).collect();
    for (i, l) in lines.iter().enumerate() {
        let name = l.text.trim();
        if l.hidden {
            out.push(format!("something is in front of: \u{201c}{name}\u{201d}"));
        }
        let typed = l.clip.height() < 40.; // a text box scrolls sideways
        if !typed && (l.ink.left() < l.clip.left() - 1. || l.ink.right() > l.clip.right() + 1.) {
            out.push(format!("cut off at the side: \u{201c}{name}\u{201d}"));
        } else if l.on.as_ref().is_some_and(|b| !typed && l.ink.right() > b.across(l.ink.center().y).max + 1. || l.ink.intersect(l.clip).bottom() > b.r.bottom() + 1.) {
            out.push(format!("runs out of its box: \u{201c}{name}\u{201d}"));
        }
        for other in &lines[i + 1..] {
            let both = l.ink.intersect(l.clip).intersect(other.ink).intersect(other.clip);
            if both.width() > 1.5 && both.height() > 1.5 {
                out.push(format!("on top of each other: \u{201c}{name}\u{201d} and \u{201c}{}\u{201d}", other.text.trim()));
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

#[test]
fn clumsy_wording_is_noticed() {
    for bad in ["1 games", "Won 1 matches", "NaN%", "+NaN", "None", "a  b", "Games ()", "-0.0 pts", "\u{2212}0.0%"] {
        assert!(wording(bad).is_some(), "{bad}");
    }
    for good in ["1 game", "11 games", "1 s", "1 pts", "1 this", "-0.05%", "Information", "1 loss", "3.1 pts", "None taken?"] {
        assert_eq!(wording(good).is_some(), good.starts_with("None"), "{good}");
    }
    assert!(contrast(Color32::BLACK, Color32::WHITE) > 20.9);
}

#[test]
fn faults_are_noticed() {
    let ctx = egui::Context::default();
    setup(&ctx);
    let input = || egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(400., 300.))), ..Default::default() };
    let look = |draw: &dyn Fn(&mut Ui)| {
        let mut out = Default::default();
        for _ in 0..3 {
            out = ctx.run(input(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| draw(ui));
            });
        }
        problems(&ctx, &out.shapes)
    };
    let write = |ui: &Ui, x: f32, y: f32, text: &str, color| {
        text_at(ui, pos2(x, y), Align2::LEFT_CENTER, text, reg(14.), color);
    };
    let card = |ui: &Ui, w: f32, h: f32| {
        ui.painter().rect_filled(Rect::from_min_size(pos2(20., 100.), vec2(w, h)), 0., CARD);
    };
    let long = "Quite a lot of words in a small place";
    assert_eq!(look(&|ui| write(ui, 30., 60., "All good", TEXT)), Vec::<String>::new());
    let tier = |ui: &Ui, x: f32| {
        card(ui, 80., 40.);
        rank(ui, pos2(x, 120.), Tier::SPlus, 16.); // a bigger one is a picture
    };
    assert_eq!(look(&|ui| tier(ui, 95.)), Vec::<String>::new());
    assert!(look(&|ui| tier(ui, 395.)).iter().any(|f| f.starts_with("cut off at the side")));
    let faults: [(&str, &dyn Fn(&mut Ui)); 8] = [
        ("cut off at the side", &|ui| write(ui, 300., 60., long, TEXT)),
        ("runs out of its box", &|ui| {
            card(ui, 80., 40.);
            write(ui, 30., 120., long, TEXT);
        }),
        ("runs out of its box", &|ui| {
            card(ui, 90., 30.);
            let text = ui.painter().layout(long.into(), reg(14.), TEXT, 70.);
            ui.painter().galley(pos2(30., 105.), text, TEXT);
        }),
        ("on top of each other", &|ui| {
            write(ui, 30., 60., "One thing", TEXT);
            write(ui, 60., 64., "Another", TEXT);
        }),
        ("something is in front of", &|ui| {
            write(ui, 30., 120., long, TEXT);
            card(ui, 60., 40.);
        }),
        ("hard to read", &|ui| {
            card(ui, 200., 40.);
            write(ui, 30., 120., "Whisper", CARD_HI);
        }),
        ("no picture for", &|ui| write(ui, 30., 60., "\u{10fffd}", TEXT)),
        ("two controls share an id", &|ui| {
            for y in [40., 80.] {
                ui.interact(Rect::from_min_size(pos2(20., y), vec2(50., 20.)), egui::Id::new("same"), Sense::click());
            }
        }),
    ];
    for (what, draw) in faults {
        let found = look(draw);
        assert!(found.iter().any(|f| f.starts_with(what)), "{what}: {found:?}");
    }
    // a tooltip hides what's behind it
    let hidden = look(&|ui| {
        write(ui, 30., 120., long, TEXT);
        egui::Area::new("tip".into()).order(egui::Order::Tooltip).fixed_pos(pos2(20., 100.)).show(ui.ctx(), |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(60., 40.), Sense::hover());
            ui.painter().rect_filled(r, 0., CARD);
            write(ui, 30., 120., "Tip", TEXT);
        });
    });
    assert_eq!(hidden, Vec::<String>::new());
}
