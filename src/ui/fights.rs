//! The fight review: a match's fights on a timeline, and your deaths with what followed.
use super::*;
use crate::fights::{self, Death, Fight, Habits, Log};

fn clock(t: f32) -> String {
    let t = t.max(0.) as u32;
    format!("{}:{:02}", t / 60, t % 60)
}

fn verdict(f: &Fight) -> (String, Color32) {
    let [a, b] = f.score;
    match a.cmp(&b) {
        std::cmp::Ordering::Greater => (format!("Won {a} to {b}"), GOOD),
        std::cmp::Ordering::Less => (format!("Lost {a} to {b}"), BAD),
        std::cmp::Ordering::Equal => (format!("Even, {a} each"), DIM),
    }
}

/// Kills for your team rise from the middle line, kills against it hang below.
fn timeline(ui: &mut Ui, fights: &[Fight], log: &Log, end: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 4., 150.), Sense::hover());
    ui.painter().rect_filled(r, 10., PANEL);
    let plot = Rect::from_min_max(r.min + vec2(18., 12.), r.max - vec2(18., 28.));
    let mid = plot.center().y;
    let x = |t: f32| plot.left() + plot.width() * (t / end).clamp(0., 1.);
    let tallest = fights.iter().flat_map(|f| f.score).max().unwrap_or(1).max(3) as f32;
    let h = |n: u32| (plot.height() / 2. - 10.) * n as f32 / tallest;
    ui.painter().hline(plot.x_range(), mid, Stroke::new(1_f32, CARD_HI));
    let step = [120., 300., 600., 1200.].into_iter().find(|s| plot.width() * s / end >= 46.).unwrap_or(3600.);
    let mut t = 0.;
    while t <= end {
        text_at(ui, pos2(x(t), r.bottom() - 8.), Align2::CENTER_BOTTOM, &clock(t), reg(12.), FAINT);
        t += step;
    }
    for f in fights {
        let bar = egui::Rangef::new(x(f.start) - 3., x(f.end).max(x(f.start)) + 3.);
        let area = Rect::from_x_y_ranges(bar, plot.y_range());
        let resp = ui.interact(area, ui.id().with(("fight", f.start.to_bits())), Sense::hover());
        let ink = |c: Color32| if resp.hovered() { c } else { c.gamma_multiply(0.75) };
        ui.painter().rect_filled(Rect::from_x_y_ranges(bar, mid - 1. - h(f.score[0])..=mid - 1.), 2., ink(GOOD));
        ui.painter().rect_filled(Rect::from_x_y_ranges(bar, mid + 1.0..=mid + 1. + h(f.score[1])), 2., ink(BAD));
        let (word, _) = verdict(f);
        resp.on_hover_text(std::iter::once(format!("{}, {word}", clock(f.start))).chain(f.notes()).collect::<Vec<_>>().join("\n"));
    }
    for s in &log.fallen {
        let (y, ink) = if s.ours { (plot.bottom(), BAD) } else { (plot.top(), GOOD) };
        let size = if s.inhibitor { 9. } else { 6. };
        ui.painter().rect_filled(Rect::from_center_size(pos2(x(s.t), y), vec2(size, size)), 1., ink);
    }
    for k in log.kills.iter().filter(|k| Some(k.victim) == log.me) {
        ui.painter().circle(pos2(x(k.t), mid), 4.5, TEXT, Stroke::new(1.5_f32, PANEL));
    }
}

fn row(ui: &mut Ui, title: &str, right: (&str, Color32), notes: &[String], art: Option<(Option<egui::TextureId>, bool)>) {
    egui::Frame::none().fill(PANEL).rounding(9.).inner_margin(Margin::symmetric(14., 10.)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            if let Some((tex, turret)) = art {
                let tile = icon(ui, tex, 38., 7.).rect;
                if turret {
                    // the same mark as on the timeline
                    ui.painter().rect_filled(Rect::from_center_size(tile.center(), vec2(12., 12.)), 2., BAD);
                }
                ui.add_space(4.);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).font(semi(14.5)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(right.0).font(semi(13.5)).color(right.1)));
                });
                for n in notes {
                    ui.label(RichText::new(n).font(reg(13.)).color(DIM));
                }
            });
        });
    });
}

