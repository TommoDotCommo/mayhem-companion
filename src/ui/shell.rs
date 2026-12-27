//! What surrounds every page: the top bar, Back, search everything (Ctrl+K), the list of shortcuts (?)
//! and toasts.
use super::*;
use crate::face::FEET;
use std::time::Instant;
use widgets::slide;

/// Somewhere Back can return to.
pub(super) type Place = (Tab, Option<u32>);

#[derive(Default)]
pub(super) struct Shell {
    back: Vec<Place>,
    here: Option<Place>,
    /// The page last drawn, down to its sub-page, and whether it had what it needs.
    page: Option<(Place, usize, bool)>,
    /// Champions and augments opened lately, newest first.
    recent: Vec<Hit>,
    pub(super) finder: Option<Finder>,
    /// A setting to go to.
    pub(super) setting: Option<usize>,
    /// The list of shortcuts is open.
    pub(super) keys: bool,
    /// What's new since this version is showing, or will once there's no match to look at.
    pub(super) news: Option<semver::Version>,
    /// A picture to show others is there, or on its way.
    pub(super) shared: Option<share::Shared>,
    toast: Option<(String, Instant)>,
}

#[derive(Default)]
pub(super) struct Finder {
    pub(super) query: String,
    at: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    Champion(u32),
    Augment(u32),
    Page(Tab, usize),
    /// One of `settings::FIND`.
    Setting(usize),
    Do(Act),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Act {
    Matches,
    Statistics,
    Cards,
    Updates,
    Keys,
}

/// Things to do from anywhere, with other words for them.
const ACTS: [(&str, &str, Act); 5] = [
    ("Get new matches from League", "refresh sync history challenges update", Act::Matches),
    ("Refresh statistics", "update data reload patch", Act::Statistics),
    ("Read the cards again", "rescan scan offer", Act::Cards),
    ("Check for app updates", "version new", Act::Updates),
    ("Show all shortcuts", "keys hotkeys help keyboard", Act::Keys),
];

/// How high the yellow across the top is, and the purple edge under it.
pub(super) const BAR: f32 = 58.;
const EDGE: f32 = 4.;
/// On it: what's under the pointer, and a light that's on.
const OVER: Color32 = Color32::from_rgba_premultiplied(5, 2, 12, 44);
const SAFE: Color32 = Color32::from_rgb(0x0a, 0x86, 0x4f);

/// The tabs of the top bar, in the order of Ctrl+1 to Ctrl+7.
const TABS: [(Tab, &str); 7] = [
    (Tab::ChampSelect, "Home"),
    (Tab::Champions, "Champions"),
    (Tab::Augments, "Augments"),
    (Tab::History, "History"),
    (Tab::Challenges, "Challenges"),
    (Tab::Lab, "Lab"),
    (Tab::Changes, "Patch"),
];

/// Every page, with the words people might look for it by. The number is the sub-page.
const PAGES: [(&str, &str, Tab, usize); 13] = [
    ("Home", "live champion select in game", Tab::ChampSelect, 0),
    ("Champions", "tier list", Tab::Champions, 0),
    ("Augments", "tier list cards", Tab::Augments, 0),
    ("Match history", "reports games", Tab::History, 0),
    ("Insights", "highlights draft score habits", Tab::History, 1),
    ("Practice", "quiz trainer", Tab::History, 2),
    ("Challenges", "titles aram god goals", Tab::Challenges, 0),
    ("Patch changes", "rising falling", Tab::Changes, 0),
    ("Build planner", "lab items", Tab::Lab, lab::PLANNER),
    ("Presets", "lab saved builds share code", Tab::Lab, lab::PRESETS),
    ("Augment odds", "lab chance rerolls", Tab::Lab, lab::ODDS),
    ("Collection", "lab records best pairs augment book", Tab::Lab, lab::COLLECTION),
    ("Settings", "shortcuts hotkeys updates overlay badges", Tab::Settings, 0),
];

/// Results that fit in the smallest window.
const ROWS: usize = 9;

/// How well `query` (already normalised) matches a name; lower is better.
fn closeness(query: &str, name: &str) -> Option<u8> {
    let key = norm(name);
    if key == query {
        return Some(0);
    }
    if key.starts_with(query) {
        return Some(1);
    }
    let words = || name.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty());
    let initials: String = words().filter_map(|w| w.chars().next()).flat_map(char::to_lowercase).collect();
    if words().any(|w| norm(w).starts_with(query)) || (query.len() > 1 && initials.starts_with(query)) {
        return Some(2);
    }
    key.contains(query).then_some(3)
}

