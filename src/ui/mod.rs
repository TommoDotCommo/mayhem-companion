//! Companion window (egui, GPU-rendered). It repaints on input or new data, and while something on the
//! page moves: the label on Home, the light behind the creature, a letter from A up.

mod art;
mod augments;
mod backdrop;
mod challenges;
mod champions;
mod dashboard;
mod fights;
mod first;
mod images;
mod history;
mod insights;
mod lab;
mod ladder;
mod live;
mod mark;
mod news;
mod paint;
mod placement;
mod practice;
mod settings;
mod share;
mod shelf;
mod shell;
mod teams;
#[cfg(test)]
mod tests;
mod versus;
mod widgets;

use crate::builds::Builds;
use crate::config::Config;
use crate::data::Data;
use crate::engine::Msg;
use crate::model::*;
use crate::state::*;
use crate::facts::count;
use crate::updates::Opened;
use dashboard::{games, in_games, texture};
use egui::{pos2, vec2, Align, Align2, Color32, Layout, Margin, Rect, RichText, Rounding, ScrollArea, Sense, Stroke, Ui};
use images::Images;
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use widgets::*;
pub use widgets::{animations_wanted, setup};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    Yours,
}

struct ChampRow {
    cid: u32,
    name: String,
    key: String,
    rating: ChampRating,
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
    mark: mark::Mark,
    bridge: Option<egui::TextureHandle>,
    back: backdrop::Backdrop,
    tab: Tab,
    shell: shell::Shell,
    search: String,
    role: Option<&'static str>,
    sort: ChampSort,
    /// Champion and which of its build styles is showing.
    build_style: (u32, usize),
    /// The build the champion page's augments are for, and what that was chosen by.
    aug_build: ((u32, usize, Option<usize>), Option<usize>),
    selected: Option<u32>,
    round: Option<u32>,
    /// Champion page: show every augment instead of the top few per rarity.
    all_augs: bool,
    aug_search: String,
    starred: bool,
    change_group: usize,
    aug_rarity: Option<usize>,
    aug_cat: Option<String>,
    aug_selected: Option<u32>,
    meta_key: usize,
    champ_rows: Vec<ChampRow>,
    aug_rows: Vec<AugRow>,
    /// By champion, build and which results they're from.
    ratings: HashMap<(u32, Option<usize>, usize), Arc<HashMap<u32, AugRating>>>,
    best_for_aug: HashMap<u32, Vec<(u32, Rating)>>,
    pending_open: Option<(String, String)>,
    /// The window starts hidden; first frame puts it where it was last time, then shows it.
    placed: bool,
    /// How much bigger everything is drawn because the window has room for it.
    bigger: f32,
    settings_page: usize,
    settings_query: String,
    /// Where the page for OBS sits: right side, top edge, size.
    stream_look: (bool, bool, f32),
    history_records: Vec<crate::history::MatchRecord>,
    history_key: (String, u64),
    history_error: String,
    fight_logs: HashMap<u64, Option<crate::fights::Log>>,
    lab: lab::Lab,
    checks: first::Checks,
    was_live:bool,
    report_id: Option<u64>,
    results: history::Results,
    practice: practice::Practice,
    goals: challenges::Goals,
    tracked_challenge: Option<u64>,
    preview_champ: Option<u32>,
    /// The offer whose pick is being corrected, and when its match started.
    fixing: Option<(f64, usize)>,
    /// The cards on offer, and since when.
    dealt: Vec<(u32, f64)>,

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
            mark: Default::default(),
            bridge: None,
            back: Default::default(),
            tab: Tab::ChampSelect,
            shell: Default::default(),
            search: String::new(),
            role: None,
            sort: ChampSort::Tier,
            build_style: (0, 0),
            aug_build: Default::default(),
            selected: None,
            round: None,
            all_augs: false,
            aug_search: String::new(),
            starred: false,
            change_group: 0,
            aug_rarity: None,
            aug_cat: None,
            aug_selected: None,
            meta_key: 0,
            champ_rows: vec![],
            aug_rows: vec![],
            ratings: HashMap::new(),
            best_for_aug: HashMap::new(),
            pending_open: None,
            placed: false,
            bigger: 1.,
            settings_page: settings::WINDOW,
            settings_query: String::new(),
            stream_look: (false, false, 1.),
            history_records: vec![],
            history_key: (String::new(), u64::MAX),
            history_error: String::new(),
            fight_logs: HashMap::new(),
            lab: Default::default(),
            checks: Default::default(),
            was_live:false,
            report_id: None,
            results: Default::default(),
            practice: Default::default(),
            goals: Default::default(),
            tracked_challenge: None,
            preview_champ: None,
            fixing: None,
            dealt: vec![],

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