fn death_row(ui: &mut Ui, images: &mut Images, log: &Log, meta: Option<&Meta>, d: &Death) {
    let raw = d.killer.map(|i| log.players[i].champion.clone());
    let info = raw.as_ref().and_then(|raw| meta.and_then(|m| m.champs.get(&m.find_champ(raw)?.to_string())));
    let name = raw.map(|raw| info.map(|c| c.name_en.clone()).filter(|n| !n.is_empty()).unwrap_or(raw));
    let tex = images.get(ui.ctx(), &info.map(|c| c.image.clone()).unwrap_or_default());
    let mut notes = d.notes();
    notes.extend(d.aftermath());
    if notes.is_empty() {
        notes.push("The app wasn't running at the time, so there are no details".into());
    }
    row(ui, &d.title(name), (&clock(d.t), DIM), &notes, Some((tex, d.killer.is_none())));
}

pub(super) fn review(ui: &mut Ui, images: &mut Images, log: &Log, secs: u64, meta: Option<&Meta>) {
    let fights = log.fights();
    if fights.is_empty() {
        return;
    }
    let won = fights.iter().filter(|f| f.score[0] > f.score[1]).count();
    let lost = fights.iter().filter(|f| f.score[0] < f.score[1]).count();
    section_with(ui, "Fights", |ui| {
        ui.label(RichText::new(format!("{won} won, {lost} lost")).font(semi(14.)));
    });
    timeline(ui, &fights, log, log.end.max(secs as f32).max(60.));
    ui.colored_label(FAINT, "Up: enemies killed. Down: teammates killed. Dots are your deaths, squares are turrets and inhibitors.");

    let deaths = log.deaths();
    let mut costly: Vec<_> = deaths.iter().filter(|d| d.cost() > 0).collect();
    costly.sort_by_key(|d| std::cmp::Reverse(d.cost()));
    costly.truncate(3);
    if !deaths.is_empty() {
        section(ui, "Your costliest deaths");
        if costly.is_empty() {
            ui.colored_label(DIM, "Your team came out even or ahead each time you were dead.");
        }
        for d in &costly {
            death_row(ui, images, log, meta, d);
        }
        if !costly.is_empty() {
            ui.colored_label(FAINT, "Ranked by what your team lost before you were back, less what it gained.");
        }
    }
    ui.push_id("fight-lists", |ui| {
        if deaths.len() > costly.len() {
            ui.collapsing(format!("All {} deaths", deaths.len()), |ui| {
                for d in &deaths {
                    death_row(ui, images, log, meta, d);
                }
            });
        }
        ui.collapsing(format!("All {} fights", fights.len()), |ui| {
            for f in &fights {
                let (word, ink) = verdict(f);
                row(ui, &clock(f.start), (&word, ink), &f.notes(), None);
            }
        });
    });
}

/// Your deaths across the selected matches.
pub(super) fn habits(ui: &mut Ui, h: &Habits) {
    section(ui, "Your deaths");
    if h.deaths < 10 {
        let left = 10 - h.deaths;
        let more = if h.games == 0 { "Fights are saved while the app runs in game.".into() } else { format!("{left} more to go.") };
        ui.colored_label(DIM, format!("Shows how you tend to die, once ten deaths are saved. {more}"));
        return;
    }
    let share = |n: usize| format!("{:.0}%", n as f64 / h.deaths as f64 * 100.);
    split(ui, 10., &[1.; 4], |cols| {
        for (ui, (label, value, hint)) in cols.iter_mut().zip([
            ("First to die", share(h.first), "Your team lost others after you in the same fight."),
            ("Outnumbered", share(h.outnumbered), "Fewer of your team than of theirs were alive just before."),
            ("Gone in 3 seconds", share(h.sudden), "From 70% health or more to dead within about three seconds."),
            ("Gold unspent", crate::facts::thousands(h.gold as u64), "What you were carrying when you died, on average."),
        ]) {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 70.), Sense::hover());
            ui.painter().rect_filled(r, 10., PANEL);
            clipped_text(ui, r.min + vec2(14., 11.), label, reg(13.), DIM, r.width() - 24.);
            clipped_text(ui, r.min + vec2(14., 32.), &value, heavy(20.), TEXT, r.width() - 24.);
            resp.on_hover_text(hint);
        }
    });
    let ((a, an), (b, bn)) = (h.died_first, h.other);
    if an >= 5 && bn >= 5 {
        ui.label(format!("Your team won {a} of {an} bigger fights when you died first, and {b} of the other {bn}."))
            .on_hover_text("Bigger fights have three or more kills. A draw isn't counted.");
    }
    ui.colored_label(FAINT, format!("From {} in {}", count(h.deaths as u64, "death"), count(h.games as u64, "match")));
}

impl App {
    /// Read the saved fights of one match, once.
    pub(super) fn load_fights(&mut self, game: u64) {
        let account = &self.history_key.0;
        self.fight_logs.entry(game).or_insert_with(|| {
            let dir = crate::config::data_dir().join("history");
            fights::Log::load(&fights::Log::file(&dir, account, game))
        });
    }
}
