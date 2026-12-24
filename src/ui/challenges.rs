use super::*;
use crate::challenges::{self, Challenge, Snapshot, ROOT};
use crate::facts::thousands;

const GOD: &str = "ARAM God";

fn level_color(level: &str) -> Color32 {
    match level {
        "IRON" => Color32::from_rgb(0x8a, 0x8f, 0x96),
        "BRONZE" => Color32::from_rgb(0xc0, 0x84, 0x57),
        "SILVER" => Color32::from_rgb(0xb8, 0xc2, 0xcc),
        "GOLD" => Color32::from_rgb(0xf0, 0xbe, 0x4a),
        "PLATINUM" => Color32::from_rgb(0x4f, 0xc8, 0xb4),
        "DIAMOND" => Color32::from_rgb(0x6a, 0xa8, 0xff),
        "MASTER" => Color32::from_rgb(0xc4, 0x7c, 0xff),
        "GRANDMASTER" => Color32::from_rgb(0xff, 0x66, 0x66),
        "CHALLENGER" => Color32::from_rgb(0xff, 0xd8, 0x7a),
        _ => FAINT,
    }
}
fn level_name(level: &str) -> String {
    if level.is_empty() || level == "NONE" {
        return "Unranked".into();
    }
    let mut c = level.chars();
    c.next().map(|f| f.to_string() + &c.as_str().to_lowercase()).unwrap_or_default()
}
fn amount(v: f64) -> String {
    if v.fract().abs() > 1e-6 {
        format!("{v:.1}")
    } else {
        thousands(v.max(0.0) as u64)
    }
}
fn pill(ui: &Ui, pos: egui::Pos2, level: &str) -> f32 {
    let color = level_color(level);
    paint_pill(ui, pos, &level_name(level), semi(12.0), CARD, color)
}
fn progress_text(c: &Challenge) -> (String, String) {
    if c.maxed() {
        (amount(c.value), "Highest level".into())
    } else {
        (format!("{} / {}", amount(c.value), amount(c.next_threshold)), format!("to {}", level_name(&c.next_level)))
    }
}

/// A challenge in two lines and a bar, for the Home page.
pub(super) fn small_goal(ui: &mut Ui, c: &Challenge) {
    let (all, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.), Sense::hover());
    ui.painter().add(art::level(ui.ctx(), pos2(all.left() + 20., all.center().y + 3.), &c.next_level, 44.));
    let r = all.with_min_x(all.left() + 50.);
    let (value, next) = progress_text(c);
    let v = text_at(ui, r.right_top() + vec2(0., 2.), Align2::RIGHT_TOP, &value, semi(13.), TEXT);
    clipped_text(ui, r.min + vec2(0., 1.), &c.name, semi(14.), TEXT, v.left() - r.left() - 10.);
    clipped_text(ui, r.min + vec2(0., 20.), &c.description, reg(12.5), DIM, r.width());
    let track = Rect::from_min_size(r.min + vec2(0., 40.), vec2(r.width(), 4.));
    progress_bar(ui, track, c.progress().unwrap_or_default(), level_color(&c.next_level));
    resp.on_hover_text(format!("{}\n{}\n{value} {next}", c.name, c.description));
}

/// One challenge: name and description on the left; level, progress bar and numbers on the right.
/// `open` is set for challenges with a champion list; returns true when the row was clicked.
fn challenge_row(ui: &mut Ui, c: &Challenge, open: Option<bool>) -> bool {
    let (r, mut resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), 68.), if open.is_some() { Sense::click() } else { Sense::hover() });
    if open.is_some() {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let selected = open == Some(true);
    ui.painter().rect_filled(r, ROUND, if selected || resp.hovered() && open.is_some() { CARD_HI } else { CARD });
    let ink = level_color(if c.maxed() { &c.level } else { &c.next_level });
    let mid = r.center().y;
    // from the badge it has to the next one
    let badge = |x: f32, level: &str, high: f32| ui.painter().add(art::level(ui.ctx(), pos2(x, mid + high * 0.08), level, high));
    if ui.is_rect_visible(r) {
        badge(r.left() + 36., &c.level, 58.);
        if !c.maxed() {
            badge(r.right() - 33., &c.next_level, 50.);
        }
    }
    let x = r.right() - (r.width() * 0.43).clamp(386., 540.);
    let start = r.min + vec2(72., 11.);
    let width = x - start.x - 12.;
    let name = clipped_text(ui, start, &c.name, semi(16.), TEXT, width - if open.is_some() { 122. } else { 0. });
    if open.is_some() {
        paint_pill(
            ui,
            pos2(name.right() + 9., name.center().y),
            if selected { "Hide champions" } else { "Show champions" },
            semi(12.),
            Color32::TRANSPARENT,
            ACCENT,
        );
    }
    clipped_text(ui, start + vec2(0., 25.), &c.description, reg(13.), DIM, width);
    pill(ui, pos2(x, mid), &c.level);
    let left = x + 100.;
    let right = r.right() - if c.maxed() { 18. } else { 66. };
    let (value, next) = progress_text(c);
    let label = if c.maxed() || c.reverse { next } else { format!("{} left {next}", amount(c.next_threshold - c.value)) };
    let label = if ui.painter().layout_no_wrap(format!("{value}   {label}"), semi(13.), TEXT).size().x > right - left {
        progress_text(c).1
    } else {
        label
    };
    let target = text_at(ui, pos2(right, r.top() + 15.), Align2::RIGHT_TOP, &label, semi(12.5), ink);
    clipped_text(ui, pos2(left, r.top() + 15.), &value, semi(13.), TEXT, target.left() - left - 6.);
    if let Some(frac) = c.progress() {
        progress_bar(ui, Rect::from_min_size(pos2(left, mid + 8.), vec2(right - left, 7.)), frac, ink);
    } else {
        text_at(
            ui,
            pos2(left, mid + 3.),
            Align2::LEFT_TOP,
            if c.reverse { "Lower is better" } else { "Progress unavailable" },
            reg(12.),
            DIM,
        );
    }
    let mut tip = format!("{}\n{}\n{value}", c.name, c.description);
    if c.percentile > 0. && !c.capstone {
        tip += &format!("\nTop {:.1}% of players", c.percentile);
    }
    resp.on_hover_text(tip).clicked()
}
#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum ListShow {
    #[default]
    All,
    Left,
    Done,
}

fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The champions still to do, then the ones done, for a one-per-champion challenge.
/// `search` and `show` narrow the lists; while searching, matches are named.
fn champion_lists(ui: &mut Ui, images: &mut Images, meta: Option<&Meta>, c: &Challenge, search: &mut String, show: &mut ListShow) {
    egui::Frame::none().inner_margin(Margin { left: 28.0, right: 10.0, top: 4.0, bottom: 12.0 }).show(ui, |ui| {
        let Some(meta) = meta else {
            ui.label(
                RichText::new(format!("{} champions done. The list appears once the Mayhem data has loaded.", c.completed_ids.len()))
                    .color(DIM),
            );
            return;
        };
        let (done, left) = c.champions(meta.champs.keys().filter_map(|k| k.parse().ok()));
        if done.is_empty() && c.value >= 1.0 {
            ui.label(
                RichText::new("The League client hasn't said which champions are done yet. Press Refresh with League open.")
                    .color(DIM),
            );
            return;
        }
        ui.horizontal(|ui| {
            search_box(ui, search, "Search champions", 220.);
            let (l, d) = (format!("{} left", left.len()), format!("{} done", done.len()));
            segmented(ui, show, &[(ListShow::All, "All"), (ListShow::Left, &l), (ListShow::Done, &d)]);
        });
        ui.add_space(4.0);
        let needle = plain(search);
        let mut shown = 0;
        let mut group = |ui: &mut Ui, title: &str, color: Color32, ids: &[u32], dim: bool| {
            let mut rows: Vec<(String, String)> = ids
                .iter()
                .filter_map(|id| match meta.champs.get(&id.to_string()) {
                    Some(i) => (needle.is_empty() || plain(&i.name_en).contains(&needle) || plain(&i.alias).contains(&needle))
                        .then(|| (i.name_en.clone(), i.image.clone())),
                    None => needle.is_empty().then(|| (format!("Champion {id}"), String::new())),
                })
                .collect();
            if rows.is_empty() {
                return;
            }
            rows.sort();
            shown += rows.len();
            let count =
                if needle.is_empty() { format!("{} {title}", ids.len()) } else { format!("{} of {} {title}", rows.len(), ids.len()) };
            ui.label(RichText::new(count).font(semi(13.0)).color(color));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for (name, image) in rows {
                    // Named chips while searching; bare icons otherwise.
                    let name_w = if needle.is_empty() {
                        0.0
                    } else {
                        ui.fonts(|f| f.layout_no_wrap(name.clone(), semi(13.0), TEXT).size().x) + 16.0
                    };
                    let (rect, resp) = ui.allocate_exact_size(vec2(36.0 + name_w, 36.0), Sense::hover());
                    if name_w > 0.0 {
                        ui.painter().rect_filled(rect, Rounding::same(5.0), CARD);
                        text_at(
                            ui,
                            pos2(rect.left() + 44.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            &name,
                            semi(13.0),
                            if dim { DIM } else { TEXT },
                        );
                    }
                    let icon = Rect::from_min_size(rect.min, vec2(36.0, 36.0));
                    match images.get(ui.ctx(), &image).filter(|_| !image.is_empty()) {
                        Some(tex) => {
                            let tint = if dim { Color32::from_gray(80) } else { Color32::WHITE };
                            egui::Image::new(egui::load::SizedTexture::new(tex, icon.size()))
                                .rounding(5.0)
                                .tint(tint)
                                .paint_at(ui, icon);
                        }
                        None => paint_icon(ui, icon, None, 5.0),
                    }
                    if dim {
                        text_at(ui, icon.right_bottom() - vec2(3.0, 2.0), Align2::RIGHT_BOTTOM, "✓", semi(13.0), GOOD);
                    }
                    resp.on_hover_text(format!("{name}, {}", if dim { "done" } else { "still to do" }));
                }
            });
            ui.add_space(6.0);
        };
        if *show != ListShow::Done {
            if left.is_empty() {
                ui.label(RichText::new("Every champion done").font(semi(13.0)).color(GOOD));
            } else {
                group(ui, "left", TEXT, &left, false);
            }
        }
        if *show != ListShow::Left {
            group(ui, "done", GOOD, &done, true);
        }
        if shown == 0 && !needle.is_empty() {
            ui.label(RichText::new(format!("No champions match \"{}\".", search.trim())).color(DIM));
        }
    });
}

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, Hash)]
enum View {
    #[default]
    Closest,
    Aram,
    Category(u64),
    Champions,
    Other,
    Titles,
}
#[derive(Default)]
pub(super) struct Goals {
    view: View,
    search: String,
    unfinished: bool,
}