/// The same, also for the other words something goes by.
pub(super) fn fits(query: &str, name: &str, words: &str) -> Option<u8> {
    closeness(query, name).or_else(|| words.split(' ').any(|w| w.starts_with(query)).then_some(4))
}

impl App {
    pub(super) fn show_champion(&mut self, cid: u32) {
        self.selected = Some(cid);
        self.tab = Tab::Champions;
    }

    pub(super) fn show_augment(&mut self, id: u32) {
        self.reset_augments();
        self.aug_selected = Some(id);
        self.tab = Tab::Augments;
    }

    pub(super) fn notify(&mut self, text: impl Into<String>) {
        self.shell.toast = Some((text.into(), Instant::now()));
    }

    fn place(&self) -> Place {
        (self.tab, self.selected.filter(|_| self.tab == Tab::Champions))
    }

    /// Before a page is drawn: whether it's another one than last time.
    pub(super) fn note_page(&mut self, ctx: &egui::Context) {
        let sub = match self.tab {
            Tab::History => self.results.page(),
            Tab::Settings => self.settings_page,
            Tab::Lab => self.lab.collection as usize,
            _ => 0,
        };
        // most have nothing to show without statistics, so once those are there it's another page
        let ready = matches!(self.tab, Tab::History | Tab::Challenges | Tab::Settings) || self.data.meta_cached().is_some();
        let page = Some((self.place(), sub, ready));
        if self.shell.page != page {
            self.shell.page = page;
            open_page(ctx);
        }
        let opened = match self.tab {
            Tab::Champions => self.selected.map(Hit::Champion),
            Tab::Augments => self.aug_selected.map(Hit::Augment),
            _ => None,
        };
        if let Some(hit) = opened.filter(|h| self.shell.recent.first() != Some(h)) {
            self.shell.recent.retain(|h| *h != hit);
            self.shell.recent.insert(0, hit);
            self.shell.recent.truncate(12);
        }
    }

    fn go_back(&mut self) {
        if let Some((tab, champion)) = self.shell.back.pop() {
            self.tab = tab;
            if tab == Tab::Champions {
                self.selected = champion;
            }
            self.shell.here = Some(self.place());
        }
    }

