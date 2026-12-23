use super::*;

const PAGES: [&str; 9] =
    ["Champion select", "In game", "Card badges", "Voice", "Streaming", "Shortcuts", "Performance", "Updates and data", "Troubleshooting"];

/// A switch with its label and, below, what it does.
fn toggle(ui: &mut Ui, label: &str, hint: &str, value: &mut bool) -> bool {
    let w = ui.available_width();
    let note = (!hint.is_empty()).then(|| ui.painter().layout(hint.to_string(), reg(13.), DIM, w - 80.));
    let h = 32. + note.as_ref().map_or(0., |n| n.size().y + 6.);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *value, label));
    let line = rect.top() + 16.;
    let track = Rect::from_center_size(pos2(rect.right() - 21., line), vec2(38., 21.));
    let t = ui.ctx().animate_bool(resp.id, *value);
    let x = egui::lerp(track.left() + 10.5..=track.right() - 10.5, t);
    ui.painter().rect_filled(track, 11., if *value { ACCENT } else { CARD_HI });
    ui.painter().circle_filled(pos2(x, track.center().y), 7., if *value { BG } else { DIM });
    if resp.has_focus() || resp.hovered() {
        ui.painter().rect_stroke(track.expand(1.5), 12., Stroke::new(1.0_f32, ACCENT));
    }
    text_at(ui, pos2(rect.left(), line), Align2::LEFT_CENTER, label, semi(14.5), TEXT);
    if let Some(note) = note {
        ui.painter().galley(pos2(rect.left(), rect.top() + 30.), note, DIM);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).changed()
}

/// A label on the left, its control on the right.
fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).font(semi(14.5)));
        ui.with_layout(Layout::right_to_left(Align::Center), add);
    });
}

fn size_slider(value: &mut f32, range: std::ops::RangeInclusive<f32>) -> egui::Slider<'_> {
    egui::Slider::new(value, range)
        .step_by(0.05)
        .custom_formatter(|v, _| format!("{:.0}%", v * 100.))
        .custom_parser(|s| s.trim().trim_end_matches('%').parse::<f64>().ok().map(|v| v / 100.))
}

fn hint(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).font(reg(13.)).color(DIM)).wrap());
}

