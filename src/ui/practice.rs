//! Between games: replay past offers, then made-up ones, and pick the strongest card.
use super::*;
use crate::draft::{self, Dice, Question};
use crate::face::reacts;
use crate::history::{self, Group};

/// How many answers stay on the page.
const LATELY: usize = 10;

#[derive(Default)]
pub(super) struct Practice {
    pub(super) question: Option<Question>,
    pub(super) answer: Option<u32>,
    /// How many saved offers have been asked; made-up ones follow.
    asked: usize,
    /// Champion for the next made-up offer, while its data loads.
    next_champion: Option<u32>,
    right: usize,
    /// Right answers in a row.
    streak: usize,
    total: usize,
    /// The best card of each offer lately and whether it was chosen, the oldest first.
    lately: std::collections::VecDeque<(u32, bool)>,
    pub(super) dice: Option<Dice>,
}

#[cfg(test)]
impl Practice {
    pub(super) fn answered(&mut self, all: &[(u32, bool)]) {
        self.lately = all.iter().copied().collect();
        self.total = all.len();
        self.right = all.iter().filter(|a| a.1).count();
        self.streak = all.iter().rev().take_while(|a| a.1).count();
    }
}

impl App {
    /// The next question, or None while a champion's data is loading.
    fn next_question(&mut self, meta: &Meta) -> Option<Question> {
        let past = draft::past_questions(&self.history_records);
        if let Some(q) = past.into_iter().nth(self.practice.asked) {
            self.practice.asked += 1;
            return Some(q);
        }
        let mut played: Vec<u32> = history::summarize(&self.history_records, Group::Champion).iter().take(12).map(|r| r.0).collect();
        played.retain(|id| meta.champs.contains_key(&id.to_string()));
        if played.is_empty() {
            played = self.champ_rows.iter().take(12).map(|r| r.cid).collect();
        }
        if played.is_empty() {
            return None;
        }
        let dice = self.practice.dice.get_or_insert_with(|| Dice(crate::collection::now_ms()));
        let cid = *self.practice.next_champion.get_or_insert_with(|| played[dice.below(played.len())]);
        let Some(detail) = self.data.champ_cached(cid) else {
            self.data.load_async(format!("champ{cid}"), move |d| d.champ(cid).map(|_| ()), repaint);
            return None;
        };
        let kit = self.kit(cid);
        if kit.is_none() && self.cfg.aramkit && self.data.load_error(&format!("builds{cid}")).is_none() {
            return None;
        }
        // one of the builds people play, the common ones more often
        let dice = self.practice.dice.as_mut()?;
        let build = kit.as_ref().and_then(|k| {
            let mut left = dice.next();
            let real = || k.list.iter().enumerate().filter(|(_, b)| b.share >= 0.05);
            left *= real().map(|(_, b)| b.share).sum::<f64>();
            let hit = real().find(|(_, b)| {
                left -= b.share;
                left <= 0.
            });
            hit.map(|(i, _)| i)
        });
        let ratings = self.ratings_for(meta, &detail, cid, build);
        self.practice.next_champion = None;
        let build = build.zip(kit).map(|(i, k)| k.list[i].key.clone()).unwrap_or_default();
        Some(Question { build, ..draft::made_up(meta, &ratings, cid, self.practice.dice.as_mut()?)? })
    }

