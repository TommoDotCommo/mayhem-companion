//! What the letters mean: every tier as a step, from the worst to the best, with what the creature makes of it
//! on top. The better it is, the more goes on there.
use super::*;
use crate::config::Cutoffs;
use crate::face::{mood, FEET};
use egui::{Shape, Vec2};

/// What the people who play it call something like that.
pub(super) fn word(tier: Tier) -> &'static str {
    match tier {
        Tier::SPlus => "Broken",
        Tier::S => "Cracked",
        Tier::A => "Solid",
        Tier::B => "Fine",
        Tier::C => "Mid",
        Tier::D => "Grief",
        Tier::F => "Int",
    }
}

/// From where to where it goes: "+2 to +3.5 points". `say` gets percent.
fn range(tier: Tier, c: &Cutoffs, unit: &str, say: fn(f64) -> String) -> String {
    let least = [c.s_plus, c.s, c.a, c.b, c.c, c.d].map(|v| say((v * 1_000.).round() / 10.));
    match tier as usize {
        0 => format!("{}{unit} or more", least[0]),
        i if i < least.len() => format!("{} to {}{unit}", least[i], least[i - 1]),
        _ => format!("less than {}{unit}", least[least.len() - 1]),
    }
}

/// What it takes to get this letter: cards are compared with the champion's average, champions with 50%.
fn takes(tier: Tier, cards: &Cutoffs, champions: &Cutoffs) -> String {
    let cards = range(tier, cards, " points", |v| if v < 0. { format!("\u{2212}{}", -v) } else { format!("+{v}") });
    let champions = range(tier, champions, "%", |v| (50. + v).to_string());
    format!("Cards: {cards} against the champion's average\nChampions: win rate {champions}")
}

impl App {
    pub(super) fn ladder(&mut self, ui: &mut Ui) {
        section(ui, "Every card and champion gets a letter");
        // the steps leave room for it
        let room = ui.available_rect_before_wrap();
        let mut note = ui.new_child(egui::UiBuilder::new().max_rect(room.with_max_x(room.center().x)));
        note.colored_label(DIM, "It goes by win rate. Point at a step for the numbers.");
        self.steps(ui);
    }

    pub(super) fn steps(&mut self, ui: &mut Ui) {
        let count = Tier::ALL.len() as f32;
        let step = ui.available_width() / count;
        // it's drawn for steps this wide
        let k = (step / 175.).clamp(0.6, 1.3);
        let (side, low, rise, foot) = (104. * k, 112. * k, 19. * k, 32. * k);
        let ctx = ui.ctx().clone();
        let (all, _) = ui.allocate_exact_size(vec2(step * count, low + rise * (count - 1.) + side * 1.36), Sense::hover());
        let Some(age) = seen_for(ui, all).filter(|_| ui.is_rect_visible(all)) else { return };
        // they come up one after the other
        let up = |n: f32| (0.03 * n, 0.03 * n + 0.22);
        if age < up(count).1 {
            ctx.request_repaint();
        }
        for (i, tier) in Tier::ALL.into_iter().rev().enumerate() {
            let n = i as f32;
            let high = (low + rise * n) * done(age, up(n).0, up(n).1);
            // whole pixels, or there'd be a line between two of them
            let x = |n: f32| ui.painter().round_to_pixel(all.left() + step * n);
            let r = Rect::from_min_max(pos2(x(n), all.bottom() - high), pos2(x(n + 1.), all.bottom()));
            let resp = ui.interact(r.with_min_y(r.top() - side), ui.id().with(("step", i)), Sense::hover());
            let mood = mood(tier, 0.5);
            if resp.hovered() {
                self.mark.over(mood);
            }
            let ink = rgb(tier.edge_rgb());
            let tint = |part: f32| CARD.lerp_to_gamma(ink, part);
            let front = tint(if resp.hovered() { 0.78 } else { 0.6 });
            let [left, right] = [i == 0, i + 1 == Tier::ALL.len()].map(|end| if end { ROUND } else { 0. });
            let edge = outline(r, [left, right, right, left]);
            let p = ui.painter();
            p.add(Shape::convex_polygon(edge.clone(), front, Stroke::NONE));
            // S+ is as wide as two of the others
            let size = (62. + 6. * n) * k * if tier == Tier::SPlus { 0.86 } else { 1. };
            let middle = pos2(r.center().x, r.top() + 4. * k + (high - foot) * 0.5);
            p.add(glow(&ctx, mood, middle, &edge, [front, tint(1.)]));
            p.rect_filled(r.with_max_y(r.top() + 4.), Rounding { nw: left, ne: right, ..Default::default() }, rgb(tier.rgb()));
            let ledge = r.with_min_y(r.top().max(r.bottom() - foot));
            p.rect_filled(ledge, Rounding { sw: left, se: right, ..Default::default() }, tint(0.2));
            if high > foot + size {
                rank(ui, middle, tier, size);
                text_at(ui, ledge.center(), Align2::CENTER_CENTER, word(tier), semi(15. * k.max(0.8)), TEXT);
            }
            let stands = Rect::from_min_size(pos2(r.center().x - side / 2., r.top() - side * (1. - FEET)), Vec2::splat(side));
            shine(&ctx, burst(stands.center(), side * 2.4, ink.gamma_multiply(crate::face::glow(mood) * 0.6), turning(&ctx, mood)));
            self.mark.place_in(ui, tier.label(), stands, mood);
            resp.on_hover_text(takes(tier, &self.cfg.tier_cutoffs, &self.cfg.champion_tier_cutoffs));
        }
    }
}

#[test]
fn says_what_a_letter_takes() {
    let cfg = Config::default();
    let says = |tier| takes(tier, &cfg.tier_cutoffs, &cfg.champion_tier_cutoffs);
    assert_eq!(says(Tier::SPlus), "Cards: +3.5 points or more against the champion's average\nChampions: win rate 55% or more");
    assert_eq!(says(Tier::B), "Cards: \u{2212}1 to +0.8 points against the champion's average\nChampions: win rate 49 to 51.2%");
    assert_eq!(says(Tier::F), "Cards: less than \u{2212}4 points against the champion's average\nChampions: win rate less than 46%");
}