impl App {
    pub(super) fn tab_settings(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("settings-list")
            .exact_width(224.)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(BG).inner_margin(Margin { left: 26., right: 6., top: 22., bottom: 18. }))
            .show(ctx, |ui| {
                ui.label(RichText::new("Settings").font(heavy(26.)));
                ui.add_space(8.);
                ui.spacing_mut().item_spacing.y = 2.;
                for (i, name) in PAGES.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::click());
                    let on = self.settings_page == i;
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, *name));
                    if on || resp.hovered() || resp.has_focus() {
                        ui.painter().rect_filled(r, 7., if on { CARD_HI } else { PANEL });
                    }
                    text_at(ui, pos2(r.left() + 12., r.center().y), Align2::LEFT_CENTER, name, semi(14.), if on { ACCENT } else { DIM });
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.settings_page = i;
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.label(RichText::new(format!("Mayhem Companion {}", env!("CARGO_PKG_VERSION"))).font(reg(12.5)).color(FAINT));
                });
            });
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
            page_scroll(ui, &format!("settings-{}", self.settings_page), |ui| {
                ui.set_max_width(640.);
                ui.label(RichText::new(PAGES[self.settings_page]).font(heavy(22.)));
                ui.add_space(6.);
                ui.spacing_mut().item_spacing.y = 10.;
                let changed = match self.settings_page {
                    0 => self.set_select(ui),
                    1 => self.set_game(ui),
                    2 => self.set_badges(ui),
                    3 => self.set_voice(ui),
                    4 => self.set_stream(ui),
                    5 => {
                        let applied = edit_keys(ui, &mut self.cfg, &mut self.lab.keys);
                        if applied {
                            self.notify("Shortcuts updated");
                        }
                        applied
                    }
                    6 => self.set_performance(ui),
                    7 => self.set_updates(ui),
                    _ => self.set_trouble(ui, ctx),
                };
                if changed {
                    self.save_preferences();
                }
                ui.add_space(20.);
            })
        });
    }

    fn set_select(&mut self, ui: &mut Ui) -> bool {
        let c = &mut self.cfg;
        let mut changed = toggle(ui, "Open when champion select starts", "", &mut c.open_companion_in_champ_select);
        let goals = "Shows which one-per-champion challenges your pick and the bench still have to do.";
        changed |= toggle(ui, "Champion goals", goals, &mut c.show_champion_challenges);
        section(ui, "Builds in the League client");
        changed |= toggle(ui, "Import builds automatically", "Adds item pages for your champion to the in-game shop.", &mut c.import_item_set);
        let replace = "Removes pages other build tools made for the same champion. Pages you made yourself are kept.";
        changed |= toggle(ui, "Replace builds from other tools", replace, &mut c.replace_tool_builds);
        row(ui, "Item pages", |ui| {
            changed |= segmented(ui, &mut c.combined_item_sets, &[(false, "One per build"), (true, "All on one page")]);
        });
        changed
    }

    fn set_game(&mut self, ui: &mut Ui) -> bool {
        let c = &mut self.cfg;
        let mut changed = false;
        let mut keep = !c.close_companion_in_game;
        if toggle(ui, "Keep this window open during matches", "", &mut keep) {
            c.close_companion_in_game = !keep;
            changed = true;
        }
        if !keep {
            c.dashboard = false;
        }
        let live = "Stays open, then shows the match report as soon as the game ends.";
        if toggle(ui, "Use it as a live dashboard", live, &mut c.dashboard) {
            if c.dashboard {
                c.close_companion_in_game = false;
            }
            changed = true;
        }
        let panel = format!("Open the {} panel when you die", c.panel_hotkey);
        changed |= toggle(ui, &panel, "Closes when you respawn, and stays out of the way of augment cards.", &mut c.panel_on_death);
        let kit = "Loads ARAMKit's public page for your champion. Only shown when it's for the same patch.";
        changed |= toggle(ui, "Skill order and win rates from ARAMKit", kit, &mut c.aramkit);
        section(ui, "On screen while you play");
        let calls = "Shows when one side has at least two more players alive, for long enough to use it.";
        changed |= toggle(ui, "Say when to push or back off", calls, &mut c.hud_calls);
        changed |= toggle(ui, "Inhibitor timers", "Counts down until a destroyed inhibitor is back.", &mut c.hud_inhibitors);
        let draft = "Your chance to win, their kind of damage and what to look out for.";
        changed |= toggle(ui, "Compare the teams while the match loads", draft, &mut c.matchup_card);
        // hidden until there is a relay to use
        let party = !crate::squad::RELAY.is_empty() || c.share_with_party || !c.party_server.is_empty();
        if party {
            section(ui, "Party");
            let about = "Friends in your League party who turn this on too see each other's champion, offers and picks. They're encrypted on your PC, and no names are sent.";
            changed |= toggle(ui, "Share augments with my party", about, &mut c.share_with_party);
            if c.share_with_party {
                let field = |ui: &mut Ui| {
                    let hint = if crate::squad::RELAY.is_empty() { "wss://..." } else { "Built in" };
                    changed |= ui.add(egui::TextEdit::singleline(&mut c.party_server).hint_text(hint).desired_width(280.)).lost_focus();
                };
                row(ui, "Party server", field);
                if c.party_server.trim().is_empty() && crate::squad::RELAY.is_empty() {
                    hint(ui, "Sharing needs a server address. Everyone in the party has to use the same one.");
                }
            }
        }
        section(ui, "Screens");
        row(ui, "This window", |ui| {
            if monitor(ui, "companion-screen", &mut c.companion_monitor, "Where I left it") {
                if let Some(hwnd) = placement::own_window(crate::overlay::COMPANION_TITLE) {
                    placement::move_to(hwnd, &c.companion_monitor);
                }
                changed = true;
            }
        });
        row(ui, "In-game panel", |ui| changed |= monitor(ui, "panel-screen", &mut c.overlay_monitor, "Same as League"));
        hint(ui, "Everything else always follows the game.");
        section(ui, "Position and size");
        changed | layout_editor(ui, c)
    }

    fn set_badges(&mut self, ui: &mut Ui) -> bool {
        let c = &mut self.cfg;
        let mut changed = false;
        hint(ui, "Badges sit above each card while an offer is open. This is how yours look now.");
        sample(ui, c);
        row(ui, "Detail", |ui| {
            let options = ["Compact", "Standard", "Detailed"].map(|s| (s.to_string(), s));
            changed |= segmented(ui, &mut c.badge_mode, &options);
        });
        changed |= toggle(ui, "Lead with what to do", "Puts take, reroll or skip at the top of each badge.", &mut c.badge_verdict);
        for (i, label) in ["Rank", "What it gives", "Pair and set", "Stars", "Sample and reference", "Other notes"].iter().enumerate() {
            ui.add_enabled_ui(i == 0 || c.badge_mode != "Compact", |ui| changed |= toggle(ui, label, "", &mut c.badge_lines[i]));
        }
        if c.badge_mode == "Compact" {
            hint(ui, "Compact badges only show the rank. Choose Standard or Detailed for the rest.");
        }
        ui.add_space(4.);
        row(ui, "Size", |ui| changed |= ui.add(size_slider(&mut c.badge_scale, 0.65..=1.25)).changed());
        section(ui, "Card language");
        row(ui, "Language of the cards in League", |ui| {
            let old = c.card_language.clone();
            let name = crate::lang::LANGS.iter().find(|l| l.code == old).map_or("Same as League", |l| l.name);
            dropdown(ui, "card-language", if old == "en" { "English" } else { name }, 220., |ui| {
                ui.selectable_value(&mut c.card_language, String::new(), "Same as League");
                ui.selectable_value(&mut c.card_language, "en".into(), "English");
                for l in &crate::lang::LANGS {
                    ui.selectable_value(&mut c.card_language, l.code.into(), l.name);
                }
            });
            changed |= c.card_language != old;
        });
        hint(ui, "Cards are recognised by their name. Badges and advice stay in English.");
        let missing = self.shared.read().unwrap().scan_health.missing.clone();
        if !missing.is_empty() {
            ui.add(egui::Label::new(RichText::new(missing).color(WARN)).wrap());
        }
        changed
    }

    fn set_voice(&mut self, ui: &mut Ui) -> bool {
        let c = &mut self.cfg;
        let mut changed = toggle(ui, "Voice callouts", "Says a few words when it matters, so you can keep your eyes on the fight.", &mut c.voice);
        ui.add_enabled_ui(c.voice, |ui| {
            section(ui, "What to say");
            let t = &mut c.voice_topics;
            for (label, value) in [
                ("Which card to take", &mut t.cards),
                ("When to push or back off", &mut t.calls),
                ("Relics about to come up", &mut t.relics),
                ("Inhibitors about to come back", &mut t.inhibitors),
                ("When you can buy your next item", &mut t.buys),
            ] {
                changed |= toggle(ui, label, "", value);
            }
            section(ui, "How it sounds");
            row(ui, "Voice", |ui| {
                let old = c.voice_name.clone();
                let label = if old.is_empty() { "Windows default".into() } else { crate::voice::short(&old) };
                dropdown(ui, "voice-name", &label, 280., |ui| {
                    ui.selectable_value(&mut c.voice_name, String::new(), "Windows default");
                    for name in crate::voice::names(repaint) {
                        ui.selectable_value(&mut c.voice_name, name.clone(), crate::voice::short(name));
                    }
                });
                changed |= c.voice_name != old;
            });
            // saved when the slider is let go, not on every step
            let done = |r: egui::Response| r.drag_stopped() || r.changed() && !r.dragged();
            row(ui, "Volume", |ui| changed |= done(ui.add(egui::Slider::new(&mut c.voice_volume, 10..=100).suffix("%"))));
            row(ui, "Speed", |ui| changed |= done(ui.add(egui::Slider::new(&mut c.voice_speed, -4..=6))));
            if ui.button("Hear an example").clicked() {
                outside(|| crate::voice::Voice::start(&c.voice_name, c.voice_volume, c.voice_speed).say("Take the left card. Push, three enemies down.", true));
            }
            hint(ui, "More voices can be added in Windows, under Settings, Time and language, Speech.");
        });
        changed
    }

    fn set_stream(&mut self, ui: &mut Ui) -> bool {
        let status = self.shared.read().unwrap().stream.clone();
        let c = &mut self.cfg;
        hint(
            ui,
            "Recordings and streams can't see the badges and panels in your game. This page shows your viewers the offer, your picks and your draft score instead. It has no player names, and only this PC can open it.",
        );
        let mut changed = toggle(ui, "Page for OBS", "", &mut c.stream);
        if !c.stream {
            return changed;
        }
        let look = &mut self.stream_look;
        match status {
            Err(e) => {
                ui.colored_label(BAD, e);
            }
            Ok(url) if url.is_empty() => {
                ui.colored_label(DIM, "Starting.");
            }
            Ok(url) => {
                let mut ask = vec![];
                if look.0 {
                    ask.push("side=right".to_string());
                }
                if look.1 {
                    ask.push("edge=top".into());
                }
                if (look.2 - 1.).abs() > 0.01 {
                    ask.push(format!("size={:.2}", look.2));
                }
                let url = if ask.is_empty() { url } else { format!("{url}?{}", ask.join("&")) };
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(&url).font(semi(15.)));
                    ui.horizontal(|ui| {
                        if primary(ui, "Copy link").clicked() {
                            ui.ctx().copy_text(url.clone());
                        }
                        if ui.button("Open in your browser").clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(&url));
                        }
                    });
                });
                hint(ui, "In OBS, add a Browser source, paste the link, and make it as big as your canvas, usually 1920 by 1080. It stays empty until a match starts.");
            }
        }
        section(ui, "Where it sits");
        row(ui, "Side", |ui| {
            segmented(ui, &mut look.0, &[(false, "Left"), (true, "Right")]);
        });
        row(ui, "Edge", |ui| {
            segmented(ui, &mut look.1, &[(false, "Bottom"), (true, "Top")]);
        });
        row(ui, "Size", |ui| {
            ui.add(size_slider(&mut look.2, 0.5..=2.));
        });
        hint(ui, "These change the link, so copy it again afterwards.");
        section(ui, "Port");
        row(ui, "Port on this PC", |ui| {
            let r = ui.add(egui::DragValue::new(&mut c.stream_port).range(1024..=65535).custom_formatter(|v, _| format!("{v:.0}")));
            changed |= r.drag_stopped() || r.lost_focus();
        });
        hint(ui, "Only change this if another program uses the same one.");
        changed
    }

    fn set_performance(&mut self, ui: &mut Ui) -> bool {
        let c = &mut self.cfg;
        let mut changed = false;
        row(ui, "How often to look for cards", |ui| {
            let options = [("Eco", "Eco"), ("Balanced", "Balanced"), ("Responsive", "Responsive")].map(|(v, l)| (v.to_string(), l));
            changed |= segmented(ui, &mut c.performance, &options);
        });
        hint(ui, "Eco checks half as often as Balanced, Responsive twice as often.");
        changed |= toggle(ui, "Use Eco on battery", "", &mut c.battery_saver);
        changed |= toggle(ui, "Free unused memory after games", "", &mut c.trim_on_idle);
        changed |= toggle(ui, "Check for updates while asleep", "", &mut c.idle_updates);
        hint(ui, "Sleep, pause and start with Windows are in the tray icon's menu.");
        changed
    }

    fn set_updates(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        let app = "Checks at launch and every six hours. Installs by itself while League and this window are closed.";
        changed |= toggle(ui, "Download app updates", app, &mut self.cfg.auto_update_app);
        let data = format!("Refreshes every {} hours. The last download keeps working offline.", self.cfg.cache_hours);
        changed |= toggle(ui, "Refresh statistics", &data, &mut self.cfg.auto_update_data);
        ui.horizontal(|ui| {
            if ui.button("Check for app updates").clicked() {
                let _ = self.tx.send(Msg::Ui(UiCmd::CheckUpdates));
            }
            if ui.button("What's new").on_hover_text("Opens this version's notes on GitHub").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(concat!("https://github.com/TommoDotCommo/mayhem-companion/releases/tag/v", env!("CARGO_PKG_VERSION"))));
            }
            if ui.button("Refresh statistics now").clicked() {
                self.data.load_async("refresh".into(), |d| d.refresh(), repaint);
                let _ = self.tx.send(Msg::Ui(UiCmd::RefreshData));
                self.notify("Refreshing statistics");
            }
        });
        let status = self.shared.read().unwrap().update_status.clone();
        if !status.is_empty() {
            ui.label(status);
        }
        if let Some(e) = crate::updates::last_error() {
            ui.colored_label(BAD, format!("The last update couldn't be installed: {e}"));
        }
        if let Some(e) = self.data.load_error("refresh") {
            ui.colored_label(BAD, format!("Couldn't refresh statistics: {e}"));
        }
        changed
    }

    fn set_trouble(&mut self, ui: &mut Ui, ctx: &egui::Context) -> bool {
        let (client, playing, health) = {
            let s = self.shared.read().unwrap();
            (s.client, s.game.is_some(), s.scan_health.clone())
        };
        hint(ui, "If badges don't show up on your cards, go through these.");
        let step = self.lab.wizard;
        let steps = ["League", "Reading cards", "Alignment"];
        segmented(ui, &mut self.lab.wizard, &[(0, steps[0]), (1, steps[1]), (2, steps[2])]);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            match step {
                0 if client == Client::Connected => {
                    ui.colored_label(GOOD, "League is connected.");
                    ui.label("Start a Mayhem match, then go to the next step.");
                }
                0 => {
                    ui.colored_label(WARN, "League isn't connected.");
                    ui.label("Open the League client. If this doesn't change, check league_dir in config.json.");
                }
                1 => {
                    ui.label(if !self.cfg.scan_cards {
                        "Card reading is turned off by scan_cards in config.json."
                    } else if !playing {
                        "Waiting for a match. League has to run borderless or windowed."
                    } else {
                        "Open an augment offer, then read the cards again. The line below should count them."
                    });
                    if !health.missing.is_empty() {
                        ui.add(egui::Label::new(RichText::new(&health.missing).color(WARN)).wrap());
                    } else if !health.language.is_empty() {
                        hint(ui, &format!("Reading cards in {}. The language can be changed under Card badges.", health.language));
                    }
                    if ui.add_enabled(playing, egui::Button::new("Read the cards again")).clicked() {
                        let _ = self.tx.send(Msg::Ui(UiCmd::Rescan));
                    }
                }
                _ => {
                    ui.label("Compare a saved screenshot with your screen. Change the badge size under Card badges if they don't line up.");
                    if self.lab.preview.is_none() {
                        if ui.button("Show the latest screenshot").clicked() {
                            match latest_preview(ctx) {
                                Ok(t) => self.lab.preview = Some(t),
                                Err(e) => self.notify(e),
                            }
                        }
                    } else if ui.button("Hide the screenshot").clicked() {
                        self.lab.preview = None;
                    }
                    if let Some(t) = &self.lab.preview {
                        ui.add(egui::Image::new(t).max_width(ui.available_width()));
                    }
                }
            }
            if !health.summary.is_empty() {
                let age = crate::collection::now_ms().saturating_sub(health.last_ms) / 1000;
                let when = if health.last_ms > 0 { format!(" ({age}s ago)") } else { String::new() };
                hint(ui, &format!("{}{when}", health.summary));
                ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
            }
        });
        section(ui, "Screenshots");
        let auto = format!(
            "Each one is the whole screen, including names and chat. The newest {} stay on this PC and are never uploaded.",
            crate::diagnostics::MAX_CAPTURES
        );
        let changed = toggle(ui, "Save one whenever badges appear", &auto, &mut self.cfg.save_diagnostics);
        hint(ui, &format!("{} saves one during a match even when this is off.", self.cfg.capture_hotkey));
        let (shots, bytes) = crate::diagnostics::usage();
        let size = format!("{} saved, {:.1} MB", count(shots as u64, "screenshot"), bytes as f64 / 1e6);
        ui.label(if shots == 0 { "No screenshots saved".into() } else { size });
        ui.horizontal(|ui| {
            if ui.button("Create ZIP").on_hover_text("Screenshots and the log, to attach to a bug report").clicked() {
                let text = match crate::diagnostics::zip() {
                    Ok((path, n)) => {
                        outside(|| drop(std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn()));
                        format!("Saved {} and the log to {}", count(n as u64, "screenshot"), path.display())
                    }
                    Err(e) => format!("Couldn't create the ZIP: {e}"),
                };
                self.notify(text);
            }
            if ui.add_enabled(shots > 0, egui::Button::new("Delete screenshots")).clicked() {
                self.lab.preview = None;
                crate::diagnostics::clear();
                self.notify("Deleted the saved screenshots");
            }
        });
        section(ui, "Match recordings");
        let about = format!(
            "Keeps what the app saw and decided in each Mayhem match, so a bug can be replayed exactly. Players are renamed, but pictures of the screen can show names and chat. The newest {} stay on this PC and are never uploaded.",
            crate::world::MAX_RECORDINGS
        );
        let recording = toggle(ui, "Record my matches", &about, &mut self.cfg.record_games);
        let files = crate::world::recordings();
        let bytes: u64 = files.iter().filter_map(|p| p.metadata().ok()).map(|m| m.len()).sum();
        ui.label(format!("{} recorded, {:.0} MB. A match can take up to 400 MB.", count(files.len() as u64, "match"), bytes as f64 / 1e6));
        ui.horizontal(|ui| {
            if ui.add_enabled(!files.is_empty(), egui::Button::new("Open the folder")).clicked() {
                outside(|| drop(std::process::Command::new("explorer").arg(crate::world::dir()).spawn()));
            }
            if ui.add_enabled(!files.is_empty(), egui::Button::new("Delete recordings")).clicked() {
                for f in &files {
                    let _ = std::fs::remove_file(f);
                    let _ = std::fs::remove_file(f.with_extension("txt"));
                }
                self.notify("Deleted the recordings");
            }
        });
        let changed = changed || recording;
        changed
    }
}