impl Goals {
    fn visible(&self, c: &Challenge, q: &str) -> bool {
        (!self.unfinished || !c.maxed()) && (q.is_empty() || plain(&c.name).contains(q) || plain(&c.description).contains(q))
    }

    fn rows<'a>(&self, snap: &'a Snapshot) -> Vec<&'a Challenge> {
        let mut rows: Vec<_> = match self.view {
            View::Closest => snap.closest(snap.challenges.len()),
            View::Category(id) => snap.children(id).collect(),
            View::Aram => snap.challenges.iter().filter(|c| !c.capstone).chain(&snap.other_aram).collect(),
            View::Champions => snap
                .challenges
                .iter()
                .chain(&snap.other_aram)
                .chain(&snap.any_mode)
                .filter(|c| !c.capstone && c.per_champion())
                .collect(),
            View::Other => snap.any_mode.iter().collect(),
            View::Titles => vec![],
        };
        let q = plain(&self.search);
        rows.retain(|c| self.visible(c, &q));
        rows
    }
}

/// How wide the slab with the badge is, and how much less at its foot.
const SLAB: f32 = 140.;
const SLANT: f32 = 14.;

/// The badge of a level with its light, down the left side of a card.
fn slab(ui: &Ui, card: Rect, level: &str) {
    let ink = level_color(level);
    let slant = |p: egui::Pos2| if p.x > card.left() + SLAB / 2. { p - vec2(SLANT * (p.y - card.top()) / card.height(), 0.) } else { p };
    let edge: Vec<_> = outline(card.with_max_x(card.left() + SLAB), [ROUND, 0., 0., ROUND]).into_iter().map(slant).collect();
    let middle = pos2(card.left() + SLAB / 2. - 5., card.top() + card.height() * 0.58);
    ui.painter().add(egui::Shape::convex_polygon(edge.clone(), CARD.lerp_to_gamma(ink, 0.17), Stroke::NONE));
    ui.painter().add(rays(middle, &edge, CARD.lerp_to_gamma(ink, 0.32), 0.25));
    let badge = art::level(ui.ctx(), middle, level, card.height() * 0.94);
    ui.painter().add(art::landing(badge, middle, since_opened(ui.ctx(), 0.04, 0.2)));
}

