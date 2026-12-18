use super::*;

impl App {
    pub(super) fn tab_changes(&mut self, ctx: &egui::Context, meta: &Meta) {
        let changes = &meta.patch_changes;
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
            page_scroll(ui,"patch-changes", |ui| {
                if changes.current_patch.is_empty() || changes.baseline_patch.is_empty(){
                    self.page_header(ui,"Patch changes","Waiting for comparison data");
                    return;
                }
                self.page_header(ui,"Patch changes",&format!("{} vs {}    /    {} current games    /    {} previous games",
                    changes.current_patch,changes.baseline_patch,dashboard::games(changes.current_games),dashboard::games(changes.baseline_games)));
                ui.horizontal(|ui|{
                    for (i,label) in ["Champions","Augments","Items"].iter().enumerate(){
                        ui.selectable_value(&mut self.change_group,i,*label);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                        ui.label(RichText::new("Win-rate change in percentage points").color(DIM));
                    });
                });
                ui.add_space(10.);
                let (up,down)=match self.change_group{
                    0=>(&changes.hero_risers,&changes.hero_fallers),
                    1=>(&changes.augment_risers,&changes.augment_fallers),
                    _=>(&changes.item_risers,&changes.item_fallers),
                };
                let max=up.iter().chain(down).map(|row|row.delta.abs()).fold(0.001,f64::max);
                ui.columns(2,|cols|{
                    for (col,(label,rows,color)) in cols.iter_mut().zip([("Rising",up,GOOD),("Falling",down,BAD)]){
                        card(col,|ui|{
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui|{
                                ui.label(RichText::new(label).font(bold(19.)).color(color));
                                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                                    ui.label(RichText::new("Previous   →   Current             Change").font(semi(12.)).color(DIM));
                                });
                            });
                            if rows.is_empty(){ui.label("No qualifying changes in this sample.");}
                            for row in rows.iter().filter(|r|r.current_wr.is_finite()&&r.baseline_wr.is_finite()&&r.delta.is_finite()&&r.current_games>0.&&r.baseline_games>0.){
                                let name=if row.name_en.is_empty(){format!("#{}",row.id)}else{row.name_en.clone()};
                                let url=match self.change_group {
                                    0=>meta.champs.get(&row.id.to_string()).map(|c|c.image.clone()),
                                    1=>meta.aug_icon(row.id),
                                    _=>Some(meta.item_icon(row.id))
                                };
                                let tex=url.and_then(|url|self.tex(ui.ctx(),&url));
                                let click=self.change_group!=2;
                                let (rect,resp)=ui.allocate_exact_size(vec2(ui.available_width(),50.),if click{Sense::click()}else{Sense::hover()});
                                let p=ui.painter();
                                let (l,y,r)=(rect.left(),rect.center().y,rect.right());
                                if resp.hovered(){p.rect_filled(rect,8.,CARD_HI);}
                                paint_icon(ui,Rect::from_center_size(pos2(l+23.,y),vec2(36.,36.)),tex,8.);
                                let title=elide(ui,&name,semi(14.),rect.width()-273.);
                                text_at(ui,pos2(l+51.,y-9.),Align2::LEFT_CENTER,&title,semi(14.),TEXT);
                                text_at(ui,pos2(l+51.,y+10.),Align2::LEFT_CENTER,&format!("{} → {} games",dashboard::games(row.baseline_games),dashboard::games(row.current_games)),reg(11.5),DIM);
                                text_at(ui,pos2(r-159.,y),Align2::RIGHT_CENTER,&pct(row.baseline_wr),reg(13.),DIM);
                                text_at(ui,pos2(r-144.,y),Align2::CENTER_CENTER,"→",reg(13.),FAINT);
                                text_at(ui,pos2(r-88.,y),Align2::RIGHT_CENTER,&pct(row.current_wr),semi(13.),TEXT);
                                text_at(ui,pos2(r-6.,y-5.),Align2::RIGHT_CENTER,&format!("{:+.2} pp",row.delta*100.),bold(13.),color);
                                let bar=Rect::from_min_size(pos2(r-68.,y+9.),vec2(62.,3.));
                                p.rect_filled(bar,1.5,BORDER);
                                p.rect_filled(Rect::from_min_size(bar.min,vec2(62.*(row.delta.abs()/max) as f32,3.)),1.5,color);
                                let resp=resp.on_hover_text(format!("{name} · {} → {} games",row.baseline_games as u64,row.current_games as u64));
                                if click && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked(){
                                    if self.change_group==0 {self.selected=Some(row.id);self.search.clear();self.tab=Tab::Champions;}
                                    else {self.aug_selected=Some(row.id);self.tab=Tab::Augments;}
                                }
                            }
                        });
                    }
                });
                ui.add_space(12.);
                ui.colored_label(DIM,"ARAMMeta · Observed win rates can shift with player choices and sample size. Only entries that meet the minimum sample are shown.");
            });
        });
    }
}