fn bindings(c: &Config) -> Vec<String> {
    let mut keys = vec![
        c.companion_hotkey.clone(),
        c.panel_hotkey.clone(),
        c.capture_hotkey.clone(),
        c.rescan_hotkey.clone(),
        c.quit_hotkey.clone(),
        c.scoreboard_key.clone(),
    ];
    keys.extend(c.relic_hotkeys.iter().take(4).cloned());
    keys.resize(10, String::new());
    keys
}

fn valid_keys(keys: &[String]) -> bool {
    let mut used = std::collections::HashSet::new();
    keys.len() == 10
        && keys.iter().enumerate().all(|(i, key)| {
            if i >= 6 && key.trim().is_empty() {
                return true;
            }
            if i == 5 && key.contains('+') {
                return false;
            }
            crate::overlay::parse_hotkey(key).is_some_and(|v| used.insert(v))
        })
}

fn edit_keys(ui: &mut Ui, c: &mut Config, edit: &mut Option<Vec<String>>) -> bool {
    let keys = edit.get_or_insert_with(|| bindings(c));
    let names = [
        "Open or close this window",
        "In-game panel",
        "Take a screenshot",
        "Read the cards again",
        "Quit the app",
        "Scoreboard (one key)",
        "Blue inner relic taken",
        "Blue outer relic taken",
        "Red outer relic taken",
        "Red inner relic taken",
    ];
    for (id, label) in names.iter().enumerate() {
        if id == 6 {
            section(ui, "Relic timers");
            hint(ui, "Optional. Press one when you see a relic taken; press again to undo.");
        }
        row(ui, label, |ui| {
            field(ui, label, &mut keys[id], "Not set", 160., 30);
        });
    }
    let valid = valid_keys(keys);
    if valid {
        hint(ui, "Write combinations like Ctrl+F10.");
    } else {
        ui.colored_label(WARN, "One of these isn't a key League can share, or is used twice.");
    }
    let dirty = *keys != bindings(c);
    let mut apply = false;
    ui.horizontal(|ui| {
        apply = ui.add_enabled_ui(valid && dirty, |ui| primary(ui, "Apply")).inner.clicked();
        if ui.add_enabled(dirty, egui::Button::new("Undo")).clicked() {
            *keys = bindings(c);
        }
        if ui.button("Restore defaults").clicked() {
            *keys = bindings(&Config::default());
        }
    });
    if apply {
        c.companion_hotkey = keys[0].clone();
        c.panel_hotkey = keys[1].clone();
        c.capture_hotkey = keys[2].clone();
        c.rescan_hotkey = keys[3].clone();
        c.quit_hotkey = keys[4].clone();
        c.scoreboard_key = keys[5].clone();
        c.relic_hotkeys = keys[6..].to_vec();
    }
    apply
}