    pub(super) fn practice(&mut self, ui: &mut Ui, meta: &Meta) {
        if self.practice.question.is_none() {
            self.practice.question = self.next_question(meta);
            self.practice.answer = None;
        }
        let Some(q) = self.practice.question.clone() else {
            let failed = self.practice.next_champion.and_then(|cid| self.data.load_error(&format!("champ{cid}")));
            match failed {
                Some(e) => {
                    ui.colored_label(BAD, format!("Couldn't load a practice offer: {e}"));
                    if button(ui, "Try another champion").clicked() {
                        self.practice.next_champion = None;
                    }
                }
                None => skeleton(ui, 4, 60.),
            }
            return;
        };
        let answer = self.practice.answer;
        let art = self.behind(meta, q.champion, 0.7);
        ui.horizontal(|ui| {
            if !art {
                let image = meta.champs.get(&q.champion.to_string()).map(|c| c.image.clone()).unwrap_or_default();
                let tex = self.tex(ui.ctx(), &image);
                icon(ui, tex, 74., ROUND);
                ui.add_space(6.);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.;
                ui.label(RichText::new(meta.champ_name(q.champion)).font(heavy(40.)));
                let build = if q.build.is_empty() { String::new() } else { format!(", {} build", crate::builds::name(&q.build)) };
                ui.label(RichText::new(format!("Round {}{build}. Which card wins most here?", q.round)).font(semi(16.)));
                let source = if q.took.is_some() { "This offer is from one of your games." } else { "A made-up offer with this patch's numbers." };
                ui.colored_label(DIM, source);
            });
        });
        ui.add_space(14.);
        // the cards are as high as the page leaves room for, with the creature under them
        let high = (ui.ctx().screen_rect().bottom() - ui.cursor().top() - 206.).clamp(286., 420.);
        let k = (high / 286.).min(1.3);
        let best = q.best();
        // 1, 2 and 3 pick a card; Enter goes on
        let key = ui.input(|i| {
            [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3].iter().position(|k| i.key_pressed(*k)).and_then(|n| q.cards.get(n)).map(|c| c.0)
        });
        let next = ui.input(|i| i.key_pressed(egui::Key::Enter)) && ui.memory(|m| m.focused().is_none());
        let mut chosen = key.filter(|_| answer.is_none());
        // how long the answer has been there
        let age = age_of(ui.ctx(), "answer", (q.champion, q.cards.iter().map(|c| c.0).collect::<Vec<_>>(), answer));
        if answer.is_some() && age < 1.2 {
            ui.ctx().request_repaint();
        }
        split(ui, 16., &vec![1.; q.cards.len()], |cols| {
            for (i, (ui, (id, (rank, of), tier))) in cols.iter_mut().zip(&q.cards).enumerate() {
                let Some(info) = meta.augs.get(&id.to_string()) else {
                    ui.label(format!("Augment #{id}"));
                    continue;
                };
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, answer.is_none(), &info.name_en));
                let right = answer.is_some() && *id == best;
                let wrong = answer == Some(*id) && !right;
                let faded = answer.is_some() && !right && !wrong;
                let rarity = RARITIES.iter().position(|x| x.0 == info.rarity);
                let back = match answer {
                    // the best one is yellow, as in a match
                    _ if right => ACCENT,
                    None if resp.hovered() || resp.has_focus() => CARD_HI,
                    _ => CARD,
                };
                let (edge, line) = frame_shapes(r.shrink(1.5), 18., rarity.filter(|_| !faded), back, if right { 4. } else { 2. });
                ui.painter().add(edge);
                let inner = r.shrink2(vec2(20., 22.));
                let art = Rect::from_center_size(pos2(r.center().x, inner.top() + 38. * k), egui::Vec2::splat(76. * k));
                if right {
                    ui.painter().add(rays(art.center(), &cut_corners(r.shrink(1.5), 18.), rgb(crate::face::LIGHT), turning(ui.ctx(), 1.)));
                }
                ui.painter().add(line);
                aug_token(ui, art, self.images.get(ui.ctx(), &meta.aug_icon(*id).unwrap_or_default()), rarity.filter(|_| !faded));
                if answer.is_none() {
                    paint_key(ui, r.min + vec2(18., 28.), &(i + 1).to_string(), 13.);
                }
                let (ink, small) = if right { (INK, INK) } else if faded { (DIM, FAINT) } else { (TEXT, DIM) };
                let center = |ui: &Ui, y: f32, text: String, font: egui::FontId, color: Color32, rows: usize| {
                    let mut job = egui::text::LayoutJob::simple(text, font, color, inner.width());
                    job.halign = Align::Center;
                    job.wrap.max_rows = rows;
                    let galley = ui.fonts(|f| f.layout_job(job));
                    let h = galley.size().y;
                    ui.painter().galley(pos2(r.center().x, y), galley, color);
                    y + h
                };
                let y = center(ui, art.bottom() + 9. * k, info.name_en.clone(), heavy(20. * k), ink, 2);
                let words = 13. * k.min(1.12);
                let rows = ((r.bottom() - 46. * k - y - 6.) / (words * 1.31)).max(1.) as usize; // the answer goes underneath
                center(ui, y + 6., clean_desc(&info.desc_en), reg(words), small, rows);
                if answer.is_some() {
                    let color = if right { INK } else if wrong { BAD } else { DIM };
                    let took = if q.took == Some(*id) { ", you took it" } else { "" };
                    center(ui, r.bottom() - 40. * k, format!("{} of {of}{took}", ordinal(*rank)), semi(15. * k), color, 1);
                    // their letters come down one after the other
                    if let Some(tier) = tier {
                        let (middle, from) = (r.right_top() + vec2(-46., 44.) * k, 0.08 + 0.12 * i as f32);
                        ui.painter().add(art::landing(art::rank(ui.ctx(), middle, *tier, 58. * k), middle, done(age, from, from + 0.18)));
                    }
                } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    chosen = Some(*id);
                }
            }
        });
        if let Some(id) = chosen {
            self.practice.answer = Some(id);
            self.practice.total += 1;
            self.practice.right += usize::from(id == best);
            self.practice.streak = if id == best { self.practice.streak + 1 } else { 0 };
            self.practice.lately.push_back((best, id == best));
            if self.practice.lately.len() > LATELY {
                self.practice.lately.pop_front();
            }
        }
        let place = |id: u32| q.cards.iter().find(|c| c.0 == id).map_or(0, |c| c.1 .0);
        // the creature has seen it: three in a row set it on fire
        let mood = match answer {
            None => 0.5,
            Some(a) if a == best => if self.practice.streak > 2 { 1. } else { crate::face::AYE },
            Some(a) => if q.cards.iter().all(|c| c.1 .0 <= place(a)) { 0.03 } else { 0.3 },
        };
        self.mark.about(mood);
        let room = ui.ctx().screen_rect().bottom() - ui.cursor().top() - 26.;
        let side = (room * 0.7).clamp(58., 118.);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), (side * 1.38).max(96.)), Sense::hover());
        let up = if answer == Some(best) && pace(ui.ctx(), 1.) > 0. { reacts(mood, age as f64).1 } else { 0. };
        let stands = Rect::from_min_size(pos2(r.left() + side * 0.2, r.bottom() - side * (1. + up as f32)), vec2(side, side));
        if answer.is_some() {
            shine(ui.ctx(), burst(stands.center(), side * 4., mark::light(mood).gamma_multiply(done(age, 0., 0.3)), turning(ui.ctx(), mood)));
        }
        self.mark.place(ui, "practice", stands);
        let score = self.score(ui, meta, r);
        let mut says = ui.new_child(egui::UiBuilder::new().max_rect(r.with_min_x(stands.right() + side * 0.35).with_max_x(score - 20.)).layout(Layout::left_to_right(Align::Center)));
        let ui = &mut says;
        let Some(a) = answer else {
            ui.add(egui::Label::new(RichText::new("Click a card or press 1, 2 or 3. Your pairs can still make another card the better pick in a real game.").color(DIM)).wrap());
            return;
        };
        let (word, ink, text) = if a == best {
            ("Right", GOOD, "That's the strongest of the three.".to_string())
        } else {
            let behind = place(a).saturating_sub(place(best));
            ("Nope", BAD, format!("{} is stronger here, by {}.", crate::combos::name(meta, best), count(behind as u64, "place")))
        };
        label(ui, word, 26., ink, INK);
        ui.add_space(8.);
        ui.vertical(|ui| {
            ui.add_space((r.height() - 70.) / 2.);
            ui.add(egui::Label::new(RichText::new(text).font(semi(16.))).wrap());
            ui.add_space(2.);
            if primary(ui, "Next offer").on_hover_text("Enter").clicked() || next {
                self.practice.question = None;
            }
        });
    }

    /// The last answers on the right of `r`, with a place for each one to come. Returns where they start.
    fn score(&mut self, ui: &mut Ui, meta: &Meta, r: Rect) -> f32 {
        const GAP: f32 = 6.;
        let across = LATELY / 2;
        let side = ((r.height() - 34.) / 2. - GAP).clamp(24., 46.);
        let all = Rect::from_min_size(
            pos2(r.right() - (side + GAP) * across as f32 + GAP, r.bottom() - (side + GAP) * 2.),
            vec2((side + GAP) * across as f32 - GAP, side * 2. + GAP),
        );
        let p = &self.practice;
        let head = if p.total == 0 { "Your score".into() } else { format!("{} of {} right", p.right, p.total) };
        let right = text_at(ui, all.left_top() - vec2(0., 7.), Align2::LEFT_BOTTOM, &head, heavy(17.), TEXT).right();
        if p.streak > 1 && right + 60. < all.right() {
            text_at(ui, pos2(all.right(), all.top() - 8.), Align2::RIGHT_BOTTOM, &format!("{} in a row", p.streak), semi(13.), GOOD);
        }
        for i in 0..LATELY {
            let at = Rect::from_min_size(all.min + vec2((i % across) as f32, (i / across) as f32) * (side + GAP), egui::Vec2::splat(side));
            let Some(&(id, right)) = self.practice.lately.get(i) else {
                ui.painter().rect_filled(at, INNER, CARD);
                continue;
            };
            // the newest one lands
            let grown = if i + 1 == self.practice.lately.len() { done(age_of(ui.ctx(), "score", self.practice.total), 0.1, 0.26) } else { 1. };
            if grown < 1. {
                ui.ctx().request_repaint();
            }
            let at = Rect::from_center_size(at.center(), at.size() * grown);
            let ink = if right { GOOD } else { BAD };
            ui.painter().rect_filled(at, INNER, ink);
            if grown == 1. {
                let tex = self.tex(ui.ctx(), &meta.aug_icon(id).unwrap_or_default());
                paint_icon(ui, at.shrink(3.), None, 4.);
                if tex.is_some() {
                    paint_icon(ui, at.shrink(3.), tex, 4.);
                }
                let tip = format!("{}: {}", if right { "Right" } else { "Missed" }, crate::combos::name(meta, id));
                ui.interact(at, ui.id().with(("score", i)), Sense::hover()).on_hover_text(tip);
            }
        }
        all.left()
    }
}