fn hero(ui: &mut Ui, snap: &Snapshot, root: &Challenge, goals: &mut Goals) {
    let god = snap_title_level(root);
    let earned = root.has(god);
    let need = root.threshold(god).filter(|v| *v > 0.);
    let ink = if earned { GOOD } else { level_color(god) };
    let groups: Vec<_> = snap.children(ROOT).collect();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 116.), Sense::hover());
    let left = if groups.is_empty() { r.width() } else { (r.width() * 0.34).max(327.) };
    let main = Rect::from_min_size(r.min, vec2(left, r.height()));
    ui.painter().rect_filled(main, ROUND, CARD);
    slab(ui, main, god);
    let title = if earned && snap.equipped_title == GOD {
        "ARAM God, equipped"
    } else if earned {
        "ARAM God, earned"
    } else {
        GOD
    };
    let details = if earned {
        format!("{} points", amount(root.value))
    } else {
        need.map(|n| format!("{} / {} points", amount(root.value), amount(n)))
            .unwrap_or_else(|| format!("{} points", amount(root.value)))
    };
    let note = if earned {
        level_name(&root.level)
    } else {
        need.map(|n| format!("{} more for {}", amount(n - root.value), level_name(god)))
            .unwrap_or_else(|| format!("Reach {}", level_name(god)))
    };
    let (x, w) = (SLAB + 14., left - SLAB - 30.);
    for (y, text, font, color) in [
        (11., title, heavy(size_for(ui, title, 24., w)), ink),
        (43., details.as_str(), semi(15.), TEXT),
        (64., note.as_str(), reg(13.), DIM),
    ] {
        clipped_text(ui, r.min + vec2(x, y), text, font, color, w);
    }
    if let Some(part) = if earned { Some(1.) } else { need.map(|v| root.value / v) } {
        progress_bar(ui, Rect::from_min_size(r.min + vec2(x, 93.), vec2(w, 7.)), part, ink);
    }
    let mut tooltip =
        format!("{} · {}\nReach {} by levelling up the ARAM categories.", root.name, level_name(&root.level), level_name(god));
    if root.percentile > 0. {
        tooltip += &format!("\nTop {:.1}% of players", root.percentile);
    }
    ui.interact(main, ui.id().with("title-progress"), Sense::hover()).on_hover_text(tooltip);
    if groups.is_empty() {
        return;
    }
    let step = (r.width() - left) / groups.len() as f32;
    for (i, c) in groups.iter().enumerate() {
        let tile = Rect::from_min_size(r.min + vec2(left + step * i as f32 + 10., 0.), vec2(step - 10., r.height()));
        let resp = ui.interact(tile, ui.id().with(("category", c.id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let active = goals.view == View::Category(c.id);
        let ink = level_color(&c.level);
        ui.painter().rect_filled(tile, ROUND, if resp.hovered() || active { CARD_HI } else { CARD });
        if active {
            ui.painter().rect_stroke(tile.shrink(1.), ROUND, Stroke::new(2_f32, ACCENT));
        }
        let start = tile.min + vec2(14., 13.);
        let width = tile.width() - 28.;
        let high = (tile.width() * 0.36).min(84.);
        let middle = pos2(tile.right() - high * 0.55 - 6., tile.top() + 54.);
        ui.painter().add(art::landing(art::level(ui.ctx(), middle, &c.level, high), middle, since_opened(ui.ctx(), 0.08 + 0.04 * i as f32, 0.24 + 0.04 * i as f32)));
        clipped_text(ui, start, &c.name, semi(16.), TEXT, width);
        text_at(ui, start + vec2(0., 36.), Align2::LEFT_CENTER, &level_name(&c.level), semi(13.), ink);
        let (value, next) = progress_text(c);
        let target = if c.maxed() { value.clone() } else { format!("{value} {next}") };
        // beside the badge there may only be room for the numbers
        let room = middle.x - high * 0.55 - start.x;
        let fits = ui.painter().layout_no_wrap(target.clone(), semi(12.5), DIM).size().x <= room;
        clipped_text(ui, start + vec2(0., 54.), if fits { &target } else { &value }, semi(12.5), DIM, room);
        if let Some(progress) = c.progress() {
            progress_bar(ui, Rect::from_min_size(start + vec2(0., 81.), vec2(width, 6.)), progress, ink);
        }
        if resp.clicked() {
            goals.view = if active { View::Closest } else { View::Category(c.id) };
            goals.search.clear();
        }
        resp.on_hover_text(format!("{}: {value} points {next}\nShow the challenges in this category", c.name));
    }
}
fn snap_title_level(root: &Challenge) -> &str {
    root.titles.iter().find(|t| t.name == GOD).map(|t| t.level.as_str()).unwrap_or("MASTER")
}

fn titles(ui: &mut Ui, snap: &Snapshot) {
    let mut titles = snap.titles();
    titles.sort_by_key(|(c, t)| (!c.has(&t.level), t.name != snap.equipped_title));
    if titles.is_empty() {
        ui.label("League has not reported any titles.");
        return;
    }
    let n = if ui.available_width() > 1120. { 3 } else { 2 };
    for row in titles.chunks(n) {
        split(ui, 10., &vec![1.; n], |cols| {
            for (ui, (c, t)) in cols.iter_mut().zip(row) {
                let earned = c.has(&t.level);
                let color = if earned { GOOD } else { level_color(&t.level) };
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 108.), Sense::hover());
                ui.painter().rect_filled(r, ROUND, CARD);
                if ui.is_rect_visible(r) {
                    ui.painter().add(art::level(ui.ctx(), r.right_top() + vec2(-48., 50.), &t.level, 74.));
                }
                let status = if t.name == snap.equipped_title {
                    "Equipped"
                } else if earned {
                    "Earned"
                } else {
                    "Locked"
                };
                let pos = r.min + vec2(16., 12.);
                text_at(ui, pos, Align2::LEFT_TOP, status, semi(12.5), color);
                clipped_text(ui, pos + vec2(0., 19.), &t.name, heavy(19.), TEXT, r.width() - 112.);
                let need = c.threshold(&t.level).filter(|v| *v > 0.);
                let gap =
                    need.filter(|_| !earned && !c.reverse).map(|v| format!(", {} left", amount(v - c.value))).unwrap_or_default();
                clipped_text(
                    ui,
                    pos + vec2(0., 49.),
                    &format!("{}: {}{gap}", c.name, level_name(&t.level)),
                    reg(13.),
                    DIM,
                    r.width() - 112.,
                );
                if earned || (!c.reverse && need.is_some()) {
                    progress_bar(
                        ui,
                        Rect::from_min_size(pos + vec2(0., 78.), vec2(r.width() - 32., 6.)),
                        if earned { 1. } else { c.value / need.unwrap_or(1.) },
                        color,
                    );
                }
            }
        });
    }
}
/// A missing completion list is different from a champion that still needs a win.
#[derive(PartialEq, Eq, Debug, Clone, Copy)]
enum GoalState {
    Open,
    Complete,
    Unknown,
    Ineligible,
}

