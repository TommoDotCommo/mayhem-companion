//! Both teams during a match: who is ahead in items, who is dead, and what the draft gives you.
use super::*;
use crate::board::{Board, Row};
use crate::facts::thousands;
use crate::matchup::Matchup;

const PHYSICAL: Color32 = Color32::from_rgb(0xf0, 0x9a, 0x5a);
const MAGIC: Color32 = Color32::from_rgb(0x6f, 0x9c, 0xff);

impl App {
    /// Your team on the left, theirs on the right, each with the richest player first.
    pub(super) fn teams(&mut self, ui: &mut Ui, meta: &Meta, board: Option<&Board>, matchup: Option<&Matchup>) {
        let Some(b) = board else {
            if let Some(m) = matchup {
                self.line_up(ui, meta, m);
            }
            return;
        };
        let mut sides = b.rows.clone();
        for side in &mut sides {
            side.sort_by_key(|r| std::cmp::Reverse((r.gold, r.level)));
        }
        section_with(ui, "Both teams", |ui| {
            for (ours, left) in b.inhibitors.iter().rev() {
                let whose = if *ours { "Your" } else { "Their" };
                chip(ui, &format!("{whose} inhibitor {}:{:02}", left / 60, left % 60), TEXT, CARD_HI).on_hover_text("Until it's back");
            }
            if let Some(c) = &b.call {
                chip(ui, &format!("{}: {}", c.word(), c.why()), BG, if c.push { GOOD } else { BAD });
            }
        });
        let mut open = None;
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.;
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::hover());
            let (y, [a, e]) = (r.center().y, b.gold());
            text_at(ui, pos2(r.left() + 4., y), Align2::LEFT_CENTER, &format!("Your items: {} gold", thousands(a as u64)), semi(14.), DIM);
            text_at(ui, pos2(r.right() - 4., y), Align2::RIGHT_CENTER, &format!("Theirs: {} gold", thousands(e as u64)), semi(14.), DIM);
            let lead = b.lead();
            let by = thousands(lead.unsigned_abs() as u64);
            let (word, ink) = match lead {
                l if l.unsigned_abs() < 500 => ("About even".to_string(), DIM),
                l if l > 0 => (format!("{by} ahead"), GOOD),
                _ => (format!("{by} behind"), BAD),
            };
            text_at(ui, pos2(r.center().x, y), Align2::CENTER_CENTER, &word, heavy(18.), ink);
            let top = sides.iter().flatten().map(|r| r.gold).max().unwrap_or(0).max(1);
            for i in 0..sides[0].len().max(sides[1].len()) {
                let pair = [sides[0].get(i), sides[1].get(i)];
                let gold = pair.map(|r| r.map_or(0, |r| r.gold));
                split(ui, 12., &[1., 1.], |cols| {
                    for (s, ui) in cols.iter_mut().enumerate() {
                        let Some(r) = pair[s] else { continue };
                        // the colour marks which of the two is clearly richer
                        let ahead = gold[s] as f32 > gold[1 - s] as f32 * 1.1;
                        let ink = if ahead { [GOOD, BAD][s] } else { FAINT };
                        if self.player(ui, meta, r, s == 1, r.gold as f32 / top as f32, ink) {
                            open = Some(r.champ);
                        }
                    }
                });
            }
        });
        if let Some(cid) = open.filter(|c| *c > 0) {
            self.show_champion(cid);
        }
    }

    /// The ten champions, before there is anything to compare.
    fn line_up(&mut self, ui: &mut Ui, meta: &Meta, m: &Matchup) {
        section(ui, "Both teams");
        let mut open = None;
        card(ui, |ui| {
            split(ui, 40., &[1., 1.], |cols| {
                for (s, (ui, team)) in cols.iter_mut().zip([&m.ours, &m.theirs]).enumerate() {
                    ui.label(RichText::new(["Your team", "Their team"][s]).font(semi(13.5)).color(DIM));
                    split(ui, 8., &vec![1.; team.len().max(5)], |cells| {
                        for (ui, cid) in cells.iter_mut().zip(team) {
                            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 84.), Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(r, 7., CARD_HI);
                            }
                            let info = meta.champs.get(&cid.to_string());
                            let tex = self.tex(ui.ctx(), &info.map(|c| c.image.clone()).unwrap_or_default());
                            paint_icon(ui, Rect::from_center_size(pos2(r.center().x, r.top() + 32.), vec2(52., 52.)), tex, 8.);
                            let name = meta.champ_name(*cid);
                            let w = ui.painter().layout_no_wrap(name.into(), semi(13.), TEXT).size().x.min(r.width());
                            clipped_text(ui, pos2(r.center().x - w / 2., r.top() + 62.), name, semi(13.), TEXT, r.width());
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                open = Some(*cid);
                            }
                        }
                    });
                }
            });
        });
        if let Some(cid) = open {
            self.show_champion(cid);
        }
    }

    /// One player, mirrored for the enemy side; `share` is how long their bar is next to the longest.
    fn player(&mut self, ui: &mut Ui, meta: &Meta, p: &Row, flip: bool, share: f32, color: Color32) -> bool {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
        if p.me || resp.hovered() {
            ui.painter().rect_filled(r, 7., if resp.hovered() { CARD_HI } else { CARD });
        }
        // x counts from the outside edge inward
        let x = |d: f32| if flip { r.right() - d } else { r.left() + d };
        let y = r.center().y;
        let art = Rect::from_center_size(pos2(x(23.), y), vec2(34., 34.));
        let info = meta.champs.get(&p.champ.to_string());
        let tex = self.tex(ui.ctx(), &info.map(|c| c.image.clone()).unwrap_or_default());
        paint_icon(ui, art, tex, 6.);
        if let Some(s) = p.dead {
            ui.painter().rect_filled(art, 6., Color32::from_black_alpha(190));
            text_at(ui, art.center(), Align2::CENTER_CENTER, &s.to_string(), heavy(17.), TEXT);
        }
        let champ = meta.champ_name(p.champ);
        let name = if p.me { format!("{champ} (you)") } else { champ.to_string() };
        let ink = if p.dead.is_some() { DIM } else { TEXT };
        let room = 118.;
        let line = |y: f32, text: &str, font: egui::FontId, ink: Color32| {
            let w = ui.painter().layout_no_wrap(text.into(), font.clone(), ink).size().x.min(room);
            clipped_text(ui, pos2(if flip { x(48.) - w } else { x(48.) }, y), text, font, ink, room);
        };
        line(y - 18., &name, semi(14.), ink);
        let [k, d, a] = p.score;
        line(y + 1., &format!("{k}/{d}/{a}, level {}", p.level), reg(12.5), DIM);
        // the bars of both sides start in the middle of the card
        let inner = r.width() - 8.;
        let far = if flip { Align2::LEFT_CENTER } else { Align2::RIGHT_CENTER };
        text_at(ui, pos2(x(inner), y), far, &thousands(p.gold as u64), semi(13.5), if color == FAINT { DIM } else { color });
        let (from, to) = (inner - 54., 176.);
        if from > to + 20. {
            let end = from - (from - to) * share.clamp(0.01, 1.);
            ui.painter().rect_filled(Rect::from_two_pos(pos2(x(from), y - 4.), pos2(x(end), y + 4.)), 4., color);
        }
        let tip = match p.dead {
            Some(s) => format!("{champ}, back in {s} s"),
            None => champ.to_string(),
        };
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked()
    }

    /// The chance the ten champions give you, what each side brings, and what to do about it.
    pub(super) fn draft(&mut self, ui: &mut Ui, m: &Matchup) {
        if m.chance.is_none() && m.traits.is_empty() {
            return;
        }
        section(ui, "The draft");
        split(ui, 14., &[1., 1.], |cols| {
            card(&mut cols[0], |ui| {
                ui.set_width(ui.available_width());
                if let Some(c) = m.chance {
                    let resp = ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{:.0}%", c * 100.)).font(heavy(34.)));
                        ui.label(RichText::new("to win, going by the champions alone").font(reg(13.5)).color(DIM));
                    });
                    resp.response.on_hover_text("From arammeta's model of both teams' champions, damage and roles. It knows nothing about the players or what has happened since.");
                    share_bar(ui, c as f32, [GOOD, BAD]);
                    ui.add_space(8.);
                }
                for (side, share) in ["Your damage", "Their damage"].iter().zip(m.physical) {
                    let Some(p) = share else { continue };
                    ui.label(RichText::new(format!("{side}: {p}% physical, {}% magic", 100 - p)).font(semi(13.5)));
                    share_bar(ui, p as f32 / 100., [PHYSICAL, MAGIC]);
                    ui.add_space(4.);
                }
            });
            card(&mut cols[1], |ui| {
                ui.set_width(ui.available_width());
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.), Sense::hover());
                text_at(ui, r.left_center(), Align2::LEFT_CENTER, "Your team", semi(13.), DIM);
                text_at(ui, r.right_center(), Align2::RIGHT_CENTER, "Their team", semi(13.), DIM);
                for (name, ours, theirs) in &m.traits {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.), Sense::hover());
                    text_at(ui, r.center(), Align2::CENTER_CENTER, name, reg(13.), TEXT);
                    let room = r.width() / 2. - 54.;
                    for (s, (own, other)) in [(ours, theirs), (theirs, ours)].into_iter().enumerate() {
                        // 0 is a usual team, so it fills half
                        let w = room * ((own + 2.2) / 4.4).clamp(0.04, 1.);
                        let ink = if own - other >= 0.6 { [GOOD, BAD][s] } else { FAINT };
                        let c = r.center();
                        let start = if s == 0 { c.x - 54. } else { c.x + 54. };
                        let end = if s == 0 { start - w } else { start + w };
                        ui.painter().rect_filled(Rect::from_two_pos(pos2(start, c.y - 4.), pos2(end, c.y + 4.)), 4., ink);
                    }
                    resp.on_hover_text("Compared with a usual team of five");
                }
            });
        });
        for tip in &m.tips {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(3., 18.), Sense::hover());
                ui.painter().rect_filled(r, 1.5, FAINT);
                ui.add(egui::Label::new(tip).wrap());
            });
        }
    }
}

/// Two parts of a whole.
fn share_bar(ui: &mut Ui, share: f32, inks: [Color32; 2]) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.), Sense::hover());
    let cut = r.left() + (r.width() - 3.) * share.clamp(0.02, 0.98);
    ui.painter().rect_filled(Rect::from_min_max(r.min, pos2(cut, r.bottom())), 4., inks[0]);
    ui.painter().rect_filled(Rect::from_min_max(pos2(cut + 3., r.top()), r.max), 4., inks[1]);
}
