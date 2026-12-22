//! Companion window (egui, GPU-rendered, repaints only on input or new data).

mod challenges;
mod dashboard;
mod images;
mod history;
mod lab;
mod insights;
mod placement;
mod practice;
mod settings;
mod widgets;

use crate::config::Config;
use crate::data::Data;
use crate::engine::Msg;
use crate::model::*;
use crate::state::*;
use egui::{pos2, vec2, Align, Align2, Color32, Layout, Margin, Rect, RichText, Rounding, ScrollArea, Sense, Stroke, Ui};
use images::Images;
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use widgets::*;
pub use widgets::setup;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    ChampSelect,
    Champions,
    Augments,
    Settings,
    History,
    Challenges,
    Changes,
    Lab,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChampSort {
    Tier,
    Name,
    Games,
}

struct ChampRow {
    cid: u32,
    name: String,
    key: String,
    rating: Rating,
}

struct AugRow {
    id: u32,
    name: String,
    key: String,
    rarity: usize,
    cats: Vec<String>,
    cat_labels: Vec<String>,
    icon: String,
    rating: Rating,
    desc: String,
}

pub struct App {
    cfg: Config,
    data: Arc<Data>,
    shared: SharedRef,
    tx: Sender<Msg>,
    images: Images,
    logo: Option<egui::TextureHandle>,
    bridge: Option<egui::TextureHandle>,
    tab: Tab,
    search: String,
    sort: ChampSort,
    selected: Option<u32>,
    round: Option<u32>,
    /// Champion page: show every augment instead of the top few per rarity.
    all_augs: bool,
    aug_search: String,
    starred: bool,
    change_group: usize,
    aug_rarity: [bool; 3],
    aug_cat: Option<String>,
    aug_selected: Option<u32>,
    meta_key: usize,
    champ_rows: Vec<ChampRow>,
    aug_rows: Vec<AugRow>,
    ratings: HashMap<u32, Arc<HashMap<u32, AugRating>>>,
    best_for_aug: HashMap<u32, Vec<(u32, Rating)>>,
    pending_open: Option<(String, String)>,
    /// The window starts hidden; first frame puts it where it was last time, then shows it.
    placed: bool,
    settings_status: String,
    history_records: Vec<crate::history::MatchRecord>,
    history_key: (String, u64),
    history_error: String,
    lab: lab::Lab,
    was_live:bool,
    report_id: Option<u64>,
    results: history::Results,
    practice: practice::Practice,
    goals: challenges::Goals,
    tracked_challenge: Option<u64>,
    preview_champ: Option<u32>,

    history_group: crate::history::Group,
    challenges: Option<crate::challenges::Snapshot>,
    challenges_key: (String, u64),
    /// One-per-champion challenges whose champion list is showing.
    challenges_open: std::collections::HashSet<u64>,
    challenges_search: String,
    challenges_show: challenges::ListShow,
}

impl App {
    pub fn new(cfg: Config, data: Arc<Data>, shared: SharedRef, tx: Sender<Msg>) -> App {
        App {
            cfg,
            data,
            shared,
            tx,
            images: Images::new(),
            logo: None,
            bridge: None,
            tab: Tab::ChampSelect,
            search: String::new(),
            sort: ChampSort::Tier,
            selected: None,
            round: None,
            all_augs: false,
            aug_search: String::new(),
            starred: false,
            change_group: 0,
            aug_rarity: [true; 3],
            aug_cat: None,
            aug_selected: None,
            meta_key: 0,
            champ_rows: vec![],
            aug_rows: vec![],
            ratings: HashMap::new(),
            best_for_aug: HashMap::new(),
            pending_open: None,
            placed: false,
            settings_status: String::new(),
            history_records: vec![],
            history_key: (String::new(), u64::MAX),
            history_error: String::new(),
            lab: Default::default(),
            was_live:false,
            report_id: None,
            results: Default::default(),
            practice: Default::default(),
            goals: Default::default(),
            tracked_challenge: None,
            preview_champ: None,

            history_group: crate::history::Group::Champion,
            challenges: None,
            challenges_key: (String::new(), u64::MAX),
            challenges_open: Default::default(),
            challenges_search: String::new(),
            challenges_show: Default::default(),
        }
    }

    /// Start on a tab / with a champion or augment selected (e.g. `--tab augments --select "Mad Scientist"`).
    pub fn open(&mut self, tab: Option<&str>, select: Option<&str>) {
        match tab {
            Some("history") => self.tab = Tab::History,
            Some("challenges") => self.tab = Tab::Challenges,
            Some("settings") => self.tab = Tab::Settings,
            _ => {}
        }
        self.pending_open = Some((tab.unwrap_or("").to_ascii_lowercase(), select.unwrap_or("").to_string()));
    }

    fn apply_open(&mut self, meta: &Meta) {
        let Some((tab, select)) = self.pending_open.take() else { return };
        match tab.as_str() {
            "settings" => self.tab = Tab::Settings,
            "lab" => self.tab = Tab::Lab,
            "history" => self.tab = Tab::History,
            "challenges" => self.tab = Tab::Challenges,
            "changes" => self.tab = Tab::Changes,
            "champions" => self.tab = Tab::Champions,
            "augments" => self.tab = Tab::Augments,
            "champselect" | "champ_select" => self.tab = Tab::ChampSelect,
            _ => {}
        }
        if select.is_empty() {
            return;
        }
        if let Some(cid) = meta.find_champ(&select) {
            self.selected = Some(cid);
        }
        let key = norm(&select);
        if let Some((id, _)) = meta.augs.iter().find(|(_, a)| norm(&a.name_en) == key) {
            self.aug_selected = id.parse().ok();
        }
    }

    fn refresh_tables(&mut self, meta: &Arc<Meta>) {
        let key = Arc::as_ptr(meta) as usize;
        if key == self.meta_key {
            return;
        }
        self.meta_key = key;
        self.ratings.clear();
        self.best_for_aug.clear();
        self.champ_rows = meta
            .champs
            .iter()
            .filter_map(|(id, c)| {
                Some(ChampRow {
                    cid: id.parse().ok()?,
                    name: c.name_en.clone(),
                    key: norm(&c.name_en),
                    rating: champion_rating(c, &self.cfg),
                })
            })
            .collect();
        self.aug_rows = meta
            .augs
            .iter()
            .filter_map(|(id, a)| {
                let id: u32 = id.parse().ok()?;
                Some(AugRow {
                    id,
                    name: a.name_en.clone(),
                    key: norm(&a.name_en),
                    rarity: RARITIES.iter().position(|r| r.0 == a.rarity).unwrap_or(2),
                    cats: a.cats.clone(),
                    cat_labels: a.cats.iter().filter(|c| *c != "new").map(|c| meta.cat_label(c)).collect(),
                    icon: meta.aug_icon(id).unwrap_or_default(),
                    rating: global_aug_rating(a, &self.cfg),
                    desc: clean_desc(&a.desc_en),
                })
            })
            .collect();
        self.aug_rows.sort_by(|a, b| b.rating.delta.total_cmp(&a.rating.delta));
    }

    fn ratings_for(&mut self, meta: &Meta, detail: &ChampDetail, cid: u32) -> Arc<HashMap<u32, AugRating>> {
        self.ratings.entry(cid).or_insert_with(|| Arc::new(champ_ratings(meta, detail, cid, &self.cfg))).clone()
    }

    fn tex(&mut self, ctx: &egui::Context, url: &str) -> Option<egui::TextureId> {
        self.images.get(ctx, url)
    }

    fn save_preferences(&mut self) {
        match self.cfg.save() {
            Ok(()) => {
                let _ = self.tx.send(Msg::Ui(UiCmd::ReloadSettings));
            }
            Err(e) => {
                self.settings_status = format!("Couldn't save preferences: {e}");
                self.lab.notice.clone_from(&self.settings_status);
            }
        }
    }

    // ------------------------------------------------------------------ champion rows

