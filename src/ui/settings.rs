use super::*;

fn group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).font(bold(18.)).color(TEXT));
        ui.add_space(3.);
        add(ui);
    });
    ui.add_space(8.);
}

fn toggle(ui: &mut Ui, label: &str, value: &mut bool) -> bool {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *value, label));
    let track = Rect::from_center_size(rect.right_center() - vec2(20., 0.), vec2(38., 21.));
    let t = ui.ctx().animate_bool(resp.id, *value);
    let x = egui::lerp(track.left() + 10.5..=track.right() - 10.5, t);
    ui.painter().rect_filled(track, 11., if *value { ACCENT } else { CARD_HI });
    ui.painter().circle_filled(pos2(x, track.center().y), 7., if *value { BG } else { DIM });
    if resp.has_focus() || resp.hovered() {
        ui.painter().rect_stroke(track.expand(1.), 12., Stroke::new(1.0_f32, TEXT));
    }
    text_at(ui, rect.left_center(), Align2::LEFT_CENTER, label, semi(14.), if resp.hovered() { ACCENT } else { TEXT });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).changed()
}

impl App {
    pub(super) fn tab_settings(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(page_frame()).show(ctx,|ui|page_scroll(ui,"settings-page",|ui|{
            self.page_header(ui,"Settings",&format!("Mayhem Companion   /   v{}     ·     Changes save automatically",env!("CARGO_PKG_VERSION")));
            let mut changed=false;
            ui.spacing_mut().item_spacing.x=16.;
            ui.columns(2,|cols|{
                group(&mut cols[0],"Champion select",|ui|{
                    changed|=toggle(ui,"Open on champion select",&mut self.cfg.open_companion_in_champ_select);
                    changed|=toggle(ui,"Show champion goals in Live",&mut self.cfg.show_champion_challenges);
                    ui.colored_label(DIM,"Hover a bench champion to preview goals. Select a goal to compare eligibility across the bench.");
                });
                group(&mut cols[0],"Build imports",|ui|{
                    changed|=toggle(ui,"Import item builds automatically",&mut self.cfg.import_item_set);
                    changed|=toggle(ui,"Replace builds from other tools",&mut self.cfg.replace_tool_builds);
                    ui.colored_label(DIM,"Only recognized tool builds for the current champion are replaced. Personal builds are kept.");
                    ui.separator();
                    changed|=ui.radio_value(&mut self.cfg.combined_item_sets,false,"Separate page for each build style").changed();
                    changed|=ui.radio_value(&mut self.cfg.combined_item_sets,true,"All builds on one page").changed();
                });
                group(&mut cols[0],"In game",|ui|{
                    let mut keep=!self.cfg.close_companion_in_game;
                    changed|=toggle(ui,"Keep the companion open",&mut keep);
                    self.cfg.close_companion_in_game=!keep;
                    changed|=toggle(ui,&format!("Open the {} panel when you die",self.cfg.panel_hotkey.clone()),&mut self.cfg.panel_on_death);
                    ui.colored_label(DIM,"Closes when you respawn, and stays out of the way of augment cards.");
                    changed|=toggle(ui,"ARAMKit skill priorities and win rates",&mut self.cfg.aramkit);
                    ui.colored_label(DIM,"Loads the public page for your champion. Only matching patches are shown.");
                    if keep==false {self.cfg.dashboard=false;}
                    if toggle(ui,"Persistent live dashboard",&mut self.cfg.dashboard){
                        if self.cfg.dashboard{self.cfg.close_companion_in_game=false;}
                        changed=true;
                    }
                    if monitor(ui,"Companion",&mut self.cfg.companion_monitor,"Last position"){
                        if let Some(hwnd)=placement::own_window(crate::overlay::COMPANION_TITLE){placement::move_to(hwnd,&self.cfg.companion_monitor);}
                        changed=true;
                    }
                    changed|=monitor(ui,"F8 panel",&mut self.cfg.overlay_monitor,"Follow League");
                    ui.small("Badges and timers always follow the game.");
                    changed|=layout_editor(ui,&mut self.cfg);
                });
                group(&mut cols[0],"Card badges",|ui|{
                    ui.horizontal_wrapped(|ui|for style in ["Compact","Standard","Detailed"]{
                        changed|=ui.selectable_value(&mut self.cfg.badge_mode,style.into(),style).changed();
                    });
                    changed|=toggle(ui,"Lead with what to do",&mut self.cfg.badge_verdict);
                    sample(ui,&self.cfg);
                    for (i,label) in ["Rank","Build fit","Pair and set","Stars","Sample and reference","Other notes"].iter().enumerate(){
                        changed|=ui.add_enabled(i==0||self.cfg.badge_mode!="Compact",egui::Checkbox::new(&mut self.cfg.badge_lines[i],*label)).changed();
                    }
                });
                group(&mut cols[0],"Shortcuts",|ui|{
                    changed|=edit_keys(ui,&mut self.cfg,&mut self.lab.keys);
                });
                group(&mut cols[1],"Power and performance",|ui|{
                    ui.horizontal_wrapped(|ui|for profile in ["Eco","Balanced","Responsive"]{
                        changed|=ui.selectable_value(&mut self.cfg.performance,profile.into(),profile).changed();
                    });
                    ui.small("Eco doubles the scan interval. Responsive halves it.");
                    changed|=toggle(ui,"Use Eco on battery",&mut self.cfg.battery_saver);
                    changed|=toggle(ui,"Release unused RAM after games",&mut self.cfg.trim_on_idle);
                    changed|=toggle(ui,"Allow update checks while dormant",&mut self.cfg.idle_updates);
                    ui.small("Sleep, pause and automatic startup are available in the tray.");
                });
                group(&mut cols[1],"Overlay check",|ui|{
                    let s=self.shared.read().unwrap();
                    let health=&s.scan_health;
                    if !health.summary.is_empty(){
                        ui.colored_label(ACCENT,&health.summary);
                        if health.last_ms>0{
                            ui.small(format!("Last sample {}s ago · text similarity estimates OCR quality",(crate::collection::now_ms().saturating_sub(health.last_ms))/1000));
                            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
                        }
                    }
                    let step=self.lab.wizard;
                    ui.strong(format!("Step {} of 3",step+1));
                    match step{
                        0=>{ui.label(if s.client==Client::Connected {"League connected. Start a Mayhem match."}else{"Open League. If it stays offline, check the League folder in config.json."});}
                        1=>{
                            ui.label(if !self.cfg.scan_cards {"Scanning is disabled in config.json."}else if s.game.is_none(){"Waiting for an active match. Use borderless or windowed mode."}else{"Open an offer, then rescan. Check the card count and text match above."});
                            if ui.add_enabled(s.game.is_some(),egui::Button::new("Recalibrate and rescan")).clicked(){let _=self.tx.send(Msg::Ui(UiCmd::Rescan));}
                        }
                        _=>{
                            ui.label("Check alignment in the sample. Adjust scale under Overlay layout. Correct missed picks in Live.");
                            if ui.button("View latest local screenshot").clicked(){
                                match latest_preview(ctx){Ok(t)=>self.lab.preview=Some(t),Err(e)=>self.settings_status=e}
                            }
                            if let Some(t)=self.lab.preview.as_ref(){
                                ui.add(egui::Image::new(t).max_width(ui.available_width()));
                                if ui.button("Hide screenshot").clicked(){self.lab.preview=None;}
                            }
                        }
                    }
                    ui.horizontal(|ui|{
                        if ui.add_enabled(step>0,egui::Button::new("Back")).clicked(){self.lab.wizard-=1;}
                        if ui.button(if step==2{"Restart checks"}else{"Next"}).clicked(){self.lab.wizard=(step+1)%3;}
                    });
                });
                group(&mut cols[1],"Updates",|ui|{
                    changed|=toggle(ui,"Download app updates",&mut self.cfg.auto_update_app);
                    ui.colored_label(DIM,"Checks at launch and every six hours. Quit from the tray and reopen to install a verified update.");
                    changed|=toggle(ui,"Refresh ARAM data",&mut self.cfg.auto_update_data);
                    ui.colored_label(DIM,format!("Refreshes every {} hours. Cached data stays available offline.",self.cfg.cache_hours));
                    ui.add_space(6.);
                    ui.horizontal_wrapped(|ui|{
                        if ui.button("Check for updates").clicked(){let _=self.tx.send(Msg::Ui(UiCmd::CheckUpdates));}
                        if ui.button("Refresh data now").clicked(){
                            self.data.load_async("refresh".into(),|d|d.refresh(),repaint);
                            let _=self.tx.send(Msg::Ui(UiCmd::RefreshData));
                        }
                    });
                    let status=self.shared.read().unwrap().update_status.clone();
                    if !status.is_empty(){ui.colored_label(ACCENT,status);}
                    if let Some(e)=self.data.load_error("refresh"){ui.colored_label(BAD,e);}
                });
                group(&mut cols[1],"Diagnostics",|ui|{
                    changed|=toggle(ui,"Save screenshots when badges appear",&mut self.cfg.save_diagnostics);
                    ui.colored_label(DIM,format!("Captures the entire screen, including names and chat. The newest {} screenshots and scanner notes stay on this PC.",crate::diagnostics::MAX_CAPTURES));
                    ui.colored_label(DIM,format!("Press {} during a game for a single capture, even when automatic capture is off.",self.cfg.capture_hotkey));
                    let (shots,bytes)=crate::diagnostics::usage();
                    ui.label(RichText::new(format!("{shots} saved   ·   {:.1} MB",bytes as f64/1e6)).font(semi(13.)).color(ACCENT));
                    ui.horizontal_wrapped(|ui|{
                        if ui.button("Create ZIP").clicked(){
                            self.settings_status=match crate::diagnostics::zip(){
                                Ok((path,n))=>{
                                    let _=std::process::Command::new("explorer").arg(format!("/select,{}",path.display())).spawn();
                                    format!("Saved {n} screenshots and the log to {}",path.display())
                                }
                                Err(e)=>format!("Couldn't create the ZIP: {e}")
                            };
                        }
                        if ui.add_enabled(shots>0,egui::Button::new("Delete screenshots")).clicked(){
                            self.lab.preview=None;
                            crate::diagnostics::clear();
                            self.settings_status="Diagnostic screenshots deleted".into();
                        }
                    });
                    if !self.settings_status.is_empty(){ui.label(&self.settings_status);}
                });
            });
            if changed{self.settings_status="Settings saved".into();self.save_preferences();}
        }));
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
    egui::Grid::new("key-map").show(ui, |ui| {
        for (id, label) in
            ["Companion", "Panel", "Screenshot", "Rescan", "Quit", "Scoreboard", "Blue inner", "Blue outer", "Red outer", "Red inner"]
                .iter()
                .enumerate()
        {
            ui.label(*label);
            ui.add(egui::TextEdit::singleline(&mut keys[id]).char_limit(30).desired_width(152.));
            ui.end_row();
        }
    });
    ui.small("Example Ctrl+F10. The scoreboard uses one key. Blank relic keys disable those shortcuts.");
    let valid = valid_keys(keys);
    if !valid {
        ui.colored_label(WARN, "Check for invalid keys or duplicates.");
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button("Defaults").clicked() {
            *keys = bindings(&Config::default());
        }
        if ui.button("Undo").clicked() {
            *keys = bindings(c);
        }
        if ui.add_enabled(valid && keys != &bindings(c), egui::Button::new("Apply keys")).clicked() {
            c.companion_hotkey = keys[0].clone();
            c.panel_hotkey = keys[1].clone();
            c.capture_hotkey = keys[2].clone();
            c.rescan_hotkey = keys[3].clone();
            c.quit_hotkey = keys[4].clone();
            c.scoreboard_key = keys[5].clone();
            c.relic_hotkeys = keys[6..].to_vec();
            return true;
        }
        false
    })
    .inner
}

