use super::*;
use crate::{collection, combos, config::Plan};

#[derive(Default)]
pub(super) struct Lab {
    pub plan: Plan,
    pub query: String,
    pub category: usize,
    code: String,
    pub notice: String,
    pub page: usize,
    book_filter: String,
    missing: bool,
    period: usize,
    pub correction: String,
    pub keys: Option<Vec<String>>,
    pub wizard: usize,
    pub preview: Option<egui::TextureHandle>,
}

fn choices(ui: &mut Ui, current: &mut usize, labels: &[&str]) -> bool {
    let before = *current;
    ui.horizontal_wrapped(|ui| {
        for (i, title) in labels.iter().enumerate() {
            ui.selectable_value(current, i, *title);
        }
    });
    *current != before
}

impl App {
    pub(super) fn tab_lab(&mut self, ctx: &egui::Context, meta: &Meta) {
        self.load_history(true);
        let before = (self.cfg.plans.clone(), self.cfg.augment_goal.clone());
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
            page_scroll(ui, "lab", |ui| {
                self.page_header(ui, "Build lab", "Try a build, track your collection and share a personal record.");
                choices(ui, &mut self.lab.page, &["Planner", "Presets", "Collection", "Records"]);
                if !self.lab.notice.is_empty() {
                    ui.colored_label(ACCENT, &self.lab.notice);
                }
                ui.add_space(8.);
                match self.lab.page {
                    0 => self.planner(ui, meta),
                    1 => self.presets(ui, meta),
                    _ => self.collection(ui, meta),
                }
            })
        });
        if before.0 != self.cfg.plans || before.1 != self.cfg.augment_goal {
            self.save_preferences();
        }
    }

    fn planner(&mut self, ui: &mut Ui, meta: &Meta) {
        let dd = self.data.items_cached();
        if dd.is_none() {
            self.data.load_async("items".into(), |d| d.items().map(|_| ()), repaint);
        }
        let lab = &mut self.lab;
        let p = &mut lab.plan;
        ui.columns(2,|col|{
            card(&mut col[0],|ui|{
                ui.set_width(ui.available_width());
                if choices(ui,&mut lab.category,&["Champions","Items","Augments"]) {lab.query.clear();}
                ui.add(egui::TextEdit::singleline(&mut lab.query).hint_text("Search this patch").desired_width(f32::INFINITY));
                if lab.category==2 && ui.small_button("Load my tracked augments").clicked(){p.augments=self.cfg.augment_goal.clone();}
                let q=norm(&lab.query);
                let mut list:Vec<(u32,&str,String)>=match lab.category{
                    0=>meta.champs.iter().filter_map(|(id,c)|Some((id.parse().ok()?,c.name_en.as_str(),c.tags.join(" / ")))).collect(),
                    1=>meta.item_lut.iter().filter_map(|(id,c)|Some((id.parse().ok()?,c.e.as_str(),format!("{:.0}g",c.p)))).collect(),
                    _=>meta.augs.iter().filter_map(|(id,c)|Some((id.parse().ok()?,c.name_en.as_str(),c.rarity.trim_start_matches('k').into()))).collect()
                };
                list.retain(|(_,n,_)|norm(n).contains(&q));
                list.sort_by_key(|(_,n,_)|*n);
                if list.is_empty(){ui.colored_label(DIM,"No matches for this search.");}
                ScrollArea::vertical().id_salt(("catalog",lab.category,&lab.query)).max_height(425.).show_rows(ui,32.,list.len(),|ui,range|{
                    for &(id,name,ref detail) in &list[range]{
                        let (on,full)=match lab.category{0=>(p.champion==id,false),1=>(p.items.contains(&id),p.items.len()>=6),_=>(p.augments.contains(&id),p.augments.len()>=4)};
                        ui.horizontal(|ui|{
                            let url=match lab.category{0=>meta.champs[&id.to_string()].image.clone(),1=>meta.item_icon(id),_=>meta.aug_icon(id).unwrap_or_default()};
                            icon(ui,self.images.get(ui.ctx(),&url),25.,5.);
                            if ui.add_enabled(on||!full,egui::SelectableLabel::new(on,RichText::new(name).font(semi(14.)))).clicked(){
                                if lab.category==0 {p.champion=if on{0}else{id};}
                                else {
                                    let v=if lab.category==1{&mut p.items}else{&mut p.augments};
                                    if on {v.retain(|x|*x!=id);}else{v.push(id);}
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center),|ui|{ui.colored_label(DIM,detail);});
                        });
                    }
                });
            });
            card(&mut col[1],|ui|{
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui|{
                    if let Some(c)=meta.champs.get(&p.champion.to_string()){
                        icon(ui,self.images.get(ui.ctx(),&c.image),40.,8.);
                    }
                    ui.label(RichText::new(if p.champion==0{"Any champion"}else{meta.champ_name(p.champion)}).font(bold(22.)));
                    egui::ComboBox::from_id_salt("role").selected_text(if p.role.is_empty(){"Any role"}else{&p.role}).show_ui(ui,|ui|{
                        for role in ["","Mage","Tank","Fighter","Assassin","Marksman","Support"] {
                            ui.selectable_value(&mut p.role,role.to_string(),if role.is_empty(){"Any role"}else{role});
                        }
                    });
                });
                ui.add(egui::TextEdit::singleline(&mut p.name).char_limit(48).hint_text("Name this preset"));
                let cost:f64=p.items.iter().filter_map(|id|meta.item_lut.get(&id.to_string())).map(|i|i.p).sum();
                ui.colored_label(ACCENT,format!("Items   {}/6    ·    {:.0}g",p.items.len(),cost));
                ui.horizontal_wrapped(|ui|{
                    for id in p.items.clone(){if ui.small_button(format!("{}  ×",meta.item_name(id))).clicked(){p.items.retain(|x|*x!=id);}}
                });
                if p.items.is_empty(){ui.small("Choose items to estimate gold, stats and build fit.");}
                let profile=dd.as_ref().map(|d|build_profile(d,&p.items));
                if let (Some(profile),Some(dd))=(&profile,&dd){
                    ui.label(profile.labels(meta).join(" / "));
                    ui.horizontal_wrapped(|ui|{
                        for (stat,title) in [("FlatMagicDamageMod","AP"),("FlatPhysicalDamageMod","AD"),("FlatHPPoolMod","HP"),("FlatArmorMod","armor"),("FlatSpellBlockMod","MR")]{
                            let sum:f64=p.items.iter().filter_map(|id|dd.get(&id.to_string())?.stats.get(stat)).sum();
                            if sum>0.{ui.colored_label(GOOD,format!("+{sum:.0} {title}"));}
                        }
                    });
                }
                ui.separator();
                ui.colored_label(PINK,format!("Augments   {}/4",p.augments.len()));
                let detail=self.data.champ_cached(p.champion);
                if p.champion!=0 && detail.is_none(){
                    let id=p.champion;
                    self.data.load_async(format!("champ{id}"),move|d|d.champ(id).map(|_|()),repaint);
                }
                for id in p.augments.clone(){
                    ui.horizontal_wrapped(|ui|{
                        if ui.small_button(format!("{}  ×",combos::name(meta,id))).clicked(){p.augments.retain(|x|*x!=id);}
                        if let Some(a)=meta.augs.get(&id.to_string()){
                            if let Some((f,_))=profile.as_ref().and_then(|b|augment_fit(&a.cats,b)){
                                let (text,color)=match f{Fit::Fits=>("Fits",GOOD),Fit::Off=>("Off build",WARN),Fit::Any=>("Flexible",DIM)};
                                ui.colored_label(color,text);
                            }
                            if let Some(d)=&detail{
                                if let Some(stat)=d.pool.iter().find(|s|s.id==id){
                                    ui.small(format!("{} · {:.0} games",pct(stat.wr),stat.g));
                                }else if !d.pool.is_empty(){ui.colored_label(WARN,"No champion sample");}
                            }
                        }
                    });
                }
                if collection::jackpot(meta,&p.augments){ui.colored_label(PINK,"Jackpot · two or more pairs");}
                for (k,v) in combos::tracker(meta,&p.augments,&[],detail.as_ref().map(|d|d.pool.as_slice()).unwrap_or_default()){
                    ui.colored_label(DIM,format!("{k}   {v}"));
                }
                ui.small("Estimates use listed item stats and individual card samples. Passives, purchase restrictions and ability scaling are excluded.");
                ui.horizontal_wrapped(|ui|{
                    if ui.add_enabled(!p.name.trim().is_empty()&&(!p.augments.is_empty()||!p.items.is_empty()),egui::Button::new("Save preset")).clicked(){
                        if let Some(old)=self.cfg.plans.iter_mut().find(|v|v.name==p.name){*old=p.clone();}else{self.cfg.plans.push(p.clone());}
                        lab.notice=format!("Saved {}",p.name);
                    }
                    if ui.add_enabled(!p.augments.is_empty(),egui::Button::new("Track this set")).clicked(){
                        self.cfg.augment_goal=p.augments.clone();
                        lab.notice="Tracking in Live and F8".into();
                    }
                    if ui.button("Copy code").clicked(){ui.ctx().copy_text(p.code());lab.notice="Build code copied".into();}
                    if ui.button("Reset").clicked(){*p=Plan::default();lab.notice.clear();}
                });
            });
        });
    }

    fn presets(&mut self, ui: &mut Ui, meta: &Meta) {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.lab.code).hint_text("Paste a MAY1 share code").desired_width(340.));
            if ui.button("Preview import").clicked() {
                match Plan::decode(&self.lab.code, meta) {
                    Ok(plan) => {
                        self.lab.plan = plan;
                        self.lab.page = 0;
                        self.lab.notice = "Imported draft · save it to keep it".into();
                    }
                    Err(e) => self.lab.notice = e,
                }
            }
        });
        ui.small("Saving with the same preset name replaces it. Tracking applies your selected goal to all champions.");
        if !self.cfg.saved_builds.is_empty() {
            ui.collapsing("Builds saved from Live", |ui| {
                for (index, (champion, items)) in self.cfg.saved_builds.iter().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        let name = meta.champ_name(*champion);
                        if ui.button(format!("Edit {name} #{}", index + 1)).clicked() {
                            let known: Vec<_> =
                                items.iter().copied().filter(|id| meta.item_lut.contains_key(&id.to_string())).take(6).collect();
                            self.lab.notice = format!("Loaded {} of {} items available for this patch", known.len(), items.len());
                            self.lab.plan =
                                Plan { name: format!("{name} #{}", index + 1), champion: *champion, items: known, ..Default::default() };
                            self.lab.page = 0;
                        }
                        ui.small(items.iter().map(|id| meta.item_name(*id)).collect::<Vec<_>>().join(" · "));
                    });
                }
            });
        }
        if self.cfg.plans.is_empty() {
            ui.colored_label(DIM, "Create a named item or augment build in Planner to save your first preset.");
        }
        for (idx, p) in self.cfg.plans.clone().into_iter().enumerate() {
            ui.push_id(idx, |ui| {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(&p.name);
                        ui.colored_label(ACCENT, if p.champion == 0 { "Any champion" } else { meta.champ_name(p.champion) });
                        ui.small(&p.role);
                        if ui.button("Edit").clicked() {
                            self.lab.plan = p.clone();
                            self.lab.page = 0;
                        }
                        if ui.button("Copy code").clicked() {
                            ui.ctx().copy_text(p.code());
                            self.lab.notice = "Build code copied".into();
                        }
                        if ui.add_enabled(!p.augments.is_empty(), egui::Button::new("Track")).clicked() {
                            self.cfg.augment_goal = p.augments.clone();
                            self.lab.notice = format!("Tracking {}", p.name);
                        }
                        if ui.button("Remove").clicked() {
                            self.cfg.plans.remove(idx);
                        }
                    });
                    ui.label(
                        p.augments
                            .iter()
                            .map(|id| combos::name(meta, *id))
                            .chain(p.items.iter().map(|id| meta.item_name(*id)))
                            .collect::<Vec<_>>()
                            .join("   ·   "),
                    );
                })
            });
        }
    }

    fn collection(&mut self, ui: &mut Ui, meta: &Meta) {
        let records = self.lab.page == 3;
        let all = &self.history_records;
        let now = collection::now_ms();
        let mut games = all.as_slice();
        if records {
            choices(ui, &mut self.lab.period, &["All matches", "Session", "7 days", "30 days"]);
            games = match self.lab.period {
                1 => collection::session(all, now),
                2 | 3 => {
                    let age = if self.lab.period == 2 { 7 } else { 30 };
                    &all[..all.partition_point(|g| now.saturating_sub(g.created_ms) <= age * 86_400_000)]
                }
                _ => games,
            };
        }
        let book = collection::book(meta, games);
        let found = meta.augs.keys().filter(|id| id.parse::<u32>().ok().is_some_and(|id| book.cards.contains_key(&id))).count();
        let complete = book.pairs.values().filter(|v| **v > 0).count();
        let metrics = [
            ("Augments", format!("{found} / {}", meta.augs.len()), ACCENT),
            ("Pairs", format!("{complete} / {}", book.pairs.len()), GOOD),
            ("Jackpots", book.jackpots.to_string(), PINK),
            ("Sets completed", book.sets.to_string(), TEXT),
        ];
        ui.columns(4, |cols| {
            for (col, (label, value, color)) in cols.iter_mut().zip(&metrics) {
                card(col, |ui| {
                    ui.set_width(ui.available_width());
                    ui.colored_label(DIM, *label);
                    ui.label(RichText::new(value).font(bold(20.)).color(*color));
                });
            }
        });
        ui.small(
            "A jackpot means two or more catalog pairs in one match. Sets require at least two tracked cards. All counts are personal.",
        );
        ui.horizontal_wrapped(|ui| {
            ui.strong(collection::record(games));
            if ui.add_enabled(!games.is_empty(), egui::Button::new("Save achievement card")).clicked() {
                let mut lines = vec![collection::record(games)];
                lines.extend(metrics.iter().map(|(k, v, _)| format!("{k}    {v}")));
                let title =
                    if records { ["All matches", "Session", "Last 7 days", "Last 30 days"][self.lab.period] } else { "My collection" };
                self.lab.notice = collection::share(title, &lines).map(|p| format!("Saved {}", p.display())).unwrap_or_else(|e| e);
            }
        });
        if records {
            if games.is_empty() {
                ui.colored_label(DIM, "No recorded matches in this period.");
                return;
            }
            ui.heading("Champion records");
            let mut rows: Vec<_> = book.champions.iter().collect();
            rows.sort_by_key(|(_, r)| std::cmp::Reverse(r.0));
            egui::Grid::new("records").striped(true).spacing([38., 8.]).show(ui, |ui| {
                for s in ["Champion", "Most damage", "Most kills", "Most assists"] {
                    ui.strong(s);
                }
                ui.end_row();
                for (id, (d, k, a)) in rows {
                    ui.label(meta.champ_name(*id));
                    ui.colored_label(ACCENT, d.to_string());
                    ui.label(k.to_string());
                    ui.label(a.to_string());
                    ui.end_row();
                }
            });
            ui.heading("One-time discoveries");
            ui.small("Three or more augments seen together only once in the selected period.");
            for (ids, _) in &book.rare {
                ui.label(ids.iter().map(|id| combos::name(meta, *id)).collect::<Vec<_>>().join("  +  "));
            }
            return;
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.lab.book_filter).hint_text("Find an augment"));
            ui.checkbox(&mut self.lab.missing, "Missing only");
        });
        let q = norm(&self.lab.book_filter);
        ui.columns(2, |cols| {
            cols[0].heading("Pair checklist");
            for (a, b, kind) in combos::catalog(meta) {
                let count = book.pairs[&(a, b)];
                let label = format!("{} + {}", combos::name(meta, a), combos::name(meta, b));
                if (count > 0 && self.lab.missing) || !norm(&label).contains(&q) {
                    continue;
                }
                if cols[0]
                    .selectable_label(count > 0, format!("{}   {label}", if count > 0 { "✓" } else { "○" }))
                    .on_hover_text(format!("{kind} · {count} matches · Open in planner"))
                    .clicked()
                {
                    self.lab.plan = Plan { name: kind.into(), augments: vec![a, b], ..Default::default() };
                    self.lab.page = 0;
                }
            }
            cols[1].heading("Augment book");
            for r in &self.aug_rows {
                let count = book.cards.get(&r.id).copied().unwrap_or(0);
                if (count > 0 && self.lab.missing) || !r.key.contains(&q) {
                    continue;
                }
                cols[1].horizontal(|ui| {
                    if ui.is_rect_visible(egui::Rect::from_min_size(ui.cursor().min, vec2(28., 28.))) {
                        icon(ui, self.images.get(ui.ctx(), &r.icon), 26., 5.);
                    } else {
                        ui.allocate_space(vec2(26., 26.));
                    }
                    if ui
                        .selectable_label(count > 0, format!("{}   {}    ·   {count}", if count > 0 { "✓" } else { "○" }, r.name))
                        .clicked()
                    {
                        self.aug_selected = Some(r.id);
                        self.tab = Tab::Augments;
                    }
                });
            }
        });
    }
}