    /// A clickable row: icon, name, tier pill, win rate, optional extra on the right.
    fn champ_row(&mut self, ui: &mut Ui, meta: &Meta, cid: u32, h: f32, selected: bool, extra: Option<(String, Color32)>) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        if selected || resp.hovered() {
            row_background(ui,rect,selected);
        }
        let info = meta.champs.get(&cid.to_string()).cloned().unwrap_or_default();
        let rating = champion_rating(&info, &self.cfg);
        let size = h - 10.0;
        let icon_rect = Rect::from_min_size(pos2(rect.left() + 6.0, rect.center().y - size / 2.0), vec2(size, size));
        let tex = self.tex(ui.ctx(), &info.image);
        paint_icon(ui, icon_rect, tex, 6.0);
        let name_y = rect.center().y;
        let mut x = rect.right() - 8.0;
        if let Some((t, c)) = extra {
            let r = text_at(ui, pos2(x, rect.center().y), Align2::RIGHT_CENTER, &t, semi(13.0), c);
            x = r.left() - 12.0;
        }
        let r = text_at(ui, pos2(x, rect.center().y), Align2::RIGHT_CENTER, &pct(rating.wr), reg(13.0), DIM);
        let available = r.left() - icon_rect.right() - 59.;
        let name = elide(ui, &info.name_en, semi(14.5), available);
        text_at(ui, pos2(icon_rect.right()+10., name_y), Align2::LEFT_CENTER, &name, semi(14.5), TEXT);
        let pill_w = 30.0;
        tier_pill_at(ui, pos2(r.left() - 10.0 - pill_w, rect.center().y), rating.tier, 13.0);
        resp
    }

    // ------------------------------------------------------------------ champion detail

    fn champion_detail(&mut self, ui: &mut Ui, meta: &Arc<Meta>, cid: u32, import_ok: bool) {
        let Some(detail) = self.data.champ_cached(cid) else {
            let key = format!("champ{cid}");
            if let Some(err) = self.data.load_error(&key) {
                ui.label(RichText::new(format!("Couldn't load this champion: {err}")).color(BAD));
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Loading…").color(DIM));
                });
            }
            self.data.load_async(key, move |d| d.champ(cid).map(|_| ()), repaint);
            return;
        };
        let ratings = self.ratings_for(meta, &detail, cid);
        let info = meta.champs.get(&cid.to_string()).cloned().unwrap_or_default();
        let crating = champion_rating(&info, &self.cfg);

        let base = if info.wr > 0.0 { info.wr } else { 0.5 };

        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let tex = self.tex(ui.ctx(), &info.image);
                icon(ui, tex, 76.0, 10.0);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&info.name_en).font(heavy(28.0)));
                        ui.add_space(4.0);
                        let fav=self.cfg.favorites.contains(&cid);
                        if ui.small_button(if fav{"★"}else{"☆"}).on_hover_text("Favourite for Fun ranking").clicked(){
                            if fav{self.cfg.favorites.retain(|c|*c!=cid);}else{self.cfg.favorites.push(cid);}
                            self.save_preferences();
                        }
                        tier_pill(ui, crating.tier, 16.0);
                        ui.add_space(6.0);
                        ui.label(RichText::new(pct(info.wr)).font(bold(18.0)).color(wr_color(info.wr - 0.5)));
                        ui.label(
                            RichText::new(format!("win rate · {:.0}k games · Mayhem {}", info.g / 1000.0, meta.patch_prefix))
                                .font(reg(13.5))
                                .color(DIM),
                        );
                    });
                    ui.add_space(2.0);
                    self.balance_row(ui, cid);
                });
            });
        });

        ScrollArea::vertical().id_salt(("detail", cid)).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width() - 6.0);
            ui.collapsing("Pair ideas and saved combos",|ui|{
                ui.small("Two completed pairs in the same match count as a jackpot. The cards below have individual samples on this champion.");
                for plan in self.cfg.plans.clone().into_iter().filter(|p|p.champion==cid || p.champion==0 && (p.role.is_empty()||info.tags.contains(&p.role))){
                    if ui.button(format!("Edit {}",plan.name)).clicked(){
                        self.lab.plan=plan;
                        self.lab.page=0;
                        self.tab=Tab::Lab;
                    }
                }
                let mut compatible=0;
                for (a,b,kind) in crate::combos::catalog(meta){
                    if ![a,b].iter().all(|id|detail.pool.iter().any(|v|v.id==*id&&v.g>=self.cfg.min_sample as f64)){continue;}
                    compatible+=1;
                    let label=format!("{} + {}",crate::combos::name(meta,a),crate::combos::name(meta,b));
                    if ui.small_button(label).on_hover_text(format!("{kind} · Try in Lab")).clicked(){
                        self.lab.plan=crate::config::Plan{name:format!("{} · {kind}",info.name_en),champion:cid,augments:vec![a,b],..Default::default()};
                        self.lab.page=0;
                        self.tab=Tab::Lab;
                    }
                }
                if compatible==0{ui.small("No pairs meet the sample filter.");}
            });
            self.builds(ui, meta, &detail, cid, base, import_ok);
            self.augments(ui, meta, &detail, &ratings);

            // ---- boots / spells / items
            section(ui, "BOOTS · SPELLS · STRONGEST ITEMS");
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    for b in detail.boots.top.iter().take(3) {
                        if let Some(it) = b.items.first() {
                            self.item_icon(ui, meta, it.id, 38.0, Some((b.wr, b.pick)), base);
                        }
                    }
                    ui.add_space(18.0);
                    for s in detail.spells.top.iter().take(2) {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                for it in &s.items {
                                    let tex = self.tex(ui.ctx(), &it.icon);
                                    icon(ui, tex, 30.0, 5.0).on_hover_text(&it.name_en);
                                }
                            });
                            ui.label(RichText::new(pct(s.wr)).font(semi(11.5)).color(wr_color(s.wr - base)));
                        });
                        ui.add_space(8.0);
                    }
                    ui.add_space(18.0);
                    for s in detail.single_items.top.iter().take(8) {
                        if let Some(it) = s.items.first() {
                            self.item_icon(ui, meta, it.id, 38.0, Some((s.wr, s.pick)), base);
                        }
                    }
                });
            });
            let traps: Vec<_> = detail.single_items.popular_bad.iter().filter_map(|c| Some((c.items.first()?.id, c))).take(6).collect();
            if !traps.is_empty() {
                section(ui, "POPULAR BUT BELOW AVERAGE");
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        for (id, c) in &traps {
                            self.item_icon(ui, meta, *id, 38.0, Some((c.wr, c.pick)), base);
                            ui.label(RichText::new(format!("{}\n{:.0}% buy it", meta.item_name(*id), c.pick * 100.)).font(reg(12.)).color(DIM));
                            ui.add_space(10.);
                        }
                    });
                    ui.small("Games with these items win less than this champion's average. Some of that is players buying them when already behind.");
                });
            }
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                let slug = norm(&info.alias);
                ui.hyperlink_to("Data: AramMeta", format!("https://arammeta.com/en/champions/{slug}/?ref=mayhem-companion"));
                ui.label(RichText::new("·").color(FAINT));
                let kit = if info.alias == "MonkeyKing" { "wukong".into() } else { slug };
                ui.hyperlink_to("High-bracket stats on ARAMKit", format!("https://aramkit.com/en-US/champions/{kit}?dataset=high"))
                    .on_hover_text("Opens your browser. ARAMKit only publishes its high-bracket numbers on its own site.");
            });
            ui.add_space(16.0);
        });
    }

    /// ARAM / Mayhem balance as chips: green = buff, red = nerf. Hover for the breakdown.
    fn balance_row(&mut self, ui: &mut Ui, cid: u32) {
        let Some(all) = self.data.balance_cached() else {
            if let Some(e) = self.data.load_error("balance") {
                ui.label(RichText::new(format!("Balance changes unavailable: {e}")).font(reg(12.0)).color(FAINT));
            }
            self.data.load_async("balance".into(), |d| d.balance().map(|_| ()), repaint);
            return;
        };
        let b = all.get(&cid).cloned().unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let live: Vec<_> = b.mods.iter().filter(|m| m.value.abs() > 1e-6).collect();
            if live.is_empty() && b.notes.is_empty() {
                ui.label(RichText::new("No ARAM balance changes").font(reg(12.5)).color(FAINT));
            }
            for m in &live {
                let (fg, bg, arrow) = if m.is_buff() {
                    (GOOD, Color32::from_rgb(0x15, 0x33, 0x22), "▲")
                } else {
                    (BAD, Color32::from_rgb(0x3a, 0x1a, 0x1c), "▼")
                };
                let resp = chip(ui, &format!("{arrow} {} {}", m.stat.label(), m.value_text()), fg, bg);
                let src = match (m.aram, m.mayhem) {
                    (Some(_), Some(_)) => "Mayhem override (replaces the ARAM value)",
                    (None, Some(_)) => "Mayhem only",
                    _ => "ARAM balance (applies in Mayhem too)",
                };
                resp.on_hover_text(format!("{src}\nSource: League of Legends Wiki (CC BY-SA 3.0)"));
            }
            // ARAM changes Mayhem removes
            let removed: Vec<String> = b
                .mods
                .iter()
                .filter(|m| m.value.abs() <= 1e-6)
                .filter_map(|m| m.aram.map(|a| format!("{} {}", m.stat.label(), crate::balance::Modifier { value: a, ..m.clone() }.value_text())))
                .collect();
            if !removed.is_empty() {
                chip(ui, "ARAM changes removed", DIM, CARD_HI)
                    .on_hover_text(format!("Mayhem sets these back to normal: {}", removed.join(", ")));
            }
            if !b.notes.is_empty() {
                let notes = b.notes.clone();
                chip(ui, &format!("✦ {} Mayhem ability changes", notes.len()), ACCENT, CARD_HI).on_hover_ui(|ui| {
                    ui.set_max_width(420.0);
                    ui.label(RichText::new("Mayhem changes").font(bold(14.0)));
                    for n in &notes {
                        ui.label(RichText::new(format!("• {n}")).font(reg(13.0)));
                    }
                });
            }
        });
    }

    /// One card per build style (the same pages the import creates), win rates coloured
    /// against the champion's average.
    fn builds(&mut self, ui: &mut Ui, meta: &Meta, detail: &ChampDetail, cid: u32, base: f64, import_ok: bool) {
        let mut remove = None;
        for (index, (_, ids)) in self.cfg.saved_builds.iter().enumerate().filter(|(_, b)| b.0 == cid) {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Saved");
                ui.label(ids.iter().map(|id| meta.item_name(*id)).collect::<Vec<_>>().join(" · "));
                if ui.small_button("Remove").clicked() {
                    remove = Some(index);
                }
            });
        }
        if let Some(i) = remove {
            self.cfg.saved_builds.remove(i);
            self.save_preferences();
        }
        let groups = &detail.clusters.groups;
        let mut styles: Vec<(String, Vec<usize>)> = vec![];
        for (i, g) in groups.iter().enumerate() {
            let name = if g.name_en.is_empty() { "Build".to_string() } else { g.name_en.clone() };
            match styles.iter_mut().find(|(n, _)| *n == name) {
                Some((_, v)) => v.push(i),
                None => styles.push((name, vec![i])),
            }
        }
        styles.truncate(4);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            section(ui, "BUILDS");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (d, label) in [(-0.03, "worse"), (0.0, "average"), (0.03, "better")] {
                    ui.label(RichText::new(label).font(semi(12.0)).color(wr_color(d)));
                }
                ui.label(RichText::new(format!("win rate vs this champion's {}:", pct(base))).font(reg(12.0)).color(FAINT));
            });
        });
        if styles.is_empty() {
            ui.label(RichText::new("No build data yet this patch").color(DIM));
            return;
        }
        let best = styles
            .iter()
            .enumerate()
            .filter(|(_, (_, v))| groups[v[0]].g >= 1000.0)
            .max_by(|a, b| groups[a.1 .1[0]].wr.total_cmp(&groups[b.1 .1[0]].wr))
            .map(|(i, _)| i);
        let popular = styles
            .iter()
            .enumerate()
            .max_by(|a, b| {
                let p = |v: &Vec<usize>| v.iter().map(|i| groups[*i].pick).sum::<f64>();
                p(&a.1 .1).total_cmp(&p(&b.1 .1))
            })
            .map(|(i, _)| i);
        for (si, (name, idx)) in styles.iter().enumerate() {
            let main = &groups[idx[0]];
            let share: f64 = idx.iter().map(|i| groups[*i].pick).sum();
            let games: f64 = idx.iter().map(|i| groups[*i].g).sum();
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(name).font(bold(16.0)));
                    if best == Some(si) && styles.len() > 1 {
                        chip(ui, "HIGHEST WIN RATE", GOOD, Color32::from_rgb(0x15, 0x33, 0x22));
                    }
                    if popular == Some(si) && styles.len() > 1 {
                        chip(ui, "MOST PLAYED", ACCENT, CARD_HI);
                    }
                    if import_ok {
                        let b = egui::Button::new(RichText::new("Import to client").font(semi(13.0)))
                            .fill(CARD_HI);
                        let resp = ui.add(b);
                        if resp.clicked() {
                            let _ = self.tx.send(Msg::Ui(UiCmd::ImportBuild { champ: cid, cluster: idx[0] }));
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new(pct(main.wr)).font(bold(24.0)).color(wr_color(main.wr - base)));
                    let (d, _) = delta_text(main.wr - base);
                    ui.label(RichText::new(format!("{d} vs avg")).font(semi(13.0)).color(wr_color(main.wr - base)));
                    ui.label(
                        RichText::new(format!("·  {:.1}k games  ·  {:.0}% of players", games / 1000.0, share * 100.0))
                            .font(reg(13.0))
                            .color(DIM),
                    );
                });
                ui.add_space(4.0);
                let compact = ui.available_width() < 725.;
                let options = |app:&mut Self, ui:&mut Ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("NEXT ITEM OPTIONS").font(bold(11.0)).color(FAINT));
                        ui.horizontal(|ui| {
                            for it in main.options.iter().take(6) {
                                app.item_icon(ui, meta, it.id, 34.0, Some((it.wr, it.pick)), base);
                            }
                        });
                    });
                };
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("CORE").font(bold(11.0)).color(FAINT));
                        ui.horizontal(|ui| {
                            for it in &main.core {
                                self.item_icon(ui, meta, it.id, 46.0, None, base);
                            }
                        });
                    });
                    let rest: Vec<u32> =
                        main.completion.iter().map(|i| i.id).filter(|id| !main.core.iter().any(|c| c.id == *id)).collect();
                    if !rest.is_empty() {
                        ui.label(RichText::new("→").font(bold(20.0)).color(FAINT));
                        ui.vertical(|ui| {
                            ui.label(RichText::new("FULL BUILD").font(bold(11.0)).color(FAINT));
                            ui.horizontal(|ui| {
                                for id in rest {
                                    self.item_icon(ui, meta, id, 38.0, None, base);
                                }
                            });
                        });
                    }
                    if !compact && !main.options.is_empty() {
                        ui.add_space(14.);
                        options(self, ui);
                    }
                });
                if compact && !main.options.is_empty() { options(self, ui); }
                // other core pairs of the same style
                for vi in idx.iter().skip(1) {
                    let v = &groups[*vi];
                    ui.add_space(2.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Variant").font(semi(12.0)).color(FAINT));
                        ui.spacing_mut().item_spacing.x = 3.0;
                        for it in &v.core {
                            let tex = self.tex(ui.ctx(), &meta.item_icon(it.id));
                            icon(ui, tex, 26.0, 4.0).on_hover_text(meta.item_name(it.id));
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new(pct(v.wr)).font(bold(14.0)).color(wr_color(v.wr - base)));
                        ui.label(RichText::new(format!("{:.1}k games", v.g / 1000.0)).font(reg(12.0)).color(DIM));
                    });
                }
            });
            ui.add_space(6.0);
        }
    }

    /// The best few augments per rarity; everything else one click away.
    fn augments(&mut self, ui: &mut Ui, meta: &Meta, detail: &ChampDetail, ratings: &HashMap<u32, AugRating>) {
        ui.horizontal(|ui| {
            section(ui, "AUGMENTS");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (r, label) in [(Some(4), "4th"), (Some(3), "3rd"), (Some(2), "2nd"), (Some(1), "1st"), (None, "All picks")].iter() {
                    let on = self.round == *r;
                    let b = egui::Button::new(RichText::new(*label).font(semi(12.5)).color(if on { TEXT } else { DIM }))
                        .fill(if on { CARD_HI } else { CARD })
                        .rounding(Rounding::same(5.0));
                    if ui.add(b).clicked() {
                        self.round = *r;
                    }
                }
                ui.label(RichText::new("Round").font(reg(12.5)).color(FAINT));
            });
        });
        let round = self.round;
        let cols: Vec<(usize, Vec<(u32, Rating)>)> = RARITIES
            .iter()
            .enumerate()
            .map(|(i, (key, ..))| {
                let mut list: Vec<(u32, Rating)> = detail
                    .top
                    .get(*key)
                    .map(|l| l.iter().filter_map(|a| ratings.get(&a.id).map(|r| (a.id, r.at_round(round).0))).collect())
                    .unwrap_or_default();
                list.retain(|(_,r)|r.games>=self.cfg.min_sample as f64);
                list.sort_by(|a, b| b.1.delta.total_cmp(&a.1.delta));
                (i, list)
            })
            .collect();
        let total: usize = cols.iter().map(|(_, l)| l.len()).sum();
        let all = self.all_augs;
        ui.columns(3, |uis| {
            for (i, list) in &cols {
                let ui = &mut uis[*i];
                let (_, title, color) = RARITIES[*i];
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(title.to_uppercase()).font(bold(12.5)).color(rgb(color)));
                        ui.label(RichText::new(format!("{}", list.len())).font(reg(12.0)).color(FAINT));
                    });
                    ui.add_space(4.0);
                    let n = if all { list.len() } else { 4 };
                    for (id, r) in list.iter().take(n) {
                        self.aug_line(ui, meta, *id, *r);
                    }
                    if !all && list.len() > 8 {
                        ui.add_space(4.0);
                        ui.label(RichText::new("AVOID").font(bold(11.0)).color(BAD.linear_multiply(0.8)));
                        for (id, r) in list.iter().rev().take(2) {
                            self.aug_line(ui, meta, *id, *r);
                        }
                    }
                });
            }
        });
        ui.add_space(4.0);
        ui.vertical_centered(|ui| {
            let label = if all { "Show top picks only  ▴".to_string() } else { format!("Show all {total} augments  ▾") };
            let b = egui::Button::new(RichText::new(label).font(semi(13.0)).color(ACCENT)).fill(CARD).rounding(Rounding::same(6.0));
            if ui.add(b).clicked() {
                self.all_augs = !self.all_augs;
            }
        });
    }

    fn aug_line(&mut self, ui: &mut Ui, meta: &Meta, id: u32, r: Rating) {
        let Some(info) = meta.augs.get(&id.to_string()) else { return };
        let h = 30.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        if resp.hovered() {
            ui.painter().rect_filled(rect.expand(2.0), Rounding::same(5.0), CARD_HI);
        }
        let icon_rect = Rect::from_min_size(pos2(rect.left(), rect.center().y - 12.0), vec2(24.0, 24.0));
        let url = meta.aug_icon(id).unwrap_or_default();
        let tex = self.tex(ui.ctx(), &url);
        paint_icon(ui, icon_rect, tex, 4.0);
        let wr = text_at(ui, pos2(rect.right(), rect.center().y), Align2::RIGHT_CENTER, &pct(r.wr), semi(12.5), wr_color(r.delta));
        let pill = tier_pill_at(ui, pos2(wr.left() - 40.0, rect.center().y), r.tier, 12.5);
        let _ = pill;
        let max_name = (wr.left() - 46.0) - (icon_rect.right() + 8.0);
        let name = elide(ui, &info.name_en, semi(13.5), max_name);
        text_at(ui, pos2(icon_rect.right() + 8.0, rect.center().y), Align2::LEFT_CENTER, &name, semi(13.5), TEXT);
        resp.on_hover_ui(|ui| {
            ui.set_max_width(320.0);
            ui.label(RichText::new(&info.name_en).font(bold(15.0)));
            let cats: Vec<String> = info.cats.iter().filter(|c| *c != "new").map(|c| meta.cat_label(c)).collect();
            if !cats.is_empty() {
                ui.label(RichText::new(cats.join(" · ")).font(semi(12.0)).color(ACCENT));
            }
            ui.label(clean_desc(&info.desc_en));
            ui.label(RichText::new(format!("{} adjusted WR over {:.0} games", pct(r.wr), r.games)).font(reg(12.0)).color(DIM));
        });
    }

    fn item_icon(&mut self, ui: &mut Ui, meta: &Meta, id: u32, size: f32, stats: Option<(f64, f64)>, base: f64) {
        let url = meta.item_icon(id);
        let tex = self.tex(ui.ctx(), &url);
        let name = meta.item_name(id);
        ui.vertical(|ui| {
            ui.set_width(size + 6.0);
            let resp = icon(ui, tex, size, 6.0);
            resp.on_hover_ui(|ui| {
                ui.label(RichText::new(&name).font(bold(14.0)));
                if let Some((wr, pick)) = stats {
                    let (d, _) = delta_text(wr - base);
                    ui.label(RichText::new(format!("{} WR ({d} vs avg) · {:.0}% pick", pct(wr), pick * 100.0)).color(DIM));
                }
            });
            if let Some((wr, _)) = stats {
                ui.label(RichText::new(pct(wr)).font(semi(11.5)).color(wr_color(wr - base)));
            }
        });
    }

    // ------------------------------------------------------------------ tabs

    fn tab_champ_select(&mut self, ctx: &egui::Context, meta: &Arc<Meta>) {
        let (cs, game, cards, status, last, demo) = {
            let s = self.shared.read().unwrap();
            (s.champ_select.clone(), s.game.clone(), s.cards.clone(), s.status.clone(), s.last_champ, s.demo)
        };
        if cs.is_none() && game.is_none() {
            self.dashboard(ctx, meta, last);
            return;
        }
        let focus = cs.as_ref().map(|c| c.my_champ).filter(|c| *c > 0).or(game.as_ref().and_then(|g| g.champ)).or(last);
        self.preview_champ=None;
        egui::SidePanel::left("cs_left")
            .exact_width(if cs.is_some(){360.}else{340.})
            .resizable(false)
            .frame(egui::Frame::none().fill(PANEL).inner_margin(Margin::same(16.0)).stroke(Stroke::new(1.0_f32, BORDER)))
            .show(ctx, |ui| {
                ScrollArea::vertical().id_salt("cs_side").auto_shrink([false, false]).show(ui, |ui| {
                    if let Some(cs) = &cs {
                        self.champ_select_side(ui, meta, cs);
                    }
                    if let Some(g) = &game {
                        if cs.is_none() || demo {
                            self.in_game_side(ui, meta, g, &cards);
                        }
                    }
                    if !status.is_empty() {
                        ui.add_space(14.0);
                        ui.label(RichText::new(&status).font(reg(12.5)).color(DIM));
                    }
                });
            });
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG).inner_margin(Margin::same(20.0))).show(ctx, |ui| {
            match focus {
                Some(cid) => {
                    if cs.is_some(){self.pick_board(ui,meta,self.preview_champ.unwrap_or(cid));}
                    let import_ok = cs.as_ref().map(|c| c.my_champ == cid).unwrap_or(false) && !demo;
                    self.champion_detail(ui, meta, cid, import_ok)
                }
                None => {
                    ui.centered_and_justified(|ui| {
                        ui.label(RichText::new("Pick a champion in the Champions tab to browse its builds").color(FAINT));
                    });
                }
            }
        });
    }

    fn champ_select_side(&mut self, ui: &mut Ui, meta: &Arc<Meta>, cs: &ChampSelectState) {
        self.load_history(false);
        let mut records = HashMap::<u32, crate::history::Summary>::new();
        for game in &self.history_records {
            records.entry(game.champion).or_default().add(game);
        }
        self.load_challenges();
        let challenges=self.challenges.clone();
        let tracked=self.tracked_challenge.filter(|_|self.cfg.show_champion_challenges);
        let levels = self.shared.read().unwrap().mastery.clone();
        if self.cfg.bench_mode.is_empty() {
            self.cfg.bench_mode=if self.cfg.personal_bench {"Balanced"} else {"Team"}.into();
        }
        let recommend = |cid, cfg: &Config| {
            let mut r = match crate::insights::recommend(meta,cfg,cid,&cs.teammates){
                Some(r)=>r,
                None if cfg.bench_mode=="Challenges"=>crate::insights::Recommendation::default(),
                None=>return None,
            };
            let record = records.get(&cid).copied().unwrap_or_default();
            let mut personal=crate::insights::Recommendation::default();
            crate::insights::personalize(&mut personal,record,meta.champs.get(&cid.to_string()).map(|c|c.wr).unwrap_or(0.5),levels.get(&cid).copied());
            let missing=challenges.as_ref().map(|s|challenges::available(s,cid,tracked)).unwrap_or(0);
            let fav=cfg.favorites.contains(&cid);
            let presets=cfg.plans.iter().filter(|p|p.champion==cid || (p.champion==0 && meta.champs.get(&cid.to_string()).is_some_and(|c|c.tags.contains(&p.role)))).count();
            r.score=match cfg.bench_mode.as_str(){
                "Meta"=>r.base,
                "Team"=>r.score,
                "Personal"=>personal.score,
                "Challenges"=>missing as f64,
                "Fun"=>(if fav{5.}else{0.}) + presets.min(4) as f64,
                _=>cfg.bench_weights[0]*r.base+cfg.bench_weights[1]*(r.synergy+r.composition)+cfg.bench_weights[2]*personal.score,
            };
            r.reasons.extend(personal.reasons);
            if fav { r.reasons.push("Favourite champion".into()); }
            if presets>0 { r.reasons.push(format!("Matching presets   {presets}")); }
            Some(r)
        };
        // A swap keeps the same five champions, so only your own record and mastery change.
        let comfort = |cid: u32| {
            let mut p = crate::insights::Recommendation::default();
            let global = meta.champs.get(&cid.to_string()).map(|c| c.wr).unwrap_or(0.5);
            crate::insights::personalize(&mut p, records.get(&cid).copied().unwrap_or_default(), global, levels.get(&cid).copied());
            p
        };
        let gain = |cid: u32| comfort(cid).score - comfort(cs.my_champ).score;
        for t in cs.trades.iter().filter(|t| t.state == "RECEIVED") {
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Swap offered").font(bold(12.)).color(PINK));
                ui.label(RichText::new(format!("Their {} for your {}", meta.champ_name(t.champ), meta.champ_name(cs.my_champ))).font(semi(14.5)));
                let g = gain(t.champ);
                let (text, color) = match g {
                    g if g >= 0.05 => (format!("{g:+.1} for you, from your record and mastery"), GOOD),
                    g if g <= -0.05 => (format!("{g:+.1} for you, from your record and mastery"), BAD),
                    _ => ("About even, from your record and mastery".into(), DIM),
                };
                ui.label(RichText::new(text).font(reg(12.5)).color(color));
                ui.small(comfort(t.champ).reasons.join("  ·  "));
                ui.horizontal(|ui| {
                    for (act, label) in [(TradeAct::Accept, "Accept"), (TradeAct::Decline, "Decline")] {
                        if ui.button(label).clicked() {
                            let _ = self.tx.send(Msg::Ui(UiCmd::Trade { id: t.id, act }));
                        }
                    }
                });
            });
            ui.add_space(8.);
        }
        ui.horizontal(|ui|{
            ui.label(RichText::new("Your pick").font(bold(19.)));
            if let Some(n)=cs.rerolls{
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                    let b=egui::Button::new(RichText::new(format!("⟳  Reroll  ({n} left)")).font(semi(13.5)));
                    if ui.add_enabled(n>0,b).clicked(){let _=self.tx.send(Msg::Ui(UiCmd::Reroll));}
                });
            }
        });
        ui.add_space(4.0);
        if cs.my_champ > 0 {
            let reasons=recommend(cs.my_champ,&self.cfg).map(|r|r.reasons.join("\n")).unwrap_or_default();
            self.picker_row(ui,meta,cs.my_champ,true,None,&reasons);
        }
        if cs.bench_enabled && !cs.bench.is_empty() {
            ui.add_space(10.);
            let before=self.cfg.bench_mode.clone();
            ui.horizontal(|ui|{
                ui.label(RichText::new(format!("Bench   {}",cs.bench.len())).font(bold(18.)).color(ACCENT));
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                    egui::ComboBox::from_id_salt("bench-mode").width(135.).selected_text(&before).show_ui(ui,|ui|{
                        for mode in ["Balanced","Meta","Team","Personal","Challenges","Fun"]{
                            ui.selectable_value(&mut self.cfg.bench_mode,mode.into(),mode);
                        }
                    });
                });
            });
            if before!=self.cfg.bench_mode{self.save_preferences();}
            ui.small(match self.cfg.bench_mode.as_str(){
                "Meta"=>"Global champion strength",
                "Team"=>"Strength, teammate pairings and roles",
                "Personal"=>"Your results and mastery",
                "Challenges" if tracked.is_some()=>"Prioritising the selected goal",
                "Challenges"=>"Unfinished champion goals",
                "Fun"=>"Favourite champions and saved presets",
                _=>"Team fit plus your results and mastery",
            });
            if self.cfg.bench_mode=="Balanced" {
                let old=self.cfg.bench_weights;
                ui.collapsing("Ranking weights",|ui|{
                    for (i,k) in ["Meta","Team","Personal"].iter().enumerate(){
                        ui.add(egui::Slider::new(&mut self.cfg.bench_weights[i],0.0..=2.0).text(*k).suffix("×"));
                    }
                    if ui.small_button("Reset weights").clicked(){self.cfg.bench_weights=[1.;3];}
                });
                if old!=self.cfg.bench_weights{self.save_preferences();}
            }
            let mine = recommend(cs.my_champ,&self.cfg);
            let mut bench: Vec<_> = cs.bench.iter().map(|cid| (*cid, recommend(*cid, &self.cfg))).collect();
            bench.sort_by(|a,b| b.1.as_ref().map(|r|r.score).unwrap_or(f64::NEG_INFINITY).total_cmp(&a.1.as_ref().map(|r|r.score).unwrap_or(f64::NEG_INFINITY)).then(a.0.cmp(&b.0)));
            for (index,(cid,recommendation)) in bench.into_iter().enumerate() {
                let extra=match (recommendation.as_ref(),mine.as_ref()) {
                    (Some(r),Some(m)) => {let delta=r.score-m.score;Some((format!("{delta:+.1} fit"),if delta>=0.0 {GOOD} else {BAD}))},
                    _ => None,
                };
                let extra=if self.cfg.bench_mode=="Challenges"&&self.cfg.show_champion_challenges{None}else{extra};
                let explanation=recommendation.as_ref().map(|r|format!("Bench score {:.1}   ·   Strength {:+.1}   ·   Pairings {:+.1}   ·   Roles {:+.1}\n{}",r.score,r.base,r.synergy,r.composition,r.reasons.join("\n")))
                    .unwrap_or_else(||"No current statistics for this champion.".into());
                if self.picker_row(ui,meta,cid,false,extra,&explanation).clicked(){
                    let _=self.tx.send(Msg::Ui(UiCmd::SwapBench(cid)));
                }
                if index==0 && recommendation.as_ref().zip(mine.as_ref()).is_some_and(|(r,m)|r.score>m.score) {
                    ui.label(RichText::new("Highest ranked alternative").font(reg(11.5)).color(GOOD));
                }
            }
            ui.label(RichText::new("Hover to preview goals and team fit. Click a bench champion to swap.").font(reg(11.5)).color(FAINT));
        }
        if !cs.teammates.is_empty() {
            ui.add_space(14.0);
            ui.label(RichText::new("Your team").font(bold(18.)).color(ACCENT));
            ui.add_space(2.0);
            for cid in cs.teammates.clone() {
                let swap = cs.trades.iter().find(|t| t.champ == cid && matches!(t.state.as_str(), "AVAILABLE" | "SENT"));
                let open = ui.horizontal(|ui| {
                    let room = ui.available_width() - if swap.is_some() { 78. } else { 0. };
                    let row = ui.allocate_ui(vec2(room, 42.), |ui| self.champ_row(ui, meta, cid, 42.0, self.selected == Some(cid), None)).inner;
                    if let Some(t) = swap {
                        let (act, label) = if t.state == "SENT" { (TradeAct::Cancel, "Cancel") } else { (TradeAct::Request, "Swap") };
                        let hint = format!("Ask for this champion · {:+.1} for you, from your record and mastery", gain(cid));
                        if ui.button(label).on_hover_text(if act == TradeAct::Cancel { "Withdraw your swap request" } else { &hint }).clicked() {
                            let _ = self.tx.send(Msg::Ui(UiCmd::Trade { id: t.id, act }));
                        }
                    }
                    row.clicked()
                });
                if open.inner {
                    self.selected = Some(cid);
                    self.tab = Tab::Champions;
                }
            }
        }
    }

    fn in_game_side(&mut self, ui: &mut Ui, meta: &Arc<Meta>, g: &GameState, cards: &[Badge]) {
        ui.add_space(10.0);
        self.load_history(false);
        ui.heading("In game");
        ui.small(format!("Session   {}",crate::collection::record(crate::collection::session(&self.history_records,crate::collection::now_ms()))));
        ui.add_space(4.0);
        if let Some(cid) = g.champ {
            self.champ_row(ui, meta, cid, 50.0, true, Some((format!("Lv {}", g.level), DIM)));
        }
        if !cards.is_empty() {
            ui.add_space(10.0);
            ui.label(RichText::new("OFFERED NOW").font(bold(12.0)).color(DIM));
            for b in cards {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let url = meta.aug_icon(b.aug_id).unwrap_or_default();
                        let tex = self.tex(ui.ctx(), &url);
                        icon(ui, tex, 30.0, 5.0);
                        ui.label(RichText::new(&b.name).font(semi(14.0)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if b.wr.is_finite() {
                                ui.label(RichText::new(pct(b.wr)).color(DIM));
                            } else if crate::advisor::shard(b.aug_id).is_some() {
                                ui.label("Stat fit");
                            }
                            tier_pill(ui, b.tier, 13.0);
                            if let Some((r, of)) = b.rank {
                                let c = match rank_band(r, of) {
                                    1 => GOOD,
                                    -1 => BAD,
                                    _ => DIM,
                                };
                                ui.label(RichText::new(format!("{} / {of}", ordinal(r))).font(bold(11.5)).color(c));
                            }
                        });
                    });
                    if let Some(v) = &b.verdict {
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, v.call.label(), BG, rgb(v.call.rgb()));
                            ui.colored_label(DIM, &v.why);
                        });
                        ui.colored_label(FAINT, ["", "Low confidence", "Fair confidence", "High confidence"][v.sure.min(3) as usize]);
                    }
                    if !b.note.is_empty() {
                        ui.label(&b.note);
                    }
                    if let Some((fit, cats)) = &b.fit {
                        let (t, c) = match fit {
                            Fit::Fits => ("✓ fits build", GOOD),
                            Fit::Off => ("✗ off-build", WARN),
                            Fit::Any => ("• any build", DIM),
                        };
                        ui.label(RichText::new(format!("{t} · {}", cats.join(" / "))).font(semi(12.0)).color(c));
                    }
                });
                ui.add_space(4.0);
            }
        }
        ui.add_space(6.0);
        ui.label(RichText::new(format!("Next augment: pick {}", g.round)).font(semi(13.5)));
        let health=self.shared.read().unwrap().scan_health.clone();
        ui.colored_label(ACCENT,&health.summary);
        if ui.button(format!("Rescan cards · {}",self.cfg.rescan_hotkey)).clicked(){let _=self.tx.send(Msg::Ui(UiCmd::Rescan));}
        if !health.offers.is_empty() {
            self.correct_picks(ui, meta, &health);
        }
        let build = if g.build.is_empty() { "unknown".to_string() } else { g.build.join(" + ") };
        ui.label(RichText::new(format!("Build{}: {build}", if g.build_expected { " (expected)" } else { "" })).font(reg(13.0)).color(DIM));
        for (title, value) in &g.advice {
            ui.add_space(4.);
            ui.label(RichText::new(title).font(bold(12.)).color(ACCENT));
            ui.label(value);
        }
        ui.collapsing("Save a visible build", |ui| {
            for entry in &g.builds {
                let (cid, ids) = entry;
                let saved = self.cfg.saved_builds.contains(entry);
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(!saved, egui::Button::new(if saved { "Saved" } else { "Save" })).clicked() {
                        self.cfg.saved_builds.push(entry.clone());
                        self.save_preferences();
                    }
                    ui.strong(meta.champ_name(*cid));
                    ui.label(ids.iter().map(|id| meta.item_name(*id)).collect::<Vec<_>>().join(" · "));
                });
            }
        });
    }

    /// Each closed offer with its cards: click the one you really took.
    fn correct_picks(&mut self, ui: &mut Ui, meta: &Meta, health: &ScanHealth) {
        let unsure = health.offers.iter().filter(|o| o.picked.is_none()).count();
        let title = if unsure > 0 { format!("Your picks · {unsure} to confirm") } else { "Your picks".into() };
        egui::CollapsingHeader::new(title).id_salt("picks").default_open(true).show(ui, |ui| {
            for (index, offer) in health.offers.iter().enumerate() {
                let send = |id| {
                    let _ = self.tx.send(Msg::Ui(UiCmd::Correct { start: health.start, index, id }));
                };
                let round = if offer.round == 0 { "Bonus".into() } else { format!("Round {}", offer.round) };
                ui.label(RichText::new(round).font(semi(12.5)).color(if offer.picked.is_none() { WARN } else { DIM }));
                ui.horizontal_wrapped(|ui| {
                    for (id, _) in &offer.choices {
                        if ui.add(egui::Button::new(crate::combos::name(meta, *id)).selected(offer.picked == Some(*id))).clicked() {
                            send(*id);
                        }
                    }
                    if let Some(id) = offer.picked.filter(|id| !offer.choices.iter().any(|c| c.0 == *id)) {
                        let _ = ui.add(egui::Button::new(crate::combos::name(meta, id)).selected(true));
                    }
                    ui.menu_button("Other", |ui| {
                        ui.text_edit_singleline(&mut self.lab.correction);
                        let q = norm(&self.lab.correction);
                        ScrollArea::vertical().max_height(260.).show(ui, |ui| {
                            for row in self.aug_rows.iter().filter(|r| r.key.contains(&q)) {
                                if ui.button(&row.name).clicked() {
                                    send(row.id);
                                    ui.close_menu();
                                }
                            }
                        });
                    });
                });
            }
        });
    }

    fn sample_filter(&mut self,ui:&mut Ui){
        let old=self.cfg.min_sample;
        egui::ComboBox::from_id_salt("minimum-games").width(112.).selected_text(if old==0{"All samples".into()}else{format!("{old}+ games")}).show_ui(ui,|ui|{
            for n in [0,100,200,500,1000,5000]{
                ui.selectable_value(&mut self.cfg.min_sample,n,if n==0{"All samples".into()}else{format!("{n}+ games")});
            }
        });
        if old!=self.cfg.min_sample {self.save_preferences();}
    }

    fn tab_champions(&mut self, ctx: &egui::Context, meta: &Arc<Meta>) {
        egui::SidePanel::left("champ_list")
            .exact_width(330.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(PANEL).inner_margin(Margin::same(14.0)).stroke(Stroke::new(1.0_f32, BORDER)))
            .show(ctx, |ui| {
                ui.heading("Champions");
                self.sample_filter(ui);
                ui.add_space(5.);
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search champions").desired_width(f32::INFINITY));
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Sort").font(reg(12.5)).color(FAINT));
                    for (s, l) in [(ChampSort::Tier, "Tier"), (ChampSort::Name, "Name"), (ChampSort::Games, "Popularity")] {
                        if ui.selectable_label(self.sort == s, RichText::new(l).font(semi(12.5))).clicked() {
                            self.sort = s;
                        }
                    }
                });
                ui.add_space(4.0);
                let q = norm(&self.search);
                let mut rows: Vec<(u32, Rating, String)> = self
                    .champ_rows
                    .iter()
                    .filter(|r| r.rating.games >= self.cfg.min_sample as f64 && (q.is_empty() || r.key.contains(&q)))
                    .map(|r| (r.cid, r.rating, r.name.clone()))
                    .collect();
                match self.sort {
                    ChampSort::Tier => rows.sort_by(|a, b| b.1.delta.total_cmp(&a.1.delta)),
                    ChampSort::Name => rows.sort_by(|a, b| a.2.cmp(&b.2)),
                    ChampSort::Games => rows.sort_by(|a, b| b.1.games.total_cmp(&a.1.games)),
                }
                if self.selected.is_none() {
                    self.selected = rows.first().map(|r| r.0);
                }
                if rows.is_empty(){ui.colored_label(DIM, "No matching champions.");}
                let row_h = 50.0;
                ScrollArea::vertical().id_salt("champ_rows").auto_shrink([false, false]).show_rows(ui, row_h, rows.len(), |ui, range| {
                    for (cid, ..) in &rows[range] {
                        let sel = self.selected == Some(*cid);
                        if self.champ_row(ui, meta, *cid, row_h, sel, None).clicked() {
                            self.selected = Some(*cid);
                        }
                    }
                });
            });
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG).inner_margin(Margin::same(20.0))).show(ctx, |ui| {
            if let Some(cid) = self.selected {
                let import_ok = self.shared.read().unwrap().champ_select.as_ref().map(|c| c.my_champ == cid).unwrap_or(false);
                self.champion_detail(ui, meta, cid, import_ok);
            }
        });
    }

    fn tab_augments(&mut self, ctx: &egui::Context, meta: &Arc<Meta>) {
        if self.aug_selected.is_none(){ self.aug_selected=self.aug_rows.first().map(|row|row.id); }
        egui::SidePanel::right("aug_detail")
            .exact_width(360.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(PANEL).inner_margin(Margin::same(18.0)).stroke(Stroke::new(1.0_f32, BORDER)))
            .show(ctx, |ui| {
                let Some(id) = self.aug_selected else {
                    ui.label(RichText::new("Select an augment to see which champions it's best on").color(FAINT));
                    return;
                };
                self.augment_side(ui, meta, id);
            });
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG).inner_margin(Margin::same(18.0))).show(ctx, |ui| {
            ui.heading("Augments");
            if !self.cfg.augment_goal.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(ACCENT, format!("My set · {}/4", self.cfg.augment_goal.len()));
                    for id in self.cfg.augment_goal.clone() {
                        if ui.small_button(crate::combos::name(meta,id)).clicked() { self.aug_selected = Some(id); }
                        if ui.small_button("×").on_hover_text("Remove from set").clicked() {
                            self.cfg.augment_goal.retain(|v| *v != id);
                            self.save_preferences();
                        }
                    }
                });
            }
            ui.add_space(5.);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.aug_search).hint_text("Search augments").desired_width((ui.available_width()-300.).clamp(140.,320.)));
                for (i, (_, label, color)) in RARITIES.iter().enumerate() {
                    let on = self.aug_rarity[i];
                    let b = egui::Button::new(RichText::new(*label).font(semi(13.0)).color(if on { rgb(*color) } else { FAINT }))
                        .fill(if on { CARD_HI } else { CARD });
                    if ui.add(b).clicked() {
                        self.aug_rarity[i] = !on;
                    }
                }
            });
            ui.horizontal(|ui| {
                let cats: Vec<String> = meta.aug_categories.order.iter().filter(|c| *c != "new" && *c != "other").cloned().collect();
                let current = self.aug_cat.as_ref().map(|c| meta.cat_label(c)).unwrap_or_else(|| "All categories".into());
                egui::ComboBox::from_id_salt("aug_cat").selected_text(current).width(170.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.aug_cat, None, "All categories");
                    for c in cats {
                        let label = meta.cat_label(&c);
                        ui.selectable_value(&mut self.aug_cat, Some(c), label);
                    }
                });
                ui.checkbox(&mut self.starred, "★ Favourites only");
                self.sample_filter(ui);
            });
            ui.add_space(4.0);
            let q = norm(&self.aug_search);
            let rows: Vec<usize> = self
                .aug_rows
                .iter()
                .enumerate()
                .filter(|(_, r)|r.rating.games>=self.cfg.min_sample as f64)
                .filter(|(_, r)| !self.starred || self.cfg.augment_stars.contains_key(&r.id))
                .filter(|(_, r)| self.aug_rarity[r.rarity])
                .filter(|(_, r)| q.is_empty() || r.key.contains(&q))
                .filter(|(_, r)| self.aug_cat.as_ref().map(|c| r.cats.contains(c)).unwrap_or(true))
                .map(|(i, _)| i)
                .collect();
            ui.label(RichText::new(format!("{} augments · tiers are across all champions (vs 50%)", rows.len())).font(reg(12.0)).color(FAINT));
            if rows.is_empty(){ui.colored_label(DIM, "No augments match these filters.");}
            let row_h = 52.0;
            ScrollArea::vertical().id_salt("aug_rows").auto_shrink([false, false]).show_rows(ui, row_h, rows.len(), |ui, range| {
                for i in &rows[range] {
                    let (id, name, rarity, labels, url, rating) = {
                        let r = &self.aug_rows[*i];
                        (r.id, r.name.clone(), r.rarity, r.cat_labels.join(" · "), r.icon.clone(), r.rating)
                    };
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                    let sel = self.aug_selected == Some(id);
                    if sel || resp.hovered() {
                        row_background(ui,rect,sel);
                    }
                    let ir = Rect::from_min_size(pos2(rect.left() + 6.0, rect.center().y - 15.0), vec2(30.0, 30.0));
                    let tex = self.tex(ui.ctx(), &url);
                    paint_icon(ui, ir, tex, 5.0);
                    let name = if self.cfg.augment_stars.contains_key(&id) { format!("★ {name}") } else { name };
                    let name = elide(ui, &name, semi(14.5), rect.width()-254.);
                    let labels = elide(ui, &labels, reg(11.5), rect.width()-332.);
                    text_at(ui, pos2(ir.right() + 10.0, rect.center().y - 8.0), Align2::LEFT_CENTER, &name, semi(14.5), TEXT);
                    let (_, rname, rcol) = RARITIES[rarity];
                    let rr = text_at(ui, pos2(ir.right() + 10.0, rect.center().y + 10.0), Align2::LEFT_CENTER, rname, semi(11.5), rgb(rcol));
                    text_at(ui, pos2(rr.right() + 8.0, rect.center().y + 10.0), Align2::LEFT_CENTER, &labels, reg(11.5), FAINT);
                    let g = text_at(ui, pos2(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, &format!("{:.0}k games", rating.games / 1000.0), reg(12.0), FAINT);
                    let w = text_at(ui, pos2(g.left() - 18.0, rect.center().y), Align2::RIGHT_CENTER, &pct(rating.wr), reg(13.5), DIM);
                    tier_pill_at(ui, pos2(w.left() - 44.0, rect.center().y), rating.tier, 13.5);
                    if resp.clicked() {
                        self.aug_selected = Some(id);
                    }
                }
            });
        });
    }

    fn augment_side(&mut self, ui: &mut Ui, meta: &Arc<Meta>, id: u32) {
        let Some(row) = self.aug_rows.iter().find(|r| r.id == id) else { return };
        let (name, url, desc, labels, rating, rarity) =
            (row.name.clone(), row.icon.clone(), row.desc.clone(), row.cat_labels.join(" · "), row.rating, row.rarity);
        let width = ui.available_width();
        ui.set_max_width(width);
        ui.horizontal(|ui| {
            let tex = self.tex(ui.ctx(), &url);
            icon(ui, tex, 56.0, 8.0);
            ui.vertical(|ui| {
                ui.add(egui::Label::new(RichText::new(&name).font(bold(20.0))).wrap());
                let (_, rname, rcol) = RARITIES[rarity];
                ui.label(RichText::new(rname).font(semi(12.5)).color(rgb(rcol)));
            });
        });
        if !labels.is_empty() {
            ui.add(egui::Label::new(RichText::new(&labels).font(reg(12.5)).color(DIM)).wrap());
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.label("My rating");
            let current = self.cfg.augment_stars.get(&id).copied().unwrap_or_default();
            for n in 1..=5 {
                if ui.selectable_label(current >= n, RichText::new("★").color(if current >= n { PINK } else { FAINT })).on_hover_text(format!("{n}/5 · select again to clear")).clicked() {
                    if n == current {
                        self.cfg.augment_stars.remove(&id);
                    } else {
                        self.cfg.augment_stars.insert(id, n);
                    }
                    self.save_preferences();
                }
            }
        });
        let tracked = self.cfg.augment_goal.contains(&id);
        if ui.add_enabled(tracked || self.cfg.augment_goal.len() < 4,
            egui::Button::new(if tracked { "Remove from my set" } else { "+ Add to my set" })).clicked() {
            if tracked { self.cfg.augment_goal.retain(|x| *x != id); } else { self.cfg.augment_goal.push(id); }
            self.save_preferences();
        }
        ui.small("Personal goal · no in-game set bonus");
        let partners = crate::combos::pairs(meta, &[id]);
        if !partners.is_empty() {
            ui.label(RichText::new("Possible pairs").font(semi(13.)).color(ACCENT));
            ui.horizontal_wrapped(|ui| {
                for pair in partners {
                    if ui.small_button(crate::combos::name(meta,pair.partner)).on_hover_text(pair.kind).clicked() {
                        self.aug_selected = Some(pair.partner);
                    }
                }
            });
        }
        ui.add(egui::Label::new(desc.as_str()).wrap());
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            tier_pill(ui, rating.tier, 14.0);
            ui.label(RichText::new(format!("{} across all champions · {:.0}k games", pct(rating.wr), rating.games / 1000.0)).color(DIM));
        });
        ui.add_space(10.0);
        let Some(stats) = self.data.aug_stats_cached() else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Loading per-champion stats…").color(DIM));
            });
            self.data.load_async("aug_stats".into(), |d| d.aug_stats().map(|_| ()), repaint);
            return;
        };
        let k = self.cfg.smoothing_games;
        let list = self.best_for_aug.entry(id).or_insert_with(|| {
            let mut out = vec![];
            for (cid, rarities) in stats.iter() {
                let Ok(cid) = cid.parse::<u32>() else { continue };
                let base = meta.champs.get(&cid.to_string()).map(|c| c.wr).unwrap_or(0.5);
                for a in rarities.values().flatten().filter(|a| a.id == id) {
                    let delta = (a.wr - base) * a.g / (a.g + k);
                    out.push((cid, Rating { tier: Tier::from_delta(delta, &self.cfg.tier_cutoffs), wr: base + delta, delta, games: a.g }));
                }
            }
            out.sort_by(|a, b| b.1.delta.total_cmp(&a.1.delta));
            out
        });
        let list = list.clone();
        ScrollArea::vertical().id_salt(("aug_side", id)).auto_shrink([false, false]).show(ui, |ui| {
            ui.label(RichText::new("BEST ON").font(bold(12.0)).color(GOOD));
            for (cid, r) in list.iter().take(10) {
                let (t, c) = delta_text(r.delta);
                if self.champ_row(ui, meta, *cid, 40.0, false, Some((t, c))).clicked() {
                    self.selected = Some(*cid);
                    self.tab = Tab::Champions;
                }
            }
            if list.len() > 10 {
                ui.add_space(10.0);
                ui.label(RichText::new("WORST ON").font(bold(12.0)).color(BAD));
                for (cid, r) in list.iter().rev().take(5) {
                    let (t, c) = delta_text(r.delta);
                    if self.champ_row(ui, meta, *cid, 40.0, false, Some((t, c))).clicked() {
                        self.selected = Some(*cid);
                        self.tab = Tab::Champions;
                    }
                }
            }
            ui.add_space(6.0);
            ui.label(RichText::new("± = win-rate gain over that champion's average").font(reg(11.5)).color(FAINT));
        });
    }
}