    /// What each augment does on each of a champion's builds, once it's here.
    fn kit(&self, cid: u32) -> Option<Arc<Builds>> {
        if !self.cfg.aramkit || cid == 0 {
            return None;
        }
        let kit = self.data.builds_cached(cid);
        if kit.is_none() {
            self.data.load_async(format!("builds{cid}"), move |d| d.builds(cid).map(drop), repaint);
        }
        kit
    }

    /// Every card for a champion on one of its builds, or None = on all of them together.
    fn ratings_for(&mut self, meta: &Meta, detail: &ChampDetail, cid: u32, build: Option<usize>) -> Arc<HashMap<u32, AugRating>> {
        let kit = self.kit(cid);
        let build = build.filter(|b| kit.as_ref().is_some_and(|k| *b < k.list.len()));
        let key = (cid, build, kit.as_ref().map_or(0, |k| Arc::as_ptr(k) as usize));
        let odds = build.zip(kit.as_ref()).map(|(b, k)| crate::builds::one(b, k.list.len())).unwrap_or_default();
        self.ratings.entry(key).or_insert_with(|| Arc::new(crate::builds::ratings(meta, detail, cid, kit.as_deref(), &odds, &self.cfg))).clone()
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
                self.notify(format!("Couldn't save your settings: {e}"));
            }
        }
    }
}

/// The smallest the window can be. Every page fits in this.
pub const SMALLEST: egui::Vec2 = vec2(980., 620.);
/// How much bigger everything gets at most, which is at the size the window first opens in.
const BIGGEST: f32 = 1.2;

/// How much bigger everything can be in a window of this size. In steps, because the letters are drawn again for each.
fn roomy(window: egui::Vec2) -> f32 {
    let room = (window / SMALLEST).min_elem().clamp(1., BIGGEST);
    (room * 20. + 0.001).floor() / 20.
}

/// Something people see or hear outside the window. Tests press every button, so not there.
fn outside(act: impl FnOnce()) {
    if !cfg!(test) {
        act();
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
            match crate::updates::opened() {
                Opened::First => {
                    self.cfg.first_steps = true;
                    self.save_preferences();
                }
                Opened::Updated(before) => self.updated_from(&before),
                Opened::Again => {}
            }
            if let Some(hwnd) = placement::own_window(crate::NAME) {
                placement::set_icon(hwnd);
                placement::dress(hwnd);
                placement::restore(hwnd);
                placement::move_to(hwnd,&self.cfg.companion_monitor);
                placement::keep_saved(hwnd);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        }
        self.draw(ctx);
    }
}

impl App {
    /// Everything is drawn bigger from the next frame on, if the window has room. Ctrl and + or - still work on top.
    fn fit(&mut self, ctx: &egui::Context) {
        let window = ctx.screen_rect().size() * ctx.zoom_factor();
        let bigger = roomy(window);
        if window.min_elem() > 1. && bigger != self.bigger {
            ctx.set_zoom_factor(ctx.zoom_factor() / self.bigger * bigger);
            self.bigger = bigger;
        }
    }

    /// One frame, whatever it's drawn on.
    fn draw(&mut self, ctx: &egui::Context) {
        self.fit(ctx);
        let behind = ctx.layer_painter(egui::LayerId::background()).add(egui::Shape::Noop);
        set_scrolled(ctx, 0.);
        self.mark.asleep = self.data.meta_cached().is_none() && self.data.load_error("meta").is_some();
        art::tidy(ctx, self.mark.asleep);
        self.draw_page(ctx);
        self.mark.paint(ctx);
        self.paint_backdrop(ctx, behind);
    }

    fn draw_page(&mut self, ctx: &egui::Context) {
        self.shell_keys(ctx);
        let cached = self.data.meta_cached();
        if cached.is_none() {
            self.top_bar(ctx, None);
            self.note_page(ctx);
            match self.tab {
                Tab::History => self.tab_history(ctx, None),
                Tab::Challenges => self.tab_challenges(ctx, None),
                Tab::Settings => self.tab_settings(ctx),
                _ => {
                    self.behind_bridge(0.9);
                    page(ctx, |ui| {
                        ui.add_space(ui.available_height() * 0.2);
                        ui.vertical_centered(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(150., 150.), Sense::hover());
                            ui.painter().add(self.mark.waiting(ctx, r));
                            if let Some(err) = self.data.load_error("meta") {
                                ui.label(RichText::new("Couldn't load Mayhem statistics").font(heavy(22.)));
                                ui.colored_label(BAD, err);
                                ui.colored_label(DIM, "Match history, challenges and settings still work. Trying again shortly.");
                            } else {
                                ui.label(RichText::new("Loading this patch's statistics").font(heavy(20.)));
                            }
                        });
                    });
                }
            }
            self.shell_overlays(ctx, None);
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
        self.note_page(ctx);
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
        self.shell_overlays(ctx, Some(&meta));
    }
}