    /// Before the page is drawn: keys that work everywhere.
    pub(super) fn shell_keys(&mut self, ctx: &egui::Context) {
        let ctrl_k = egui::KeyboardShortcut::new(egui::Modifiers::CTRL, egui::Key::K);
        let alt_left = egui::KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::ArrowLeft);
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_k)) {
            self.shell.finder = if self.shell.finder.is_some() { None } else { Some(Default::default()) };
        }
        let mouse = ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Extra1));
        if ctx.input_mut(|i| i.consume_shortcut(&alt_left)) || mouse {
            self.go_back();
        }
        use egui::Key::{Escape, Num1, Num2, Num3, Num4, Num5, Num6, Num7, Questionmark};
        for (n, key) in [Num1, Num2, Num3, Num4, Num5, Num6, Num7].into_iter().enumerate() {
            if ctx.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::CTRL, key))) {
                self.open_tab(TABS[n].0);
            }
        }
        let typing = ctx.memory(|m| m.focused().is_some() || m.any_popup_open());
        if self.shell.keys && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Escape) || i.consume_key(egui::Modifiers::NONE, Questionmark)) {
            self.shell.keys = false;
        } else if !typing && self.shell.finder.is_none() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Questionmark)) {
            self.shell.keys = true;
        }
        if !typing && self.shell.finder.is_none() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Slash)) {
            self.shell.finder = Some(Default::default());
        }
        if self.shell.finder.is_none() && self.shell.news.is_none() && !typing && self.tab == Tab::Champions && self.selected.is_some() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.selected = None;
            }
        }
    }

    /// As a click on the tab: Champions goes back to the list from one of them.
    fn open_tab(&mut self, tab: Tab) {
        if self.tab == tab && tab == Tab::Champions {
            self.selected = None;
        }
        self.tab = tab;
        self.shell.finder = None;
        self.shell.keys = false;
    }

    /// After the page is drawn: remember where we've been, then paint what floats on top.
    pub(super) fn shell_overlays(&mut self, ctx: &egui::Context, meta: Option<&Meta>) {
        let now = self.place();
        if let Some(before) = self.shell.here.replace(now).filter(|before| *before != now) {
            self.shell.back.push(before);
            if self.shell.back.len() > 50 {
                self.shell.back.remove(0);
            }
        }
        if let Some(meta) = meta {
            self.finder(ctx, meta);
        }
        self.shortcuts(ctx);
        self.show_shared(ctx);
        self.news(ctx);
        let notice = std::mem::take(&mut self.lab.notice);
        if !notice.is_empty() {
            self.notify(notice);
        }
        if let Some((text, since)) = &self.shell.toast {
            let age = since.elapsed().as_secs_f32();
            if age < 4. {
                toast(ctx, text, age);
                ctx.request_repaint_after(std::time::Duration::from_millis(if age > 3.5 { 16 } else { 200 }));
            } else {
                self.shell.toast = None;
            }
        }
    }

    pub(super) fn top_bar(&mut self, ctx: &egui::Context, meta: Option<&Meta>) {
        let (status, online, live) = {
            let s = self.shared.read().unwrap();
            let status = match (s.client, s.mayhem, s.phase.as_str()) {
                _ if s.demo => "Demo mode",
                (Client::NotRunning, ..) => "League offline",
                (_, Some(false), _) => "Other mode",
                (_, Some(true), "ChampSelect") => "Champ select",
                (_, Some(true), "InProgress") => "In game",
                _ => "Connected",
            };
            (status, s.client == Client::Connected, s.game.is_some() || s.champ_select.is_some() || s.matchup.is_some())
        };
        let hand = egui::CursorIcon::PointingHand;
        egui::TopBottomPanel::top("top").exact_height(BAR + EDGE).show_separator_line(false).frame(egui::Frame::none()).show(ctx, |ui| {
            let all = ui.max_rect();
            let r = all.with_max_y(all.top() + BAR);
            ui.painter().rect_filled(all, 0., FUR);
            ui.painter().rect_filled(r, 0., ACCENT);
            // the label under the open tab goes in here once it's known which that is
            let under = ui.painter().add(egui::Shape::Noop);
            let y = r.center().y;
            let wide = r.width() >= 1180.;
            // it stands on the edge, so its hair has room when that's on fire
            let mark = Rect::from_min_size(pos2(r.left() + 11., r.bottom() - 46. * (1. - FEET)), vec2(46., 46.));
            self.mark.place(ui, "mark", mark);
            if ui.interact(mark, ui.id().with("brand"), Sense::click()).on_hover_text(crate::LEGAL).on_hover_cursor(hand).clicked() {
                self.mark.poke(ui.input(|i| i.time));
                self.tab = Tab::ChampSelect;
            }
            let can = !self.shell.back.is_empty();
            let arrow = Rect::from_center_size(pos2(r.left() + 72., y), vec2(28., 32.));
            let resp = ui.interact(arrow, ui.id().with("back"), if can { Sense::click() } else { Sense::hover() });
            if can && resp.hovered() {
                ui.painter().rect_filled(arrow, INNER, OVER);
            }
            text_at(ui, arrow.center(), Align2::CENTER_CENTER, "\u{e72b}", symbol(15.), if can { INK } else { INK.gamma_multiply(0.35) });
            if resp.on_hover_text("Back (Alt+Left)").clicked() {
                self.go_back();
            }

            let mut left = r.left() + 94.;
            let mut chosen = None;
            for (n, (tab, label)) in TABS.into_iter().enumerate() {
                let label = if live && tab == Tab::ChampSelect { "Live" } else { label };
                let on = self.tab == tab;
                let size = if wide { 15. } else { 14. };
                let dot = if live && tab == Tab::ChampSelect { 14. } else { 0. };
                let w = ui.painter().layout_no_wrap(label.into(), heavy(size), INK).size().x + dot + if wide { 26. } else { 18. };
                let area = Rect::from_center_size(pos2(left + w / 2., y), vec2(w, CONTROL + 3.));
                let resp = ui.interact(area, ui.id().with(("nav", tab as usize)), Sense::click()).on_hover_cursor(hand);
                resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, label));
                if resp.has_focus() {
                    ui.painter().rect_stroke(area, INNER, Stroke::new(2.0_f32, INK));
                }
                let middle = area.center() + vec2(dot / 2., 0.);
                if on {
                    chosen = Some(area);
                    ui.painter().add(leaning_text(ui, middle, label, heavy(size), ACCENT));
                } else {
                    if resp.hovered() {
                        ui.painter().rect_filled(area, INNER, OVER);
                    }
                    text_at(ui, middle, Align2::CENTER_CENTER, label, heavy(size), INK);
                }
                if dot > 0. {
                    ui.painter().circle_filled(pos2(area.left() + if wide { 17. } else { 13. }, y + if on { 2. } else { 0. }), 3.5, if on { GOOD } else { SAFE });
                }
                if resp.on_hover_text(format!("Ctrl+{}", n + 1)).clicked() {
                    self.open_tab(tab);
                }
                left += w + 2.;
            }

            let on = self.tab == Tab::Settings;
            let gear = Rect::from_center_size(pos2(r.right() - 34., y), vec2(36., 35.));
            let resp = ui.interact(gear, ui.id().with("settings"), Sense::click()).on_hover_text("Settings").on_hover_cursor(hand);
            if !on && (resp.hovered() || resp.has_focus()) {
                ui.painter().rect_filled(gear, INNER, OVER);
            }
            text_at(ui, gear.center(), Align2::CENTER_CENTER, "\u{e713}", symbol(18.), if on { ACCENT } else { INK });
            if resp.clicked() {
                self.tab = Tab::Settings;
            }
            if let Some(c) = chosen.or(on.then_some(gear)) {
                let (x, w) = slide(ui, ui.id().with("tab"), c.left() - r.left(), c.width());
                let edge = label_edge(pos2(r.left() + x + w / 2., y), vec2(w, c.height()), 5.);
                ui.painter().set(under, egui::Shape::convex_polygon(edge, INK, Stroke::NONE));
            }

            let bounds = text_at(ui, pos2(gear.left() - 12., y), Align2::RIGHT_CENTER, status, semi(13.), INK);
            ui.painter().circle_filled(pos2(bounds.left() - 10., y), 4., if online { SAFE } else { INK.gamma_multiply(0.4) });
            let ready = self.shared.read().unwrap().update_ready.clone();
            let mut edge = bounds.left();
            if !ready.is_empty() && !live {
                let label = "Update";
                let w = ui.painter().layout_no_wrap(label.into(), heavy(14.), TEXT).size().x + 24.;
                let area = Rect::from_center_size(pos2(bounds.left() - 30. - w / 2., y), vec2(w, CONTROL));
                let resp = ui.interact(area, ui.id().with("update"), Sense::click()).on_hover_cursor(hand);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
                ui.painter().rect_filled(area, INNER, if resp.hovered() || resp.has_focus() { INK } else { FUR });
                text_at(ui, area.center(), Align2::CENTER_CENTER, label, heavy(14.), TEXT);
                if resp.on_hover_text(format!("Restart and install {ready}. It takes a few seconds.")).clicked() {
                    let _ = self.tx.send(Msg::Ui(UiCmd::InstallUpdate));
                    self.notify("Restarting to update");
                }
                edge = area.left();
            }
            let mut details = meta
                .map(|m| format!("{status}\nPatch {}, {} games", m.patch_prefix, games(m.patch_changes.current_games)))
                .unwrap_or(status.into());
            let message = self.shared.read().unwrap().status.clone();
            if !message.is_empty() {
                details.push_str(&format!("\n{message}"));
            }
            ui.interact(bounds, ui.id().with("status"), Sense::hover()).on_hover_text(details);

            let end = edge - if ready.is_empty() || live { 28. } else { 16. };
            let w = (end - left - 14.).min(300.);
            if w > 60. && meta.is_some() {
                let find = Rect::from_min_max(pos2(end - w, y - CONTROL / 2. - 1.), pos2(end, y + CONTROL / 2. + 1.));
                let resp = ui.interact(find, ui.id().with("find"), Sense::click()).on_hover_cursor(hand);
                let edge = if resp.has_focus() { Stroke::new(2.0_f32, TEXT) } else { Stroke::NONE };
                ui.painter().rect(find, INNER, if resp.hovered() { CARD_HI } else { INK }, edge);
                text_at(ui, pos2(find.left() + 18., y), Align2::CENTER_CENTER, "\u{e721}", symbol(13.), DIM);
                text_at(ui, pos2(find.left() + 34., y), Align2::LEFT_CENTER, "Search", reg(14.), DIM);
                if w > 150. {
                    text_at(ui, pos2(find.right() - 12., y), Align2::RIGHT_CENTER, "Ctrl K", semi(12.), FAINT);
                }
                if resp.on_hover_text("Find a champion, augment, page or setting").clicked() {
                    self.shell.finder = Some(Default::default());
                }
            }
        });
    }

    fn hits(&self, query: &str) -> Vec<Hit> {
        let q = norm(query);
        if q.is_empty() {
            // where you might want to go first: where you've just been, then the pages
            let last = self.shared.read().unwrap().last_champ.or(self.history_records.first().map(|g| g.champion));
            let mut out: Vec<Hit> = vec![];
            for hit in self.shell.recent.iter().take(4).copied().chain(last.map(Hit::Champion)).chain(PAGES.iter().map(|p| Hit::Page(p.2, p.3))) {
                if !out.contains(&hit) {
                    out.push(hit);
                }
            }
            out.truncate(ROWS);
            return out;
        }
        let mut found: Vec<(u8, u8, &str, Hit)> = vec![];
        found.extend(self.champ_rows.iter().filter_map(|r| Some((closeness(&q, &r.name)?, 0, r.name.as_str(), Hit::Champion(r.cid)))));
        found.extend(self.aug_rows.iter().filter_map(|r| Some((closeness(&q, &r.name)?, 1, r.name.as_str(), Hit::Augment(r.id)))));
        found.extend(PAGES.iter().filter_map(|(name, words, tab, sub)| {
            Some((fits(&q, name, words)?, 2, *name, Hit::Page(*tab, *sub)))
        }));
        found.extend(ACTS.iter().filter_map(|(name, words, act)| {
            Some((fits(&q, name, words)?, 3, *name, Hit::Do(*act)))
        }));
        found.extend(settings::FIND.iter().enumerate().filter_map(|(i, (name, words, _))| Some((fits(&q, name, words)?, 4, *name, Hit::Setting(i)))));
        found.sort_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)));
        found.into_iter().map(|f| f.3).take(ROWS).collect()
    }

    pub(super) fn open_hit(&mut self, hit: Hit) {
        match hit {
            Hit::Champion(cid) => self.show_champion(cid),
            Hit::Augment(id) => self.show_augment(id),
            Hit::Page(tab, sub) => {
                self.tab = tab;
                match tab {
                    Tab::Champions => self.selected = None,
                    Tab::Lab => self.lab.show(sub),
                    Tab::History => self.results.show(sub),
                    _ => {}
                }
            }
            Hit::Setting(i) => {
                (self.tab, self.settings_page) = (Tab::Settings, settings::FIND[i].2);
                self.shell.setting = Some(i);
            }
            Hit::Do(act) => {
                let ask = |cmd| {
                    let _ = self.tx.send(Msg::Ui(cmd));
                };
                match act {
                    Act::Matches => {
                        ask(UiCmd::SyncHistory);
                        self.notify("Asking League for new matches");
                    }
                    Act::Statistics => self.refresh_statistics(),
                    Act::Cards => {
                        ask(UiCmd::Rescan);
                        self.notify("Reading the cards again");
                    }
                    Act::Updates => {
                        ask(UiCmd::CheckUpdates);
                        (self.tab, self.settings_page) = (Tab::Settings, settings::UPDATES);
                    }
                    Act::Keys => self.shell.keys = true,
                }
            }
        }
    }

    fn finder(&mut self, ctx: &egui::Context, meta: &Meta) {
        let Some(mut finder) = self.shell.finder.take() else { return };
        let (esc, enter, down, up) = ctx.input_mut(|i| {
            let mut key = |k| i.consume_key(egui::Modifiers::NONE, k);
            (key(egui::Key::Escape), key(egui::Key::Enter), key(egui::Key::ArrowDown), key(egui::Key::ArrowUp))
        });
        let screen = ctx.screen_rect();
        let back = egui::Area::new("finder-back".into()).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, 0., BG.gamma_multiply(0.78));
            resp.clicked()
        });
        let hits = self.hits(&finder.query);
        if down {
            finder.at += 1;
        }
        if up {
            finder.at = finder.at.saturating_sub(1);
        }
        finder.at = finder.at.min(hits.len().saturating_sub(1));
        let mut chosen = hits.get(finder.at).copied().filter(|_| enter);
        let width = 560_f32.min(screen.width() - 60.);
        egui::Area::new("finder".into()).order(egui::Order::Foreground).anchor(Align2::CENTER_TOP, vec2(0., 84.)).show(ctx, |ui| {
            egui::Frame::none().fill(PANEL).rounding(ROUND).stroke(Stroke::new(1.0_f32, BORDER)).inner_margin(Margin::same(10.)).show(ui, |ui| {
                ui.set_width(width);
                let before = finder.query.clone();
                search_box(ui, &mut finder.query, "Champion, augment, page or setting", width).request_focus();
                if before != finder.query {
                    finder.at = 0;
                    ui.ctx().request_repaint();
                }
                ui.add_space(4.);
                ui.spacing_mut().item_spacing.y = 2.;
                for (i, hit) in hits.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(width, 44.), Sense::click());
                    if resp.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                        finder.at = i;
                    }
                    let here = finder.at == i;
                    if here {
                        ui.painter().rect_filled(r, INNER, CARD_HI);
                    }
                    let art = Rect::from_center_size(pos2(r.left() + 26., r.center().y), vec2(32., 32.));
                    let (name, kind, rated) = match *hit {
                        Hit::Champion(cid) => {
                            let info = meta.champs.get(&cid.to_string()).cloned().unwrap_or_default();
                            let tex = self.tex(ui.ctx(), &info.image);
                            paint_icon(ui, art, tex, 6.);
                            let rating = champion_rating(&info, &self.cfg);
                            (info.name_en, "Champion", Some((rating.wr, rating.tier(), rating.mood())))
                        }
                        Hit::Augment(id) => {
                            let tex = self.tex(ui.ctx(), &meta.aug_icon(id).unwrap_or_default());
                            let row = self.aug_rows.iter().find(|r| r.id == id);
                            let rarity = row.map(|r| r.rarity);
                            aug_token(ui, art, tex, rarity);
                            (crate::combos::name(meta, id), rarity.map_or("Augment", |i| RARITIES[i].1), row.map(|r| (r.rating.wr, Some(r.rating.tier), r.rating.mood())))
                        }
                        Hit::Do(act) => {
                            text_at(ui, art.center(), Align2::CENTER_CENTER, "\u{e945}", symbol(16.), FAINT);
                            (ACTS.iter().find(|a| a.2 == act).map_or("", |a| a.0).to_string(), "Action", None)
                        }
                        Hit::Setting(i) => {
                            let (name, _, page) = settings::FIND[i];
                            text_at(ui, art.center(), Align2::CENTER_CENTER, settings::icon_of(page), symbol(16.), FAINT);
                            (name.to_string(), "Setting", None)
                        }
                        Hit::Page(tab, sub) => {
                            text_at(ui, art.center(), Align2::CENTER_CENTER, "\u{e8a5}", symbol(16.), FAINT);
                            let page = PAGES.iter().find(|p| p.2 == tab && p.3 == sub).map_or("", |p| p.0);
                            (page.to_string(), "Page", None)
                        }
                    };
                    let mut right = r.right() - 14.;
                    if let Some((wr, tier, mood)) = rated {
                        if here {
                            self.mark.over(mood);
                        }
                        right = text_at(ui, pos2(right, r.center().y), Align2::RIGHT_CENTER, &pct(wr), semi(13.), DIM).left() - 40.;
                        match tier {
                            Some(tier) => drop(tier_at(ui, pos2(right, r.center().y), tier, 12.5)),
                            None => drop(text_at(ui, pos2(right, r.center().y), Align2::LEFT_CENTER, UNSURE, heavy(16.), FAINT)),
                        }
                        right -= 12.;
                    }
                    let right = text_at(ui, pos2(right, r.center().y), Align2::RIGHT_CENTER, kind, reg(12.5), FAINT).left();
                    clipped_text(ui, pos2(r.left() + 54., r.center().y - 10.), &name, semi(15.), TEXT, right - r.left() - 64.);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        chosen = Some(*hit);
                    }
                }
                if hits.is_empty() {
                    ui.add_space(8.);
                    ui.colored_label(DIM, format!("Nothing called \u{201c}{}\u{201d}.", finder.query.trim()));
                    ui.add_space(6.);
                }
            });
        });
        if let Some(hit) = chosen {
            self.open_hit(hit);
            ctx.request_repaint();
        } else if !esc && !back.inner {
            self.shell.finder = Some(finder);
        }
    }

    /// Every key that does something, over the page.
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if !self.shell.keys {
            return;
        }
        let screen = ctx.screen_rect();
        let away = egui::Area::new("keys-back".into()).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, 0., BG.gamma_multiply(0.78));
            resp.clicked()
        });
        let c = &self.cfg;
        let here = [
            ("Ctrl K", "Search"),
            ("Ctrl 1", "Home, and up to Ctrl 7 for the other tabs"),
            ("Alt \u{2190}", "Back"),
            ("\u{2191} \u{2193}", "Go through matches or augments"),
            ("1 2 3", "Choose a card in Practice, then Enter"),
            ("?", "This list"),
        ];
        let anywhere = [
            (c.companion_hotkey.as_str(), "Open or close this window"),
            (c.panel_hotkey.as_str(), "In-game panel"),
            (c.rescan_hotkey.as_str(), "Read the cards again"),
            (c.capture_hotkey.as_str(), "Take a screenshot"),
        ];
        let mut settings = false;
        egui::Area::new("keys".into()).order(egui::Order::Foreground).anchor(Align2::CENTER_CENTER, vec2(0., 0.)).show(ctx, |ui| {
            egui::Frame::none().fill(PANEL).rounding(ROUND).stroke(Stroke::new(1.0_f32, BORDER)).inner_margin(Margin::same(24.)).show(ui, |ui| {
                ui.set_width(460.);
                ui.label(RichText::new("Shortcuts").font(heavy(24.)));
                for (name, list) in [("In this window", &here[..]), ("Anywhere, also during a match", &anywhere[..])] {
                    ui.add_space(10.);
                    ui.label(RichText::new(name).font(semi(13.5)).color(DIM));
                    for (key, what) in list {
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::hover());
                        paint_key(ui, r.left_center(), key, 13.);
                        clipped_text(ui, pos2(r.left() + 130., r.center().y - 10.), what, reg(14.), TEXT, r.width() - 130.);
                    }
                }
                ui.add_space(8.);
                settings = link(ui, "Change the ones that work anywhere").clicked();
            });
        });
        if settings {
            (self.tab, self.settings_page) = (Tab::Settings, settings::SHORTCUTS);
        }
        self.shell.keys = !(away.inner || settings);
    }

    /// Opens search with something typed (used by previews and tests).
    #[cfg(test)]
    fn search_for(&mut self, query: &str) -> Vec<Hit> {
        self.hits(query)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_puts_the_obvious_match_first() {
        assert!(closeness("annie", "Annie") < closeness("ann", "Annie"));
        assert!(closeness("an", "Annie") < closeness("an", "Morgana"));
        assert_eq!(closeness("mf", "Miss Fortune"), Some(2));
        assert_eq!(closeness("fortune", "Miss Fortune"), Some(2));
        assert_eq!(closeness("kaisa", "Kai'Sa"), Some(0));
        assert_eq!(closeness("zz", "Annie"), None);
    }

    #[test]
    fn back_returns_to_the_wall_then_the_page_before() {
        let ctx = egui::Context::default();
        setup(&ctx);
        let cfg = Config::default();
        let data = Data::new(cfg.data_url.as_str(), cfg.cache_hours);
        let (tx, _) = std::sync::mpsc::channel();
        let mut app = App::new(cfg, data, Default::default(), tx);
        let settle = |app: &mut App| {
            let _ = ctx.run(Default::default(), |ctx| app.shell_overlays(ctx, None));
        };
        settle(&mut app);
        app.tab = Tab::Champions;
        settle(&mut app);
        app.show_champion(1);
        settle(&mut app);
        app.go_back();
        assert!(app.place() == (Tab::Champions, None));
        settle(&mut app);
        app.go_back();
        assert!(app.place() == (Tab::ChampSelect, None));
        settle(&mut app);
        assert!(app.shell.back.is_empty());
        assert_eq!(app.search_for("odds"), vec![Hit::Page(Tab::Lab, lab::ODDS)]);
    }
}