fn elide(ui: &Ui, text: &str, font: egui::FontId, max_w: f32) -> String {
    let w = |s: &str| ui.painter().layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x;
    if w(text) <= max_w {
        return text.to_string();
    }
    let mut s: String = text.to_string();
    while !s.is_empty() && w(&format!("{s}…")) > max_w {
        s.pop();
    }
    format!("{}…", s.trim_end())
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.placed {
            self.placed = true;
            if let Some(hwnd) = placement::own_window(crate::overlay::COMPANION_TITLE) {
                placement::restore(hwnd);
                placement::move_to(hwnd,&self.cfg.companion_monitor);
                placement::keep_saved(hwnd);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        }
        let cached = self.data.meta_cached();
        if cached.is_none() {
            self.top_bar(ctx, None);
            match self.tab {
                Tab::History => self.tab_history(ctx, None),
                Tab::Challenges => self.tab_challenges(ctx, None),
                Tab::Settings => self.tab_settings(ctx),
                _ => {
                    egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
                        self.page_header(ui, "ARAM Mayhem", "Champion builds, augment rankings and personal results");
                        if let Some(err) = self.data.load_error("meta") {
                            ui.colored_label(BAD, format!("Couldn't load Mayhem data: {err}"));
                            ui.label("You can still browse saved history and challenges.");
                        } else {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.colored_label(DIM, "Loading ARAM Mayhem data…");
                            });
                        }
                    });
                }
            }
            self.data.load_async("meta".into(), |d| d.meta().map(|_| ()), repaint);
            return;
        }
        let meta = cached.unwrap();
        self.refresh_tables(&meta);
        self.apply_open(&meta);
        if self.cfg.dashboard {
            let (ended,playing)={
                let state=self.shared.read().unwrap();
                (matches!(state.phase.as_str(),"EndOfGame"|"PreEndOfGame"|"WaitingForStats"|"Lobby"),state.game.is_some())
            };
            if self.was_live && self.tab==Tab::ChampSelect && ended{
                self.tab=Tab::History;
                self.open_latest();
                self.was_live=false;
            }
            if playing{self.was_live=true;}
        }
        if std::mem::take(&mut self.shared.write().unwrap().show_champ_select) {
            self.tab = Tab::ChampSelect;
        }
        self.top_bar(ctx, Some(&meta));
        match self.tab {
            Tab::ChampSelect => self.tab_champ_select(ctx, &meta),
            Tab::Champions => self.tab_champions(ctx, &meta),
            Tab::Augments => self.tab_augments(ctx, &meta),
            Tab::Settings => self.tab_settings(ctx),
            Tab::History => self.tab_history(ctx, Some(&meta)),
            Tab::Challenges => self.tab_challenges(ctx, Some(&meta)),
            Tab::Lab => self.tab_lab(ctx, &meta),
            Tab::Changes => self.tab_changes(ctx, &meta),
        }
    }
}