fn monitor(ui: &mut Ui, id: &str, selected: &mut String, default: &str) -> bool {
    let old = selected.clone();
    ui.label(id);
    egui::ComboBox::from_id_salt(id)
        .width(220.)
        .selected_text(if old.is_empty() { default } else { old.trim_start_matches(r"\\.\") })
        .show_ui(ui, |ui| {
            ui.selectable_value(selected, String::new(), default);
            for (name, v) in crate::capture::displays() {
                let label = format!("{} · {}×{}", name.trim_start_matches(r"\\.\"), v.width, v.height);
                ui.selectable_value(selected, name, label);
            }
        });
    *selected != old
}

fn sample(ui: &mut Ui, c: &Config) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 145.), Sense::hover());
    ui.painter().rect_filled(rect, 10., BG);
    let x = rect.center().x;
    let y = rect.top();
    let width = (154. * c.badge_scale).min(rect.width() - 12.);
    let lines = ["My set → 2/3", "★ 5/5", "1,240 games", "Needs Infinity Edge"];
    let mut rows = vec![];
    if c.badge_mode != "Compact" {
        if c.badge_lines[1] {
            rows.push("✓ FITS BUILD · AP");
        }
        rows.extend(lines.iter().enumerate().filter(|(i, _)| c.badge_lines[i + 2]).map(|(_, v)| *v).take(if c.badge_mode == "Detailed" {
            4
        } else {
            3
        }));
    }
    let strip = if c.badge_verdict { 20. } else { 0. };
    let h = 32. + strip + rows.len() as f32 * 14.;
    let r = Rect::from_center_size(pos2(x, y + 110. - h / 2.), vec2(width, h));
    ui.painter().rect_filled(r, 6., CARD_HI);
    ui.painter().rect_stroke(r, 6., Stroke::new(1_f32, ACCENT));
    if c.badge_verdict {
        let call = crate::draft::Call::Take;
        ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(3., 3.), vec2(width - 6., 18.)), 4., rgb(call.rgb()));
        text_at(ui, pos2(x, r.top() + 12.), Align2::CENTER_CENTER, call.label(), bold(12.), BG);
    }
    text_at(
        ui,
        pos2(x, r.top() + strip + 15.),
        Align2::CENTER_CENTER,
        if c.badge_lines[0] { "S+    58.4%    2/47" } else { "S+    58.4%" },
        bold(13.),
        TEXT,
    );
    for (i, line) in rows.iter().enumerate() {
        text_at(ui, pos2(x, r.top() + strip + 33. + 14. * i as f32), Align2::CENTER_CENTER, line, reg(11.), DIM);
    }
    text_at(ui, pos2(x, y + 127.), Align2::CENTER_CENTER, "Jeweled Gauntlet · sample", semi(12.), PINK);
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
