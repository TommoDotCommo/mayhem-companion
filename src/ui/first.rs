//! The first steps: what has to be right before anything shows up over a match, what that looks like, and
//! whether the app starts with Windows. Home begins with them until somebody is done, and the checks are
//! also under Troubleshooting.
use super::*;
use crate::setup::{self, Found, WindowMode};
use settings::{hint, sample, toggle};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How often to look again while the checks are on screen.
const AGAIN: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(super) struct Checks {
    found: Arc<Mutex<Option<Found>>>,
    asked: Option<Instant>,
    /// The folder being typed.
    folder: String,
}

impl Checks {
    /// Tests say what was found.
    #[cfg(test)]
    pub(super) fn set(&self, found: Found) {
        *self.found.lock().unwrap() = Some(found);
    }

    fn look(&mut self, ctx: &egui::Context, cfg: &Config) -> Option<Found> {
        if !cfg!(test) {
            if self.asked.is_none_or(|t| t.elapsed() >= AGAIN) {
                self.asked = Some(Instant::now());
                let (found, cfg) = (self.found.clone(), cfg.clone());
                std::thread::spawn(move || {
                    let league = Some(cfg.league_dir.clone()).filter(|dir| setup::is_league(dir)).or_else(setup::find_league);
                    let dir = league.clone().unwrap_or_default();
                    let now = Found { window: setup::window_mode(&dir), reads: Some(crate::scan::reads(&cfg, &setup::locale(&dir).unwrap_or_default())), league };
                    let mut found = found.lock().unwrap();
                    if found.as_ref() != Some(&now) {
                        *found = Some(now);
                        repaint();
                    }
                });
            }
            wake(ctx, AGAIN.as_secs_f64());
        }
        self.found.lock().unwrap().clone()
    }
}

/// How a check went. A step that can't be checked yet doesn't stop anybody.
#[derive(Clone, Copy, PartialEq)]
enum Went {
    Well,
    Badly,
    Unknown,
}