fn monitor(ui: &mut Ui, id: &str, selected: &mut String, default: &str) -> bool {
    let old = selected.clone();
    let short = |name: &str| name.trim_start_matches(r"\\.\").to_string();
    dropdown(ui, id, &if old.is_empty() { default.to_string() } else { short(&old) }, 220., |ui| {
        ui.selectable_value(selected, String::new(), default);
        for (name, v) in crate::capture::displays() {
            let label = format!("{}, {}×{}", short(&name), v.width, v.height);
            ui.selectable_value(selected, name, label);
        }
    });
    *selected != old
}

/// The parts of the overlay that can be moved, on a small picture of the screen.
fn layout_editor(ui: &mut Ui, cfg: &mut Config) -> bool {
    let mut changed = false;
    let view = crate::capture::display(&cfg.overlay_monitor).or_else(crate::capture::View::game).unwrap_or_else(crate::capture::View::primary);
    let (sw, sh, dpi) = (view.width as f32, view.height as f32, view.dpi as f32 / 96.);
    let scale = (ui.available_width().min(500.) / sw).min(260. / sh);
    hint(ui, &format!("Drag the {} panel, and the strip with calls and inhibitor timers, to where you want them.", cfg.panel_hotkey));
    let (screen, _) = ui.allocate_exact_size(vec2(sw * scale, sh * scale), Sense::hover());
    ui.painter().rect(screen, 6., FIELD, Stroke::new(1.0_f32, BORDER));
    let size = vec2(880., 565.) * (dpi * cfg.panel_scale * scale);
    let x = if cfg.panel_x < 0 { screen.width() - size.x + cfg.panel_x as f32 * scale } else { cfg.panel_x as f32 * scale };
    let y = cfg.panel_y as f32 * dpi * scale;
    let limit = (screen.size() - size).max(egui::Vec2::ZERO);
    let at = vec2(x, y).max(egui::Vec2::ZERO).min(limit);
    let panel = Rect::from_min_size(screen.min + at, size.min(screen.size()));
    let drag = ui.interact(panel, ui.id().with("move-f8"), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
    let edge = if drag.hovered() || drag.dragged() { ACCENT } else { BORDER };
    ui.painter().rect(panel, 5., CARD_HI, Stroke::new(1.0_f32, edge));
    text_at(ui, panel.center(), Align2::CENTER_CENTER, &cfg.panel_hotkey, bold(15.), TEXT);
    if drag.dragged() {
        let next = (at + drag.drag_delta()).max(egui::Vec2::ZERO).min(limit);
        cfg.panel_x = (next.x / scale).round() as i32;
        cfg.panel_y = (next.y / scale / dpi).round() as i32;
    }
    changed |= drag.drag_stopped();

    let s = sh / 1440. * 20. * cfg.hud_scale * scale;
    let (w, h) = (s * 20., s * 4.9);
    let mid = vec2(cfg.hud_x * screen.width() - w / 2., cfg.hud_y * screen.height());
    let limit = (screen.size() - vec2(w, h)).max(egui::Vec2::ZERO);
    let at = mid.max(egui::Vec2::ZERO).min(limit);
    let strip = Rect::from_min_size(screen.min + at, vec2(w, h));
    let drag = ui.interact(strip, ui.id().with("move-strip"), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
    let edge = if drag.hovered() || drag.dragged() { ACCENT } else { BORDER };
    ui.painter().rect(strip, 3., CARD_HI, Stroke::new(1.0_f32, edge));
    text_at(ui, strip.center(), Align2::CENTER_CENTER, "Push", bold(12.), TEXT);
    if drag.dragged() {
        let next = (at + drag.drag_delta()).max(egui::Vec2::ZERO).min(limit);
        cfg.hud_x = (next.x + w / 2.) / screen.width();
        cfg.hud_y = next.y / screen.height();
    }
    changed |= drag.drag_stopped();
    row(ui, "Strip size", |ui| changed |= ui.add(size_slider(&mut cfg.hud_scale, 0.6..=1.6)).changed());
    row(ui, "Panel size", |ui| changed |= ui.add(size_slider(&mut cfg.panel_scale, 0.6..=1.4)).changed());
    if ui.button("Reset positions and sizes").clicked() {
        let defaults = Config::default();
        cfg.panel_x = defaults.panel_x;
        cfg.panel_y = defaults.panel_y;
        cfg.panel_scale = defaults.panel_scale;
        (cfg.hud_x, cfg.hud_y, cfg.hud_scale) = (defaults.hud_x, defaults.hud_y, defaults.hud_scale);
        changed = true;
    }
    changed
}

fn sample(ui: &mut Ui, c: &Config) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 164.), Sense::hover());
    ui.painter().rect_filled(rect, 10., PANEL);
    let x = rect.center().x;
    let y = rect.top();
    let width = (154. * c.badge_scale).min(rect.width() - 12.);
    let lines = ["My set → 2/3", "★ 5/5", "1,240 games", "Needs Infinity Edge"];
    let mut rows = vec![];
    if c.badge_mode != "Compact" {
        if c.badge_lines[1] {
            rows.push("AP / Cooldown");
        }
        rows.extend(lines.iter().enumerate().filter(|(i, _)| c.badge_lines[i + 2]).map(|(_, v)| *v).take(if c.badge_mode == "Detailed" {
            4
        } else {
            3
        }));
    }
    let strip = if c.badge_verdict { 20. } else { 0. };
    let h = 32. + strip + rows.len() as f32 * 14.;
    let r = Rect::from_center_size(pos2(x, y + 126. - h / 2.), vec2(width, h));
    ui.painter().rect_filled(r, 6., CARD_HI);
    ui.painter().rect_stroke(r, 6., Stroke::new(1_f32, ACCENT));
    if c.badge_verdict {
        let call = crate::draft::Call::Take;
        ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(3., 3.), vec2(width - 6., 18.)), 4., rgb(call.rgb()));
        text_at(ui, pos2(x, r.top() + 12.), Align2::CENTER_CENTER, call.label(), bold(12.), BG);
    }
    let line: &[_] = if c.badge_lines[0] { &[(-49., "S+"), (-4., "58.4%"), (46., "2/47")] } else { &[(-24., "S+"), (17., "58.4%")] };
    for (dx, text) in line {
        text_at(ui, pos2(x + dx, r.top() + strip + 15.), Align2::CENTER_CENTER, text, bold(13.), TEXT);
    }
    for (i, line) in rows.iter().enumerate() {
        text_at(ui, pos2(x, r.top() + strip + 33. + 14. * i as f32), Align2::CENTER_CENTER, line, reg(11.), DIM);
    }
    text_at(ui, pos2(x, y + 144.), Align2::CENTER_CENTER, "Jeweled Gauntlet", semi(12.), DIM);
}

fn latest_preview(ctx: &egui::Context) -> Result<egui::TextureHandle, String> {
    let path = std::fs::read_dir(crate::diagnostics::dir())
        .map_err(|_| "No saved screenshots")?
        .flatten()
        .map(|p| p.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jpg"))
        .max()
        .ok_or("No saved screenshots")?;
    let img = image::open(&path).map_err(|e| e.to_string())?.thumbnail(960, 540).to_rgba8();
    Ok(ctx.load_texture(
        "diagnostic",
        egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img),
        egui::TextureOptions::LINEAR,
    ))
}

#[test]
fn shortcut_editor_checks_duplicates_and_range() {
    let mut k = bindings(&Config::default());
    assert!(valid_keys(&k));
    k[0] = "ctrl+shift+F8".into();
    assert!(!valid_keys(&k));
    k[0] = "F29".into();
    assert!(!valid_keys(&k));
    k[0] = "ctrl+F11".into();
    k[6].clear();
    assert!(valid_keys(&k));
}