fn layout_editor(ui: &mut Ui, cfg: &mut Config) -> bool {
    let mut changed = false;
    ui.collapsing("Overlay layout", |ui| {
        let view = crate::capture::display(&cfg.overlay_monitor).or_else(crate::capture::View::game).unwrap_or_else(crate::capture::View::primary);
        let (sw, sh, dpi) = (view.width as f32, view.height as f32, view.dpi as f32 / 96.);
        let scale = (ui.available_width().min(500.) / sw).min(240. / sh);
        ui.label("Drag the F8 panel on the preview. It follows the game window.");
        let (screen, _) = ui.allocate_exact_size(vec2(sw * scale, sh * scale), Sense::hover());
        ui.painter().rect_filled(screen, 4., BG);
        let size = vec2(880., 565.) * (dpi * cfg.panel_scale * scale);
        let x = if cfg.panel_x < 0 {
            screen.width() - size.x + cfg.panel_x as f32 * scale
        } else {
            cfg.panel_x as f32 * scale
        };
        let y = cfg.panel_y as f32 * dpi * scale;
        let limit = (screen.size() - size).max(egui::Vec2::ZERO);
        let at = vec2(x, y).max(egui::Vec2::ZERO).min(limit);
        let panel = Rect::from_min_size(screen.min + at, size.min(screen.size()));
        let drag = ui.interact(panel, ui.id().with("move-f8"), Sense::drag());
        ui.painter().rect_filled(panel, 5., CARD_HI);
        text_at(ui, panel.center(), Align2::CENTER_CENTER, "F8", bold(15.), TEXT);
        if drag.dragged() {
            let next = (at + drag.drag_delta()).max(egui::Vec2::ZERO).min(limit);
            cfg.panel_x = (next.x / scale).round() as i32;
            cfg.panel_y = (next.y / scale / dpi).round() as i32;
        }
        changed |= drag.drag_stopped();
        changed |= ui.add(egui::Slider::new(&mut cfg.panel_scale, 0.6..=1.4).text("F8 scale")).changed();
        changed |= ui.add(egui::Slider::new(&mut cfg.badge_scale, 0.65..=1.25).text("Card scale")).changed();
        if ui.button("Reset layout").clicked() {
            let defaults = Config::default();
            cfg.panel_x = defaults.panel_x;
            cfg.panel_y = defaults.panel_y;
            cfg.panel_scale = defaults.panel_scale;
            cfg.badge_scale = defaults.badge_scale;
            changed = true;
        }
    });

    changed
}
