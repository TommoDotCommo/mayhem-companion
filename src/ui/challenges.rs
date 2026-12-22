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
    paint_pill(ui, pos, &level_name(level), semi(12.0), PANEL, color)
}
fn bar(ui: &Ui, rect: Rect, frac: f64, color: Color32) {
    ui.painter().rect_filled(rect, Rounding::same(rect.height() / 2.0), CARD_HI);
    let fill = Rect::from_min_size(rect.min, vec2(rect.width() * frac.clamp(0.0, 1.0) as f32, rect.height()));
    if fill.width() > 0.5 {
        ui.painter().rect_filled(fill, Rounding::same(rect.height() / 2.0), color);
    }
}
fn progress_text(c: &Challenge) -> (String, String) {
    if c.maxed() {
        (amount(c.value), "Highest level".into())
    } else {
        (format!("{} / {}", amount(c.value), amount(c.next_threshold)), format!("→ {}", level_name(&c.next_level)))
    }
}

/// One challenge: name and description on the left; level, progress bar and numbers on the right.
/// `open` is set for challenges with a champion list; returns true when the row was clicked.
fn challenge_row(ui: &mut Ui, c: &Challenge, open: Option<bool>) -> bool {
    let (r, mut resp) =
        ui.allocate_exact_size(vec2(ui.available_width() - 8., 68.), if open.is_some() { Sense::click() } else { Sense::hover() });
    if open.is_some() {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let selected = open == Some(true);
    ui.painter().rect_filled(r, 10., if selected || resp.hovered() && open.is_some() { CARD_HI } else { CARD });
    let ink = level_color(if c.maxed() { &c.level } else { &c.next_level });
    let mid = r.center().y;
    let p = pos2(r.left() + 25., mid);
    let diamond = |radius: f32| vec![p - vec2(0., radius), p + vec2(radius, 0.), p + vec2(0., radius), p - vec2(radius, 0.)];
    ui.painter().add(egui::Shape::convex_polygon(diamond(12.), ink.linear_multiply(0.12), Stroke::new(1.3_f32, ink)));
    ui.painter().add(egui::Shape::convex_polygon(diamond(6.), ink, Stroke::NONE));
    let x = r.right() - (r.width() * 0.43).clamp(386., 540.);
    let start = r.min + vec2(49., 11.);
    let width = x - start.x - 12.;
    let name = clipped_text(ui, start, &c.name, bold(16.), TEXT, width - if open.is_some() { 110. } else { 0. });
    if open.is_some() {
        paint_pill(
            ui,
            pos2(name.right() + 9., name.center().y),
            if selected { "Hide list" } else { "Champions  +" },
            semi(11.5),
            PANEL,
            ACCENT,
        );
    }
    clipped_text(ui, start + vec2(0., 25.), &c.description, reg(13.), DIM, width);
    pill(ui, pos2(x, mid), &c.level);
    let left = x + 107.;
    let right = r.right() - 18.;
    let (value, next) = progress_text(c);
    let label = if c.maxed() || c.reverse { next } else { format!("{} left  {next}", amount(c.next_threshold - c.value)) };
    let label = if ui.painter().layout_no_wrap(format!("{value}   {label}"), semi(13.), TEXT).size().x > right - left {
        progress_text(c).1
    } else {
        label
    };
    let target = text_at(ui, pos2(right, r.top() + 15.), Align2::RIGHT_TOP, &label, semi(12.5), ink);
    clipped_text(ui, pos2(left, r.top() + 15.), &value, semi(13.), TEXT, target.left() - left - 6.);
    if let Some(frac) = c.progress() {
        bar(ui, Rect::from_min_size(pos2(left, mid + 8.), vec2(right - left, 7.)), frac, ink);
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
    let mut tip = format!("{}   ·   {value}\n{}", c.name, c.description);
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
            ui.add(egui::TextEdit::singleline(search).hint_text("Search champions").desired_width(220.0));
            for (v, label) in [
                (ListShow::All, "All".to_string()),
                (ListShow::Left, format!("Left · {}", left.len())),
                (ListShow::Done, format!("Done · {}", done.len())),
            ] {
                if ui.selectable_label(*show == v, RichText::new(label).font(semi(12.5))).clicked() {
                    *show = v;
                }
            }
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
                        text_at(ui, icon.right_bottom() - vec2(3.0, 2.0), Align2::RIGHT_BOTTOM, "✓", bold(13.0), GOOD);
                    }
                    resp.on_hover_text(format!("{name} · {}", if dim { "done" } else { "left" }));
                }
            });
            ui.add_space(6.0);
        };
        if *show != ListShow::Done {
            if left.is_empty() {
                ui.label(RichText::new("✓ Every champion done").font(semi(13.0)).color(GOOD));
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

fn dial(ui: &Ui, center: egui::Pos2, frac: Option<f64>, ink: Color32) {
    let radius = 36.;
    ui.painter().circle_stroke(center, radius, Stroke::new(6_f32, CARD_HI));
    if let Some(frac) = frac {
        let progress = frac.clamp(0., 1.);
        if progress > 0. {
            let arc = (0..=96)
                .map(|i| {
                    let angle = std::f32::consts::TAU * (progress as f32 * i as f32 / 96. - 0.25);
                    center + egui::Vec2::angled(angle) * radius
                })
                .collect();
            ui.painter().add(egui::Shape::line(arc, Stroke::new(6_f32, ink)));
        }
    }
    let label = frac.map(|v| format!("{}%", (100. * v.clamp(0., 1.)).floor() as u32)).unwrap_or_else(|| "—".into());
    text_at(ui, center, Align2::CENTER_CENTER, &label, heavy(19.), TEXT);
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
    ui.painter().rect_filled(main, 13., Color32::from_rgb(31, 28, 58));
    dial(ui, r.min + vec2(56., 58.), if earned { Some(1.) } else { need.map(|v| root.value / v) }, ink);
    let title = if earned && snap.equipped_title == GOD {
        "ARAM God   ✓ Equipped"
    } else if earned {
        "ARAM God   ✓"
    } else {
        GOD
    };
    let details = if earned {
        format!("{} points   ·   Title earned", amount(root.value))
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
    let w = left - 122.;
    for (y, text, font, color) in [
        (16., title, heavy(if title.len() > 15 { 16. } else { 22. }), ink),
        (48., details.as_str(), semi(15.), TEXT),
        (75., note.as_str(), reg(13.), DIM),
    ] {
        clipped_text(ui, r.min + vec2(110., y), text, font, color, w);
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
        ui.painter().rect_filled(tile, 12., if resp.hovered() || active { CARD_HI } else { CARD });
        if active {
            ui.painter().rect_stroke(tile, 12., Stroke::new(1_f32, ACCENT));
        }
        let start = tile.min + vec2(14., 13.);
        let width = tile.width() - 28.;
        clipped_text(ui, start, &c.name, bold(16.), TEXT, width);
        pill(ui, start + vec2(0., 36.), &c.level);
        let (value, next) = progress_text(c);
        let target = if c.maxed() { value.clone() } else { format!("{value}   {next}") };
        clipped_text(ui, start + vec2(0., 54.), &target, semi(12.5), DIM, width);
        if let Some(progress) = c.progress() {
            bar(ui, Rect::from_min_size(start + vec2(0., 81.), vec2(width, 6.)), progress, ink);
        }
        if resp.clicked() {
            goals.view = if active { View::Closest } else { View::Category(c.id) };
            goals.search.clear();
        }
        resp.on_hover_text(format!("{}   ·   {value} points   {next}\nShow challenges in this category", c.name));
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
        ui.columns(n, |cols| {
            for (ui, (c, t)) in cols.iter_mut().zip(row) {
                let earned = c.has(&t.level);
                let color = if earned { GOOD } else { level_color(&t.level) };
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 112.), Sense::hover());
                ui.painter().rect_filled(r, 12., CARD);
                let status = if t.name == snap.equipped_title {
                    "EQUIPPED"
                } else if earned {
                    "EARNED"
                } else {
                    "LOCKED"
                };
                let pos = r.min + vec2(16., 12.);
                text_at(ui, pos, Align2::LEFT_TOP, status, semi(11.5), color);
                clipped_text(ui, pos + vec2(0., 18.), &t.name, bold(19.), TEXT, r.width() - 32.);
                let need = c.threshold(&t.level).filter(|v| *v > 0.);
                let gap =
                    need.filter(|_| !earned && !c.reverse).map(|v| format!("   ·   {} left", amount(v - c.value))).unwrap_or_default();
                clipped_text(
                    ui,
                    pos + vec2(0., 49.),
                    &format!("{}   ·   {}{gap}", c.name, level_name(&t.level)),
                    reg(13.),
                    DIM,
                    r.width() - 32.,
                );
                if earned || (!c.reverse && need.is_some()) {
                    bar(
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
            Self::Open => ("Open", ACCENT),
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
            ui.label(RichText::new("Champion goals").font(bold(16.)).color(TEXT));
            ui.label(RichText::new(meta.champ_name(cid)).font(semi(15.)).color(ACCENT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let selected =
                    champion_goals(snap).find(|c| Some(c.id) == *focus).map(|c| c.name.as_str()).unwrap_or("All champion goals");
                egui::ComboBox::from_id_salt("pick-goal")
                    .width(218.)
                    .selected_text(elide(ui, selected, semi(13.), 180.))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(focus, None, "All champion goals");
                        for c in champion_goals(snap) {
                            ui.selectable_value(focus, Some(c.id), &c.name).on_hover_text(&c.description);
                        }
                    })
                    .response
                    .on_hover_text(
                        "Focus one goal across your pick and bench. Challenges ranking puts eligible unfinished picks first.",
                    );
            });
        });
        let rows = ordered(snap, cid, *focus);
        let count = if ui.available_width() < 760. { 2 } else { 3 };
        if rows.is_empty() {
            ui.allocate_ui(vec2(ui.available_width(), 62.), |ui| {
                ui.small("No champion goals apply to this pick.");
            });
            return;
        }
        ui.columns(count.min(rows.len()), |cols| {
            for (col, (c, s)) in cols.iter_mut().zip(&rows) {
                let (label, color) = s.label();
                let (r, resp) = col.allocate_exact_size(vec2(col.available_width(), 62.), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.clicked() {
                    *focus = if *focus == Some(c.id) { None } else { Some(c.id) };
                }
                col.painter().rect_filled(r, 9., if resp.hovered() { CARD_HI } else { CARD });
                if Some(c.id) == *focus {
                    col.painter().rect_stroke(r, 9., Stroke::new(1_f32, color));
                }
                let a = r.min + vec2(11., 7.);
                clipped_text(col, a, &c.name, semi(14.), TEXT, r.width() - 20.);
                let tag = text_at(col, a + vec2(0., 22.), Align2::LEFT_TOP, label, semi(12.5), color);
                let (v, next) = progress_text(c);
                let stats = if c.maxed() { format!("{v} · Max") } else { format!("{v}  {next}") };
                clipped_text(col, pos2(tag.right() + 10., a.y + 22.), &stats, reg(12.), DIM, r.right() - tag.right() - 20.);
                if let Some(frac) = c.progress() {
                    bar(col, Rect::from_min_size(a + vec2(0., 44.), vec2(r.width() - 22., 4.)), frac, level_color(&c.next_level));
                }
                resp.on_hover_text(format!("{}\n{}\n{v}   {next}\nClick to toggle focus across the bench", c.name, c.description));
            }
        });
        ui.add_space(5.);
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
            return ui.add_enabled(!own, egui::Button::new(format!("Champion #{cid}")));
        };
        let rating = champion_rating(info, &self.cfg);
        let (r, resp) = ui.allocate_exact_size(
            vec2(ui.available_width() - 3., if rows.is_empty() { 48. } else { 62. }),
            if own { Sense::hover() } else { Sense::click() },
        );
        let resp = if own { resp } else { resp.on_hover_cursor(egui::CursorIcon::PointingHand) };
        if resp.hovered() {
            self.preview_champ = Some(cid);
        }
        ui.painter().rect_filled(r, 10., if own || resp.hovered() { CARD_HI } else { CARD });
        if own {
            ui.painter().rect_stroke(r, 10., Stroke::new(1_f32, ACCENT));
        }
        let side = (r.height() - 14.).min(46.);
        paint_icon(
            ui,
            Rect::from_center_size(pos2(r.left() + 9. + side / 2., r.center().y), vec2(side, side)),
            self.images.get(ui.ctx(), &info.image),
            8.,
        );
        let start = r.left() + side + 18.;
        let y = if rows.is_empty() { r.center().y } else { r.top() + 18. };
        let mut right = r.right() - 10.;
        if let Some((text, color)) = extra {
            right = text_at(ui, pos2(right, y), Align2::RIGHT_CENTER, &text, semi(12.5), color).left() - 10.;
        }
        let wr = text_at(ui, pos2(right, y), Align2::RIGHT_CENTER, &pct(rating.wr), reg(12.5), DIM);
        tier_pill_at(ui, pos2(wr.left() - 36., y), rating.tier, 12.);
        clipped_text(ui, pos2(start, y - 10.), &info.name_en, bold(15.), TEXT, wr.left() - start - 40.);
        if let Some((c, s)) = rows.first() {
            let open = rows.iter().filter(|(_, s)| *s == GoalState::Open).count();
            let done = rows.iter().filter(|(_, s)| *s == GoalState::Complete).count();
            let (label, color) = if focus.is_some() {
                (s.label().0.to_owned(), s.label().1)
            } else if open > 0 {
                (format!("{open} open"), ACCENT)
            } else if done == rows.len() {
                ("All done".into(), GOOD)
            } else {
                ("Unsynced".into(), WARN)
            };
            let p = pos2(start, r.top() + 42.);
            let width = paint_pill(ui, p, &label, semi(12.), PANEL, color);
            let sub = if focus.is_none() && done == rows.len() { format!("{done} completed") } else { c.name.clone() };
            clipped_text(ui, p + vec2(width + 8., -8.), &sub, reg(12.5), DIM, r.right() - start - width - 18.);
        }
        // Anchor the tooltip beside the bench. Keep the original hit box for swaps.
        let mut tip = resp.clone();
        tip.rect = Rect::from_min_size(pos2(r.right() + 48., r.top().max(200.)), egui::Vec2::ZERO);
        tip.on_hover_ui(|ui| {
            ui.set_max_width(375.);
            ui.label(RichText::new(&info.name_en).font(bold(18.)).color(TEXT));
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
                ui.colored_label(ACCENT, "Click to swap");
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
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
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
                    format!("League client   ·   Updated {when}")
                })
                .unwrap_or_default();
            if data_heading(ui, "Challenges", &status) {
                let _ = self.tx.send(Msg::Ui(UiCmd::SyncHistory));
            }
            let Some(snap) = self.challenges.clone() else {
                empty_state(
                    ui,
                    "\u{e735}",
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
            ui.horizontal_wrapped(|ui| {
                for (view, label) in [
                    (View::Closest, "Closest"),
                    (View::Aram, "All ARAM"),
                    (View::Champions, "Champions"),
                    (View::Other, "Any mode"),
                    (View::Titles, &format!("Titles   {earned}/{}", snap.titles().len())),
                ] {
                    if ui.selectable_value(&mut self.goals.view, view, label).changed() {
                        self.goals.search.clear();
                    }
                }
                if self.goals.view != View::Titles {
                    ui.separator();
                    ui.add(egui::TextEdit::singleline(&mut self.goals.search).desired_width(175.).hint_text("Find a challenge"));
                    if self.goals.view != View::Closest {
                        ui.checkbox(&mut self.goals.unfinished, "In progress");
                    }
                }
            });
            ui.add_space(6.);
            let view = self.goals.view;
            let heading = match view {
                View::Closest => "Closest to the next level",
                View::Aram => "All ARAM challenges",
                View::Champions => "Champion checklists",
                View::Other => "Any mode",
                View::Titles => "ARAM titles",
                View::Category(id) => snap.get(id).map(|c| c.name.as_str()).unwrap_or("ARAM"),
            };
            let rows = self.goals.rows(&snap);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(heading).font(bold(18.)));
                ui.small(match view {
                    View::Champions => "Select a challenge to browse champions",
                    View::Closest => "Ranked by progress within the current tier",
                    View::Other => "These goals do not contribute to ARAM God",
                    View::Titles => "Earn titles by reaching the listed tier",
                    _ => "Select a category above to narrow the list",
                });
            });
            let id = ui.id().with(("challenge-scroll", view));
            let mut scroll = ScrollArea::vertical().id_salt(id).auto_shrink([false, false]);
            let filter = (self.goals.search.clone(), self.goals.unfinished);
            if ui.data_mut(|d| d.get_temp::<(String, bool)>(id).as_ref() != Some(&filter)) {
                ui.data_mut(|d| d.insert_temp(id, filter));
                scroll = scroll.vertical_scroll_offset(0.);
            }
            scroll.show(ui, |ui| {
                if view == View::Titles {
                    titles(ui, &snap);
                    return;
                }
                if rows.is_empty() {
                    ui.colored_label(DIM, "No challenges in this selection.");
                    if !self.goals.search.is_empty() || self.goals.unfinished {
                        if ui.button("Clear filters").clicked() {
                            self.goals.search.clear();
                            self.goals.unfinished = false;
                        }
                    } else if ui.button("Browse all ARAM challenges").clicked() {
                        self.goals.view = View::Aram;
                    }
                    return;
                }
                let mut section = String::new();
                for c in rows {
                    let group = match view {
                        View::Aram if snap.other_aram.contains(c) => "Other ARAM   ·   Outside ARAM Authority",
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
                        ui.label(RichText::new(group).font(semi(14.)).color(ACCENT));
                    }
                    ui.push_id(c.id, |ui| self.challenge_entry(ui, meta, c));
                }
                ui.small("Grandmaster and Challenger cut-offs move with the ladder. Values come from the League client.");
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
        use egui::{Event, Modifiers, PointerButton, RawInput};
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
        let mut frame = |events| {
            let input =
                RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(980., 620.))), events, ..Default::default() };
            app.preview_champ = None;
            let _ = ctx.run(input, |ctx| {
                egui::SidePanel::left("picker").exact_width(360.).show(ctx, |ui| app.champ_select_side(ui, &meta, &session));
                egui::CentralPanel::default().show(ctx, |ui| app.pick_board(ui, &meta, app.preview_champ.unwrap_or(2)));
            });
            (app.preview_champ, app.tracked_challenge)
        };
        frame(vec![]);
        let click = |pos, pressed| Event::PointerButton { pos, pressed, button: PointerButton::Primary, modifiers: Modifiers::NONE };
        let tile = pos2(520., 65.);
        frame(vec![Event::PointerMoved(tile), click(tile, true)]);
        assert_eq!(frame(vec![click(tile, false)]).1, Some(1));
        let bench = pos2(98., 201.);
        assert_eq!(frame(vec![Event::PointerMoved(bench)]).0, Some(1));
        assert!(rx.try_recv().is_err());
        frame(vec![click(bench, true)]);
        frame(vec![click(bench, false)]);
        assert!(matches!(rx.try_recv(), Ok(Msg::Ui(UiCmd::SwapBench(1)))));
        assert!(rx.try_recv().is_err());
    }
}