impl GoalState {
    fn label(self) -> (&'static str, Color32) {
        match self {
            Self::Open => ("To do", TEXT),
            Self::Complete => ("Done", GOOD),
            Self::Unknown => ("Unsynced", WARN),
            Self::Ineligible => ("Ineligible", FAINT),
        }
    }
}

fn state(c: &Challenge, cid: u32) -> GoalState {
    if !c.available_ids.is_empty() && !c.available_ids.contains(&cid) {
        GoalState::Ineligible
    } else if c.completed_ids.contains(&cid) {
        GoalState::Complete
    } else if c.completed_ids.is_empty() && c.value >= 1. {
        GoalState::Unknown
    } else {
        GoalState::Open
    }
}

fn champion_goals(snap: &Snapshot) -> impl Iterator<Item = &Challenge> {
    snap.challenges.iter().chain(&snap.other_aram).chain(&snap.any_mode).filter(|c| c.per_champion() && !c.capstone)
}

pub(super) fn available(snap: &Snapshot, cid: u32, focus: Option<u64>) -> usize {
    snap.for_champion(cid)
        .iter()
        .filter(|(c, done)| !*done && focus.is_none_or(|id| id == c.id) && state(c, cid) == GoalState::Open)
        .count()
}

fn ordered(snap: &Snapshot, cid: u32, focus: Option<u64>) -> Vec<(&Challenge, GoalState)> {
    let mut rows: Vec<_> =
        champion_goals(snap).map(|c| (c, state(c, cid))).filter(|(c, s)| *s != GoalState::Ineligible || Some(c.id) == focus).collect();
    rows.sort_by(|(a, x), (b, y)| {
        let key = |c: &Challenge, s: &GoalState| {
            (
                Some(c.id) != focus,
                match s {
                    GoalState::Open => 0,
                    GoalState::Unknown => 1,
                    GoalState::Complete => 2,
                    GoalState::Ineligible => 3,
                },
                c.maxed(),
            )
        };
        key(a, x).cmp(&key(b, y)).then_with(|| b.progress().unwrap_or_default().total_cmp(&a.progress().unwrap_or_default()))
    });
    rows
}

