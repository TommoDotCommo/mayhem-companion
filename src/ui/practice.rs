//! Between games: replay past offers, then made-up ones, and pick the strongest card.
use super::*;
use crate::draft::{self, Dice, Question};
use crate::history::{self, Group};

#[derive(Default)]
pub(super) struct Practice {
    pub(super) question: Option<Question>,
    pub(super) answer: Option<u32>,
    /// How many saved offers have been asked; made-up ones follow.
    asked: usize,
    /// Champion for the next made-up offer, while its data loads.
    next_champion: Option<u32>,
    right: usize,
    total: usize,
    pub(super) dice: Option<Dice>,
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
            icon(ui, tex, 56., 8.);
            ui.add_space(4.);
            ui.vertical(|ui| {
                let build = if q.build.is_empty() { String::new() } else { format!(" with {}", crate::builds::name(&q.build)) };
                ui.label(RichText::new(format!("{}{build}, round {}", meta.champ_name(q.champion), q.round)).font(heavy(24.)));
                let source = if q.took.is_some() { "This offer is from one of your games." } else { "A made-up offer with this patch's numbers." };
                ui.colored_label(DIM, format!("{source} Which card wins most here?"));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.practice.total > 0 {
                    ui.label(RichText::new(format!("{} of {} right", self.practice.right, self.practice.total)).font(heavy(20.)));
                }
            });
        });
        ui.add_space(12.);
        let best = q.best();
        // 1, 2 and 3 pick a card; Enter goes on
        let key = ui.input(|i| {
            [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3].iter().position(|k| i.key_pressed(*k)).and_then(|n| q.cards.get(n)).map(|c| c.0)
        });
        let next = ui.input(|i| i.key_pressed(egui::Key::Enter)) && ui.memory(|m| m.focused().is_none());
        let mut chosen = key.filter(|_| answer.is_none());
        split(ui, 16., &vec![1.; q.cards.len()], |cols| {
            for (ui, (id, (rank, of))) in cols.iter_mut().zip(&q.cards) {
                let Some(info) = meta.augs.get(&id.to_string()) else {
                    ui.label(format!("Augment #{id}"));
                    continue;
                };
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 300.), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, answer.is_none(), &info.name_en));
                let right = answer.is_some() && *id == best;
                let wrong = answer == Some(*id) && !right;
                let faded = answer.is_some() && !right && !wrong;
                let lit = right || answer.is_none() && (resp.hovered() || resp.has_focus());
                let rarity = RARITIES.iter().position(|x| x.0 == info.rarity);
                card_frame(ui, r.shrink(1.5), 18., rarity.filter(|_| !faded), if lit { CARD_HI } else { CARD }, 2.);
                let inner = r.shrink2(vec2(20., 22.));
                let art = Rect::from_center_size(pos2(r.center().x, inner.top() + 36.), vec2(72., 72.));
                if let Some(tex) = self.images.get(ui.ctx(), &meta.aug_icon(*id).unwrap_or_default()) {
                    paint_icon(ui, art, Some(tex), 0.);
                }
                let ink = if faded { DIM } else { TEXT };
                let center = |ui: &Ui, y: f32, text: String, font: egui::FontId, color: Color32, rows: usize| {
                    let mut job = egui::text::LayoutJob::simple(text, font, color, inner.width());
                    job.halign = Align::Center;
                    job.wrap.max_rows = rows;
                    let galley = ui.fonts(|f| f.layout_job(job));
                    let h = galley.size().y;
                    ui.painter().galley(pos2(r.center().x, y), galley, color);
                    y + h
                };
                let y = center(ui, art.bottom() + 10., info.name_en.clone(), heavy(20.), ink, 2);
                let rows = ((r.bottom() - 46. - y - 6.) / 17.).max(1.) as usize; // the answer goes underneath
                center(ui, y + 6., clean_desc(&info.desc_en), reg(13.), DIM, rows);
                if answer.is_some() {
                    let color = if right { GOOD } else if wrong { BAD } else { DIM };
                    let took = if q.took == Some(*id) { ", you took it" } else { "" };
                    center(ui, r.bottom() - 40., format!("{} of {of}{took}", ordinal(*rank)), semi(15.), color, 1);
                } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    chosen = Some(*id);
                }
            }
        });
        if let Some(id) = chosen {
            self.practice.answer = Some(id);
            self.practice.total += 1;
            self.practice.right += usize::from(id == best);
        }
        ui.add_space(12.);
        if let Some(a) = answer {
            let place = |id: u32| q.cards.iter().find(|c| c.0 == id).map(|c| c.1 .0).unwrap_or(0);
            ui.horizontal(|ui| {
                if primary(ui, "Next offer").on_hover_text("Enter").clicked() || next {
                    self.practice.question = None;
                }
                ui.add_space(6.);
                let (text, color) = if a == best {
                    ("Right, that's the strongest of the three.".to_string(), GOOD)
                } else {
                    let behind = place(a).saturating_sub(place(best));
                    (format!("{} is stronger here, by {}.", crate::combos::name(meta, best), count(behind as u64, "place")), WARN)
                };
                ui.label(RichText::new(text).font(semi(15.)).color(color));
            });
        } else {
            ui.colored_label(FAINT, "Click a card or press 1, 2 or 3. Your pairs can still make another card the better pick in a real game.");
        }
    }
}
