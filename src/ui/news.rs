//! What's new, once after an update and whenever somebody asks.
use super::*;
use semver::Version;

/// By version, the newest first: what you'd notice, in a few words each, starting with what matters most.
const NEWS: [(&str, &[(&str, &str)]); 8] = [
    (
        "0.24.0",
        &[
            ("See that your builds are imported", "Champion select says so on the build. Put first opens the shop on a different one."),
            ("Small cards you can read", "The ones when you die and while the game loads no longer shrink with the F8 panel until they're tiny."),
            ("Relic timers start less early", "After a pickup with a champion standing on the relic, they could run out a second or two too soon."),
            ("Recent form has a scale", "The graph on Home and in Insights says how many wins you're up or down, and how to read it."),
            ("Importing by hand works again", "With automatic import off, the button didn't add anything to the shop."),
        ],
    ),
    (
        "0.23.0",
        &[
            ("A small card when you die", "It shows your next buy and stays clear of the middle of the screen. F8 hides it, and pressed again opens the whole panel."),
            ("Time to look at the teams", "The page with all ten champions stays up until the match starts."),
            ("Relic timers match the scoreboard", "They were a second behind after holding Tab."),
        ],
    ),
    (
        "0.22.0",
        &[
            ("Bigger, smoother text", "Everything in the window is up to a fifth bigger. In a small window it stays as it was, so it all fits."),
            ("Practice is in the Lab", "It used to be under History."),
        ],
    ),
    (
        "0.21.0",
        &[
            ("Finds League by itself", "Also when it isn't on your C: drive. Before, the app just stayed offline."),
            ("Checks that badges can show", "Settings, Troubleshooting looks at League's window mode and whether Windows can read your cards."),
            ("Start with Windows", "Now in Settings, under Start and window."),
            ("Practice keeps score", "Your last ten answers stay on the page."),
        ],
    ),
    (
        "0.20.0",
        &[
            ("Every tier has its own look", "From F, cracked and half asleep, to S+, on fire. Your cards in the match have it too."),
            ("Share a match", "Makes a picture you can paste straight into Discord."),
        ],
    ),
    ("0.19.0", &[("Mayhem Companion is now Mayhaps", "The same app. Your settings and history came along.")]),
    (
        "0.18.0",
        &[
            ("A new window", "Home opens on your last match, and Live has a place for each round's pick."),
            ("Search does more", "Ctrl+K finds champions, augments, pages and settings."),
        ],
    ),
    ("0.17.0", &[("Pairs count", "A card that goes well with one you have is rated higher, and the badge says so.")]),
];

/// All of one version, or the first of each when there were several.
fn since(before: &Version) -> Vec<(&'static str, &'static str)> {
    let newer: Vec<_> = NEWS.iter().filter(|(v, _)| Version::parse(v).is_ok_and(|v| v > *before)).map(|n| n.1).collect();
    let each = if newer.len() == 1 { usize::MAX } else { 1 };
    newer.iter().flat_map(|list| list.iter().take(each).copied()).collect()
}

impl App {
    /// After an update from that version. It waits while there's a match to look at.
    pub(super) fn updated_from(&mut self, before: &str) {
        self.shell.news = Version::parse(before).ok().filter(|v| !since(v).is_empty());
    }

    pub(super) fn show_news(&mut self) {
        self.shell.news = Some(Version::new(0, 0, 0));
    }

    pub(super) fn news(&mut self, ctx: &egui::Context) {
        let busy = {
            let s = self.shared.read().unwrap();
            s.game.is_some() || s.champ_select.is_some() || s.matchup.is_some()
        };
        let Some(before) = self.shell.news.clone().filter(|_| !busy) else { return };
        let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let screen = ctx.screen_rect();
        let away = egui::Area::new("news-back".into()).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, 0., BG.gamma_multiply(0.86));
            resp.clicked()
        });
        let mut done = false;
        egui::Area::new("news".into()).order(egui::Order::Foreground).anchor(Align2::CENTER_CENTER, vec2(0., 0.)).show(ctx, |ui| {
            egui::Frame::none().fill(PANEL).rounding(ROUND).stroke(Stroke::new(1.0_f32, BORDER)).inner_margin(Margin::same(24.)).show(ui, |ui| {
                ui.set_width(660.);
                ui.label(RichText::new("What's new").font(heavy(26.)));
                ScrollArea::vertical().id_salt("news").max_height(screen.height() - 190.).show(ui, |ui| {
                    // the letters are news to whoever hasn't seen them
                    if before < Version::new(0, 20, 0) {
                        self.steps(ui);
                        ui.add_space(6.);
                    }
                    for (name, text) in since(&before) {
                        ui.add_space(4.);
                        ui.spacing_mut().item_spacing.y = 2.;
                        ui.label(RichText::new(name).font(semi(15.5)));
                        ui.add(egui::Label::new(RichText::new(text).font(reg(14.)).color(DIM)).wrap());
                    }
                });
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    done = primary(ui, "Got it").clicked();
                    if button(ui, "All release notes").on_hover_text("Opens GitHub").clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab("https://github.com/TommoDotCommo/mayhem-companion/releases"));
                    }
                });
            });
        });
        if done || away.inner || esc {
            self.shell.news = None;
        }
    }
}

#[test]
fn whoever_updates_hears_what_is_new_to_them() {
    let v = |s: &str| Version::parse(s).unwrap();
    // before a release there has to be something about it
    assert!(v(NEWS[0].0) >= v(env!("CARGO_PKG_VERSION")));
    assert!(NEWS.windows(2).all(|n| v(n[0].0) > v(n[1].0)), "the newest first");
    assert_eq!(since(&v("0.23.0")).len(), NEWS[0].1.len());
    assert!(since(&v("0.14.0")).iter().any(|n| n.0.contains("now Mayhaps")), "its name isn't what they remember");
    assert!(since(&v("99.0.0")).is_empty());
}