impl App {
    /// The board previews the hovered champion without changing the build or swapping.
    pub(super) fn pick_board(&mut self, ui: &mut Ui, meta: &Meta, cid: u32) {
        if !self.cfg.show_champion_challenges || cid == 0 {
            return;
        }
        let Some(snap) = self.challenges.as_ref() else { return };
        if champion_goals(snap).next().is_none() {
            return;
        }
        let focus = &mut self.tracked_challenge;
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Goals on {}", meta.champ_name(cid))).font(heavy(18.)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let selected = champion_goals(snap).find(|c| Some(c.id) == *focus).map_or("All champion goals", |c| c.name.as_str());
                dropdown(ui, "pick-goal", selected, 218., |ui| {
                    ui.selectable_value(focus, None, "All champion goals");
                    for c in champion_goals(snap) {
                        ui.selectable_value(focus, Some(c.id), &c.name).on_hover_text(&c.description);
                    }
                })
                .on_hover_text("Follow one goal across your pick and the bench");
            });
        });
        let rows = ordered(snap, cid, *focus);
        if rows.is_empty() {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.), Sense::hover());
            text_at(ui, r.left_top(), Align2::LEFT_TOP, "No champion goals apply to this pick.", reg(13.), DIM);
            return;
        }
        let count = if ui.available_width() < 760. { 2 } else { 3 };
        split(ui, 10., &vec![1.; count], |cols| {
            for (ui, (c, s)) in cols.iter_mut().zip(&rows) {
                let (label, color) = s.label();
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 58.), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.clicked() {
                    *focus = if *focus == Some(c.id) { None } else { Some(c.id) };
                }
                ui.painter().rect_filled(r, ROUND, if resp.hovered() { CARD_HI } else { CARD });
                if Some(c.id) == *focus {
                    ui.painter().rect_stroke(r.shrink(1.), ROUND, Stroke::new(2_f32, ACCENT));
                }
                let a = r.min + vec2(12., 7.);
                clipped_text(ui, a, &c.name, semi(13.5), TEXT, r.width() - 24.);
                let tag = text_at(ui, a + vec2(0., 20.), Align2::LEFT_TOP, label, semi(12.5), color);
                let (v, next) = progress_text(c);
                let stats = if c.maxed() { v.clone() } else { format!("{v} {next}") };
                clipped_text(ui, pos2(tag.right() + 9., a.y + 20.), &stats, reg(12.5), DIM, r.right() - tag.right() - 20.);
                if let Some(frac) = c.progress() {
                    progress_bar(ui, Rect::from_min_size(a + vec2(0., 41.), vec2(r.width() - 24., 4.)), frac, level_color(&c.next_level));
                }
                resp.on_hover_text(format!("{}\n{}\n{v} {next}\nClick to follow it across the bench", c.name, c.description));
            }
        });
        ui.add_space(12.);
    }

    pub(super) fn picker_row(
        &mut self,
        ui: &mut Ui,
        meta: &Meta,
        cid: u32,
        own: bool,
        extra: Option<(String, Color32)>,
        reasons: &str,
    ) -> egui::Response {
        let enabled = self.cfg.show_champion_challenges;
        let focus = self.tracked_challenge.filter(|_| enabled);
        let rows = self.challenges.as_ref().filter(|_| enabled).map(|s| ordered(s, cid, focus)).unwrap_or_default();
        let Some(info) = meta.champs.get(&cid.to_string()) else {
            return button_if(ui, !own, format!("Champion #{cid}"));
        };
        let rating = champion_rating(info, &self.cfg);
        let (r, resp) = ui.allocate_exact_size(
            vec2(ui.available_width() - 8., if rows.is_empty() { 48. } else { 62. }),
            if own { Sense::hover() } else { Sense::click() },
        );
        let resp = if own { resp } else { resp.on_hover_cursor(egui::CursorIcon::PointingHand) };
        if resp.hovered() {
            self.preview_champ = Some(cid);
            self.mark.over(rating.mood());
        }
        ui.painter().rect_filled(r, ROUND, if own || resp.hovered() { CARD_HI } else { CARD });
        let side = (r.height() - 14.).min(46.);
        paint_icon(
            ui,
            Rect::from_center_size(pos2(r.left() + 9. + side / 2., r.center().y), vec2(side, side)),
            self.images.get(ui.ctx(), &info.image),
            INNER,
        );
        let start = r.left() + side + 18.;
        let y = if rows.is_empty() { r.center().y } else { r.top() + 18. };
        let mut right = r.right() - 10.;
        if let Some((text, color)) = extra {
            right = text_at(ui, pos2(right, y), Align2::RIGHT_CENTER, &text, semi(12.5), color).left() - 10.;
        }
        let wr = text_at(ui, pos2(right, y), Align2::RIGHT_CENTER, &pct(rating.wr), reg(12.5), DIM);
        tier_until(ui, pos2(wr.left() - 9., y), rating.tier, 18.);
        clipped_text(ui, pos2(start, y - 10.), &info.name_en, semi(15.), TEXT, wr.left() - start - 40.);
        if let Some((c, s)) = rows.first() {
            let open = rows.iter().filter(|(_, s)| *s == GoalState::Open).count();
            let done = rows.iter().filter(|(_, s)| *s == GoalState::Complete).count();
            let (label, color) = if focus.is_some() {
                (s.label().0.to_owned(), s.label().1)
            } else if open > 0 {
                (format!("{open} to do"), TEXT)
            } else if done == rows.len() {
                ("All done".into(), GOOD)
            } else {
                ("Unsynced".into(), WARN)
            };
            let p = pos2(start, r.top() + 42.);
            let width = text_at(ui, p, Align2::LEFT_CENTER, &label, semi(12.5), color).width();
            let sub = if focus.is_none() && done == rows.len() { format!("{done} completed") } else { c.name.clone() };
            clipped_text(ui, p + vec2(width + 8., -8.), &sub, reg(12.5), DIM, r.right() - start - width - 18.);
        }
        // Anchor the tooltip beside the bench. Keep the original hit box for swaps.
        let mut tip = resp.clone();
        tip.rect = Rect::from_min_size(pos2(r.right() + 48., r.top().max(200.)), egui::Vec2::ZERO);
        tip.on_hover_ui(|ui| {
            ui.set_max_width(375.);
            ui.label(RichText::new(&info.name_en).font(semi(18.)).color(TEXT));
            if !rows.is_empty() {
                for (c, s) in &rows {
                    let (label, color) = s.label();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(label).font(semi(13.)).color(color));
                        ui.strong(&c.name);
                        ui.small(progress_text(c).0);
                    });
                    if *s == GoalState::Open {
                        ui.label(RichText::new(&c.description).font(reg(12.)).color(DIM));
                    }
                }
                ui.separator();
            }
            ui.small(reasons);
            if !own {
                ui.colored_label(ACCENT, "Click to swap to this champion");
            }
        });
        resp
    }
}
impl App {
    /// Load the saved challenge progress for the current account when it has changed.
    pub(super) fn load_challenges(&mut self) {
        let (account, revision) = {
            let s = self.shared.read().unwrap();
            (s.history_account.clone(), s.history_revision)
        };
        let dir = crate::config::data_dir().join("history");
        let account = if account.is_empty() { crate::history::last_account(&dir).unwrap_or_default() } else { account };
        if self.challenges_key.0 != account {
            self.tracked_challenge = None;
            self.challenges_open.clear();
            self.challenges_search.clear();
            self.challenges_show = ListShow::default();
            self.goals = Goals::default();
        }
        if self.challenges_key != (account.clone(), revision) {
            self.challenges_key = (account.clone(), revision);
            self.challenges = if account.is_empty() { None } else { challenges::load(&dir, &account) };
            if !self.challenges.as_ref().is_some_and(|s| champion_goals(s).any(|c| Some(c.id) == self.tracked_challenge)) {
                self.tracked_challenge = None;
            }
        }
    }