/// Every check: how it went, what it's about and what to know or do.
fn steps(found: &Found) -> [(Went, &'static str, String); 3] {
    let league = match &found.league {
        Some(dir) => (Went::Well, "League found", dir.clone()),
        None => (Went::Badly, "League not found", "Paste the folder it's in, the one with LeagueClient.exe.".into()),
    };
    let window = match found.window {
        Some(WindowMode::Fullscreen) => (
            Went::Badly,
            "League is in Fullscreen",
            "Nothing can draw over that, so you'd see no badges. In a match, press Esc, open Video and set Window Mode to Borderless.".into(),
        ),
        Some(mode) => (Went::Well, "Window mode", format!("{mode:?}, so badges can show over the game.")),
        None => (Went::Unknown, "Window mode", "Not known before your first match. Pick Borderless or Windowed in League's video settings.".into()),
    };
    let reads = match &found.reads {
        Some(Ok(language)) => (Went::Well, "Cards can be read", format!("In {language}.")),
        Some(Err(problem)) => (Went::Badly, "Cards are hard to read", problem.clone()),
        None => (Went::Unknown, "Reading cards", "Checking.".into()),
    };
    [league, window, reads]
}

fn step(ui: &mut Ui, went: Went, name: &str, text: &str) {
    let w = ui.available_width();
    let note = ui.painter().layout(text.to_string(), reg(13.5), DIM, w - 60.);
    let (r, _) = ui.allocate_exact_size(vec2(w, note.size().y + 37.), Sense::hover());
    ui.painter().rect_filled(r, ROUND, CARD);
    let (glyph, back, ink) = match went {
        Went::Well => ("\u{e73e}", GOOD, INK),
        Went::Badly => ("!", WARN, INK),
        Went::Unknown => ("?", CARD_HI, TEXT),
    };
    let badge = Rect::from_center_size(pos2(r.left() + 26., r.top() + 24.), vec2(24., 24.));
    ui.painter().rect_filled(badge, INNER, back);
    let font = if went == Went::Well { symbol(13.) } else { heavy(16.) };
    text_at(ui, badge.center(), Align2::CENTER_CENTER, glyph, font, ink);
    clipped_text(ui, pos2(r.left() + 48., r.top() + 7.), name, semi(15.), TEXT, w - 60.);
    ui.painter().galley(pos2(r.left() + 48., r.top() + 28.), note, DIM);
}

impl App {
    /// The checks one below the other, with a place for League's folder if it isn't found. None while
    /// they're still running, otherwise how many need something.
    pub(super) fn checks(&mut self, ui: &mut Ui) -> Option<usize> {
        let found = self.checks.look(ui.ctx(), &self.cfg)?;
        let steps = steps(&found);
        ui.spacing_mut().item_spacing.y = 6.;
        for (i, (went, name, text)) in steps.iter().enumerate() {
            step(ui, *went, name, text);
            if i == 0 && found.league.is_none() {
                ui.horizontal(|ui| {
                    let w = ui.available_width() - 130.;
                    field(ui, "league-folder", &mut self.checks.folder, r"D:\Games\League of Legends", w, 260);
                    let dir = self.checks.folder.trim().trim_matches('"').to_string();
                    if button_if(ui, !dir.is_empty(), "Use this folder").clicked() {
                        if setup::is_league(&dir) {
                            self.cfg.league_dir = dir;
                            self.checks.asked = None;
                            self.save_preferences();
                        } else {
                            self.notify("LeagueClient.exe isn't in that folder");
                        }
                    }
                });
            }
        }
        Some(steps.iter().filter(|s| s.0 == Went::Badly).count())
    }

    /// The switch, with what it's really set to.
    pub(super) fn starts_with_windows(&mut self, ui: &mut Ui) {
        let mut on = !cfg!(test) && setup::starts_with_windows();
        if toggle(ui, "Start with Windows", "Waits in the tray, asleep, and wakes up when you play Mayhem.", &mut on) {
            outside(|| setup::start_with_windows(on));
        }
    }

    /// Home, the first time: the checks where the last match will be.
    pub(super) fn first_steps(&mut self, ui: &mut Ui) {
        self.behind_bridge(0.9);
        let mut done = false;
        self.beside_the_name(ui, 0, |app, ui| {
            ui.add_space(4.);
            // the title depends on how the checks go, which are below it
            let place = ui.available_rect_before_wrap();
            ui.add_space(78.);
            let wrong = app.checks(ui);
            let (says, then) = match wrong {
                None => ("Welcome".to_string(), "Checking that everything is ready."),
                Some(0) => ("You're all set".into(), "Play ARAM: Mayhem, and a badge comes up over each card."),
                Some(1) => ("One thing to fix".into(), "Then you're ready for ARAM: Mayhem."),
                Some(n) => (format!("{n} things to fix"), "Then you're ready for ARAM: Mayhem."),
            };
            let mut head = ui.new_child(egui::UiBuilder::new().max_rect(place));
            title(&mut head, &says);
            head.label(RichText::new(then).font(semi(16.)));
            ui.add_space(8.);
            ui.horizontal(|ui| {
                done = primary(ui, "Done").clicked();
                ui.add_space(6.);
                ui.colored_label(DIM, "Find the checks again under Settings, Troubleshooting.");
            });
        });
        split(ui, 18., &[1.35, 1.], |cols| {
            section(&mut cols[0], "This goes over your cards");
            sample(&mut cols[0], &self.cfg, &mut self.lab.badge);
            let ui = &mut cols[1];
            section(ui, "Always there when you play");
            self.starts_with_windows(ui);
            ui.add_space(4.);
            hint(ui, &format!("{} opens this window at any time, also during a match. So does the icon in the tray.", self.cfg.companion_hotkey));
        });
        if done {
            self.cfg.first_steps = false;
            self.save_preferences();
        }
    }
}

#[test]
fn only_what_stops_the_badges_has_to_be_fixed() {
    let wrong = |f: &Found| steps(f).iter().filter(|s| s.0 == Went::Badly).count();
    let good = Found { league: Some("C:\\x".into()), window: Some(WindowMode::Borderless), reads: Some(Ok("English".into())) };
    assert_eq!(wrong(&good), 0);
    assert_eq!(wrong(&Found { window: Some(WindowMode::Windowed), ..good.clone() }), 0);
    // before the first match League hasn't saved one
    assert_eq!(wrong(&Found { window: None, ..good.clone() }), 0);
    assert_eq!(wrong(&Found { window: Some(WindowMode::Fullscreen), ..good.clone() }), 1);
    assert_eq!(wrong(&Found { reads: Some(Err("no".into())), ..good.clone() }), 1);
    assert_eq!(wrong(&Found { league: None, window: Some(WindowMode::Fullscreen), ..good }), 2);
}
