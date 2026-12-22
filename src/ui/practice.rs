//! Between games: replay past offers, then made-up ones, and pick the strongest card.
use super::*;
use crate::draft::{self, Dice, Question};
use crate::history::{self, Group};

#[derive(Default)]
pub(super) struct Practice {
    question: Option<Question>,
    answer: Option<u32>,
    /// How many saved offers have been asked; made-up ones follow.
    asked: usize,
    /// Champion for the next made-up offer, while its data loads.
    next_champion: Option<u32>,
    right: usize,
    total: usize,
    dice: Option<Dice>,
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
        let ratings = self.ratings_for(meta, &detail, cid);
        self.practice.next_champion = None;
        draft::made_up(meta, &ratings, cid, self.practice.dice.as_mut()?)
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
                    if ui.button("Try another champion").clicked() {
                        self.practice.next_champion = None;
                    }
                }
                None => {
                    ui.spinner();
                }
            }
            return;
        };
        let answer = self.practice.answer;
        ui.horizontal(|ui| {
            let image = meta.champs.get(&q.champion.to_string()).map(|c| c.image.clone()).unwrap_or_default();
            let tex = self.tex(ui.ctx(), &image);
            icon(ui, tex, 46., 8.);
            ui.vertical(|ui| {
                ui.label(RichText::new(format!("{} · round {}", meta.champ_name(q.champion), q.round)).font(bold(20.)));
                let source = if q.took.is_some() { "From one of your games" } else { "Made-up offer with this patch's numbers" };
                ui.colored_label(DIM, format!("{source}. Which card has the highest win rate here?"));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.practice.total > 0 {
                    ui.label(RichText::new(format!("{} / {}", self.practice.right, self.practice.total)).font(bold(22.)).color(ACCENT));
                }
            });
        });
        ui.add_space(8.);
        let best = q.best();
        ui.columns(q.cards.len(), |cols| {
            for (ui, (id, (rank, of))) in cols.iter_mut().zip(&q.cards) {
                let Some(info) = meta.augs.get(&id.to_string()) else {
                    ui.label(format!("Augment #{id}"));
                    continue;
                };
                let edge = match answer {
                    Some(_) if *id == best => GOOD,
                    Some(a) if *id == a => BAD,
                    _ => BORDER,
                };
                let shown = egui::Frame::none()
                    .fill(CARD)
                    .stroke(Stroke::new(if edge == BORDER { 1.0_f32 } else { 2. }, edge))
                    .rounding(Rounding::same(12.))
                    .inner_margin(Margin::same(14.))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(210.);
                        let tex = self.images.get(ui.ctx(), &meta.aug_icon(*id).unwrap_or_default());
                        icon(ui, tex, 44., 8.);
                        ui.label(RichText::new(&info.name_en).font(bold(17.)));
                        if let Some((_, rarity, color)) = RARITIES.iter().find(|r| r.0 == info.rarity) {
                            ui.label(RichText::new(*rarity).font(semi(12.)).color(rgb(*color)));
                        }
                        ui.label(RichText::new(clean_desc(&info.desc_en)).font(reg(13.)).color(DIM));
                        if answer.is_some() {
                            let color = if *id == best { GOOD } else { TEXT };
                            ui.label(RichText::new(format!("{} of {of}", ordinal(*rank))).font(bold(16.)).color(color));
                            if q.took == Some(*id) {
                                ui.colored_label(ACCENT, "You took this one");
                            }
                        }
                    })
                    .response
                    .interact(Sense::click());
                if answer.is_none() && shown.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.practice.answer = Some(*id);
                    self.practice.total += 1;
                    self.practice.right += usize::from(*id == best);
                }
            }
        });
        ui.add_space(8.);
        if let Some(a) = self.practice.answer {
            let place = |id: u32| q.cards.iter().find(|c| c.0 == id).map(|c| c.1 .0).unwrap_or(0);
            let (text, color) = if a == best {
                ("Right: that's the strongest of the three.".to_string(), GOOD)
            } else {
                let behind = place(a).saturating_sub(place(best));
                (format!("{} is stronger here, by {behind} places.", crate::combos::name(meta, best)), WARN)
            };
            ui.label(RichText::new(text).font(semi(15.)).color(color));
            if ui.button("Next offer").clicked() {
                self.practice.question = None;
            }
        }
        ui.small("Ranks come from win rates for this champion and round. Your build and pairs can still make another card the better pick.");
    }
}