    /// A challenge row; one-per-champion challenges open to show the champions done and left.
    fn challenge_entry(&mut self, ui: &mut Ui, meta: Option<&Meta>, c: &Challenge) {
        if !c.per_champion() {
            challenge_row(ui, c, None);
            return;
        }
        let open = self.challenges_open.contains(&c.id);
        if challenge_row(ui, c, Some(open)) {
            if open {
                self.challenges_open.remove(&c.id);
            } else {
                self.challenges_open.insert(c.id);
            }
        } else if open {
            champion_lists(ui, &mut self.images, meta, c, &mut self.challenges_search, &mut self.challenges_show);
        }
    }

    pub(super) fn tab_challenges(&mut self, ctx: &egui::Context, meta: Option<&Meta>) {
        let client = self.shared.read().unwrap().client;
        self.load_challenges();
        page(ctx, |ui| {
            let status = self
                .challenges
                .as_ref()
                .map(|snap| {
                    let mins = crate::collection::now_ms().saturating_sub(snap.fetched_ms) / 60_000;
                    let when = match mins {
                        0 => "just now".into(),
                        1..=59 => format!("{mins}m ago"),
                        60..=1439 => format!("{}h ago", mins / 60),
                        _ => format!("{}d ago", mins / 1440),
                    };
                    format!("Updated {when}")
                })
                .unwrap_or_default();
            if data_heading(ui, "Challenges", &status) {
                let _ = self.tx.send(Msg::Ui(UiCmd::SyncHistory));
            }
            let Some(snap) = self.challenges.clone() else {
                empty_state(
                    ui,
                    None,
                    "Your ARAM challenges",
                    if client == Client::NotRunning {
                        "Open League to load your title progress and champion checklists."
                    } else {
                        "Loading your latest ARAM progress from League…"
                    },
                );
                return;
            };
            ui.add_space(8.);
            if let Some(root) = snap.get(ROOT) {
                hero(ui, &snap, root, &mut self.goals);
            }
            ui.add_space(8.);
            let earned = snap.titles().iter().filter(|(c, t)| c.has(&t.level)).count();
            let titles_label = format!("Titles {earned}/{}", snap.titles().len());
            ui.horizontal(|ui| {
                let views = [
                    (View::Closest, "Closest"),
                    (View::Aram, "All ARAM"),
                    (View::Champions, "By champion"),
                    (View::Other, "Any mode"),
                    (View::Titles, titles_label.as_str()),
                ];
                if segmented(ui, &mut self.goals.view, &views) {
                    self.goals.search.clear();
                }
                if self.goals.view != View::Titles {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.goals.view != View::Closest {
                            segmented(ui, &mut self.goals.unfinished, &[(false, "All"), (true, "Unfinished")]);
                        }
                        let w = ui.available_width().clamp(120., 230.);
                        search_box(ui, &mut self.goals.search, "Find a challenge", w);
                    });
                }
            });
            ui.add_space(6.);
            let view = self.goals.view;
            let heading = match view {
                View::Closest => "Closest to the next level",
                View::Aram => "All ARAM challenges",
                View::Champions => "Once per champion",
                View::Other => "Any mode",
                View::Titles => "ARAM titles",
                View::Category(id) => snap.get(id).map(|c| c.name.as_str()).unwrap_or("ARAM"),
            };
            let rows = self.goals.rows(&snap);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(heading).font(heavy(18.)));
                ui.colored_label(DIM, match view {
                    View::Champions => "Click one to see which champions are left",
                    View::Closest => "Ranked by progress towards the next tier",
                    View::Other => "These don't count towards ARAM God",
                    View::Titles => "Reach the listed tier to earn each one",
                    _ => "",
                });
            });
            let id = ui.id().with(("challenge-scroll", view));
            let mut scroll = ScrollArea::vertical().id_salt(id).auto_shrink([false, false]);
            let filter = (self.goals.search.clone(), self.goals.unfinished);
            if ui.data_mut(|d| d.get_temp::<(String, bool)>(id).as_ref() != Some(&filter)) {
                ui.data_mut(|d| d.insert_temp(id, filter));
                scroll = scroll.vertical_scroll_offset(0.);
            }
            at_the_edge(ui, |ui, inside| {
                scroll.show(ui, |ui| {
                    inside(ui);
                    if view == View::Titles {
                        titles(ui, &snap);
                        return;
                    }
                    if rows.is_empty() {
                        ui.colored_label(DIM, "No challenges in this selection.");
                        if !self.goals.search.is_empty() || self.goals.unfinished {
                            if button(ui, "Clear filters").clicked() {
                                self.goals.search.clear();
                                self.goals.unfinished = false;
                            }
                        } else if button(ui, "Browse all ARAM challenges").clicked() {
                            self.goals.view = View::Aram;
                        }
                        return;
                    }
                    let mut section = String::new();
                    for c in rows {
                        let group = match view {
                            View::Aram if snap.other_aram.contains(c) => "Other ARAM, outside ARAM Authority",
                            View::Aram => snap.get(c.parent).map(|p| p.name.as_str()).unwrap_or("ARAM"),
                            View::Other => match c.parent_name.as_str() {
                                "Guru" => "Champion mastery",
                                "Virtuoso" => "Mastery by class",
                                "" => "Account",
                                name => name,
                            },
                            View::Champions if snap.any_mode.contains(c) => "Any mode",
                            View::Champions => "ARAM",
                            _ => "",
                        };
                        if section != group {
                            section = group.into();
                            ui.add_space(6.);
                            ui.label(RichText::new(group).font(semi(14.)).color(DIM));
                        }
                        ui.push_id(c.id, |ui| self.challenge_entry(ui, meta, c));
                    }
                    ui.colored_label(FAINT, "Grandmaster and Challenger cut-offs move with the ladder. Values come from the League client.");
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goal(id: u64) -> Challenge {
        Challenge {
            id,
            name: format!("Goal {id}"),
            id_list_type: "CHAMPION".into(),
            next_level: "GOLD".into(),
            value: 4.,
            next_threshold: 5.,
            completed_ids: vec![2],
            ..Default::default()
        }
    }

    #[test]
    fn picker_respects_focus_and_does_not_infer_unreported_completions() {
        let limited = Challenge { available_ids: vec![2, 3], ..goal(2) };
        let unknown = Challenge { completed_ids: vec![], ..goal(3) };
        let snap = Snapshot { challenges: vec![goal(1), limited, unknown], ..Default::default() };
        assert_eq!(available(&snap, 1, None), 1);
        assert_eq!(available(&snap, 1, Some(2)), 0);
        assert_eq!(available(&snap, 3, Some(2)), 1);
        assert_eq!(ordered(&snap, 1, Some(2))[0].1, GoalState::Ineligible);
        assert_eq!(ordered(&snap, 1, Some(3))[0].1, GoalState::Unknown);
        assert_eq!(ordered(&snap, 2, Some(1))[0].1, GoalState::Complete);
    }

    #[test]
    fn challenge_views_keep_class_and_reverse_goals_searchable() {
        let snap = Snapshot {
            challenges: vec![goal(1), Challenge { reverse: true, ..goal(2) }, Challenge { next_threshold: 0., ..goal(3) }],
            any_mode: vec![goal(4)],
            ..Default::default()
        };
        let mut goals = Goals::default();
        assert_eq!(goals.rows(&snap).len(), 1);
        goals.view = View::Champions;
        assert_eq!(goals.rows(&snap).len(), 4);
        goals.unfinished = true;
        assert_eq!(goals.rows(&snap).len(), 3);
        goals.search = "Goal-2".into();
        assert_eq!(goals.rows(&snap)[0].id, 2);
    }

    #[test]
    fn hovering_previews_and_only_a_bench_click_requests_a_swap() {
        let ctx = egui::Context::default();
        setup(&ctx);
        let cfg = Config { bench_mode: "Challenges".into(), ..Default::default() };
        let data = Data::new(&cfg.data_url, cfg.cache_hours);
        let (tx, rx) = std::sync::mpsc::channel();
        let mut app = App::new(cfg, data, Default::default(), tx);
        let account = "b".repeat(64);
        app.shared.write().unwrap().history_account = account.clone();
        app.history_key = (account.clone(), 0);
        app.challenges_key = (account, 0);
        app.challenges = Some(Snapshot { challenges: vec![goal(1)], ..Default::default() });
        let mut meta = Meta::default();
        for id in [1, 2] {
            meta.champs.entry(id.to_string()).or_default().name_en = format!("Champion {id}");
        }
        let meta = Arc::new(meta);
        let session = ChampSelectState { my_champ: 2, bench: vec![1], teammates: vec![], bench_enabled: true, rerolls: None, trades: vec![] };
        let preview = std::cell::Cell::new(None);
        let mut draw = |ctx: &egui::Context| {
            app.preview_champ = None;
            egui::SidePanel::left("picker").exact_width(372.).show(ctx, |ui| app.champ_select_side(ui, &meta, &session));
            egui::CentralPanel::default().show(ctx, |ui| app.pick_board(ui, &meta, app.preview_champ.unwrap_or(2)));
            preview.set(app.preview_champ);
        };
        let size = vec2(980., 620.);
        hover_text(&ctx, size, "Champion 1", &mut draw);
        assert_eq!(preview.get(), Some(1));
        assert!(rx.try_recv().is_err());
        click_text(&ctx, size, "Champion 1", &mut draw);
        assert!(matches!(rx.try_recv(), Ok(Msg::Ui(UiCmd::SwapBench(1)))));
        assert!(rx.try_recv().is_err());
        click_text(&ctx, size, "To do", &mut draw);
        assert_eq!(app.tracked_challenge, Some(1));
    }
}
