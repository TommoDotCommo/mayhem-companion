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
                    changed|=toggle(ui,"Show champion challenge dots",&mut self.cfg.show_champion_challenges);
                    ui.colored_label(DIM,"Filled dots mark completed challenges. Hover a champion for details.");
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
                    changed|=toggle(ui,"ARAMKit skill priorities and win rates",&mut self.cfg.aramkit);
                    ui.colored_label(DIM,"Loads the public page for your champion. Only matching patches are shown.");
                    changed|=layout_editor(ui,&mut self.cfg);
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
