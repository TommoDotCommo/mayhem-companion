//! The pictures in the README: this PC's cached statistics and icons (only read), and invented
//! matches. Run it by hand, with `MAYHEM_REAL` as the app's data folder and `MAYHEM_PICTURES`:
//! `<the test exe> pictures_for_the_readme --ignored`. `offer.png` still needs its badges, and what moves has to
//! be put together. `docs/building.md` says how.
use super::*;
use crate::history::MatchRecord;
use crate::model::Meta;
use crate::scan::{judge_badges, make_badges, Hit};
use crate::state::ScanCtl;

const HER: u32 = 21; // Miss Fortune
const OFTEN: [u32; 9] = [HER, 99, 54, 222, 89, 63, 145, 25, 111];
const STRONG: [u32; 2] = [157, 5]; // Yasuo, an S in 16.24, and Xin Zhao, an S+
const SIZE: (f32, f32, f32) = (1280., 800., 1.5);

fn copy(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for f in std::fs::read_dir(from).unwrap().flatten().filter(|f| f.path().is_file()) {
        std::fs::copy(f.path(), to.join(f.file_name())).unwrap();
    }
}

fn control(data: &Data, meta: &Meta, champion: u32, round: u32) -> ScanCtl {
    let detail = data.champ(champion).expect("open this champion's page in the app once");
    let kit = data.builds(champion).expect("and its builds");
    let playing = kit.playing(None, crate::builds::Why::Common, &[], None);
    let ratings = Arc::new(crate::builds::ratings(meta, &detail, champion, Some(&kit), &playing.odds, &Config::default()));
    let mut c = ScanCtl { max_round: 4, champion, ratings, kit: Some(kit), playing: Some(playing), ..Default::default() };
    c.journal.picks = round - 1;
    c
}

fn offered(meta: &Meta, c: &ScanCtl, cards: &[u32]) -> Vec<Badge> {
    let hits: Vec<_> = cards.iter().enumerate().map(|(i, id)| Hit { id: *id, x: 400. * i as f32, y: 0., w: 200., h: 20. }).collect();
    let mut badges = make_badges(&hits, meta, c);
    judge_badges(&mut badges, meta, c, &[], &[]);
    badges
}

/// A good card, the best one and a weak one, so the letters and the creatures on them all look different.
fn mixed(data: &Data, meta: &Meta) -> [u32; 3] {
    let c = control(data, meta, HER, 3);
    let all = crate::engine::known_cards(meta, &data.champ(HER).unwrap(), &c.rated(), "kPrismatic", true);
    let mut ranked: Vec<_> = offered(meta, &c, &all).into_iter().filter_map(|b| Some((b.rank?.0, b.aug_id, b.tier))).collect();
    ranked.sort_unstable_by_key(|r| r.0);
    let good: Vec<_> = ranked.iter().filter(|r| r.2 == Tier::A).collect();
    [good[good.len() / 2].1, ranked[0].1, ranked[ranked.len() - 5].1]
}

fn matches(data: &Data, meta: &Meta) -> Vec<MatchRecord> {
    let mut dice = Dice(4);
    let now = crate::collection::now_ms();
    (0..46u64)
        .map(|i| {
            let champion = OFTEN[(dice.below(OFTEN.len()) * dice.below(OFTEN.len())) / OFTEN.len()];
            let detail = data.champ(champion).unwrap();
            let mut offers: Vec<Offer> = vec![];
            for round in 1..=4 {
                let c = control(data, meta, champion, round);
                let mut of = detail.top[["kPrismatic", "kGold", "kSilver"][dice.below(3)]].clone();
                of.retain(|x| offers.iter().all(|o| o.picked != Some(x.id))); // a card only comes up until it's taken
                let from = dice.below(of.len() / 2);
                let ids = [0, 1, 2].map(|k| of[(from + k * (3 + dice.below(4))) % of.len()].id);
                let badges = offered(meta, &c, &ids);
                let best = badges.iter().min_by_key(|b| b.rank.map_or(99, |r| r.0)).unwrap().aug_id;
                let took = if dice.next() < 0.8 { best } else { ids[dice.below(3)] };
                let place = |b: &Badge| b.rank.map_or(b.tier.label().into(), |r| format!("{} {}/{}", b.tier.label(), r.0, r.1));
                let choices = badges.iter().map(|b| (b.aug_id, place(b))).collect();
                let build = c.playing.as_ref().filter(|p| p.clear()).map_or(String::new(), |p| p.key.clone());
                offers.push(Offer { round, choices, picked: Some(took), recorded: Some(took), rerolled: vec![of[(from + 2) % of.len()].id], build });
            }
            let build = &detail.clusters.groups[0];
            let mut items: Vec<u32> = build.core.iter().chain(&build.completion).map(|x| x.id).collect();
            let mut seen = vec![];
            items.retain(|x| !seen.contains(x) && { seen.push(*x); true });
            items.truncate(4 + dice.below(3));
            let win = dice.next() < 0.6;
            let minutes = 13. + 9. * dice.next();
            MatchRecord {
                game_id: 5_000 - i,
                champion,
                patch: meta.patch_prefix.clone(),
                // a few in a row every evening or so
                created_ms: now - 2_400_000 - 3_600_000 * (i / 4 * 26 + i % 4),
                duration_secs: (minutes * 60.) as u64,
                win,
                kills: 4 + dice.below(if win { 16 } else { 10 }) as u64,
                deaths: 4 + dice.below(if win { 6 } else { 10 }) as u64,
                assists: 12 + dice.below(22) as u64,
                damage: (minutes * (1_300. + 1_500. * dice.next())) as u64,
                inventory: (0..=items.len()).map(|k| (70 + 170 * k as u32, items[..k].to_vec())).collect(),
                suggested_core: build.core.iter().map(|x| x.id).collect(),
                items,
                augments: offers.iter().filter_map(|o| o.picked).collect(),
                goal: vec![],
                offers,
                challenge_gains: vec![],
                chance: Some(0.42 + 0.16 * dice.next()),
            }
        })
        .collect()
}

fn playing(app: &mut App, cards: &[u32]) {
    let meta = app.data.meta().unwrap();
    let mut c = control(&app.data, &meta, HER, 3);
    let detail = app.data.champ(HER).unwrap();
    for (round, id) in [(1, detail.top["kSilver"][1].id), (2, detail.top["kGold"][3].id)] {
        let b = &offered(&meta, &control(&app.data, &meta, HER, round), &[id])[0];
        let label = b.rank.map_or(String::new(), |r| format!("{} {}/{}", b.tier.label(), r.0, r.1));
        c.journal.offers.push(Offer { round, choices: vec![(id, label)], picked: Some(id), ..Default::default() });
    }
    let row = |champ, me, level, gold, dead, score| Row { champ, me, level, gold, dead, score };
    let mut s = app.shared.write().unwrap();
    (s.client, s.mayhem, s.phase, s.last_champ) = (Client::Connected, Some(true), "InProgress".into(), Some(HER));
    s.game = Some(GameState {
        champ: Some(HER),
        level: 12,
        round: 3,
        next_up: "Augment 3 is next".into(),
        build: vec!["AP".into()],
        playing: c.playing.clone(),
        advice: vec![("Next buy".into(), "Liandry's Torment \u{b7} 3,000 gold, buy now".into())],
        ..Default::default()
    });
    s.cards = offered(&meta, &c, cards);
    let ours = vec![
        row(HER, true, 12, 9_850, None, [11, 5, 14]),
        row(54, false, 12, 8_700, None, [4, 7, 21]),
        row(99, false, 11, 8_200, None, [8, 6, 13]),
        row(222, false, 11, 7_900, Some(6), [9, 7, 9]),
        row(89, false, 11, 6_350, None, [2, 8, 24]),
    ];
    let theirs = vec![
        row(145, false, 12, 9_100, None, [10, 7, 8]),
        row(63, false, 12, 8_400, Some(21), [7, 8, 12]),
        row(157, false, 11, 7_600, Some(18), [8, 9, 5]),
        row(25, false, 11, 6_800, Some(14), [3, 7, 17]),
        row(111, false, 11, 6_500, None, [2, 6, 15]),
    ];
    let ids = |r: &[Row]| r.iter().map(|r| r.champ).collect::<Vec<_>>();
    s.matchup = Some(crate::matchup::build(&meta, &ids(&ours), &ids(&theirs), Some(true)));
    let call = Call { push: true, down: 3, back: 14, target: Some("inhibitor turret".into()) };
    s.board = Some(Board { rows: [ours, theirs], inhibitors: vec![(false, 151)], call: Some(call) });
    s.scan_health = ScanHealth { start: 1., summary: "3 cards".into(), offers: c.journal.offers.clone(), ..Default::default() };
}

/// Something by itself, once `add` has all the pictures for it: how it looks for so many twelfths of a second.
fn alone(size: egui::Vec2, scale: f32, frames: usize, mut add: impl FnMut(&mut Ui, &mut Images)) -> Vec<image::RgbImage> {
    let ctx = egui::Context::default();
    setup(&ctx);
    let (mut canvas, mut images, mut time, mut film) = (paint::Canvas::default(), Images::new(), 0., vec![]);
    while film.len() < frames {
        time += 1. / crate::art::RATE;
        let viewport = egui::ViewportInfo { native_pixels_per_point: Some(scale), ..Default::default() };
        let input = egui::RawInput {
            viewports: std::iter::once((egui::ViewportId::ROOT, viewport)).collect(),
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), size)),
            time: Some(time),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none().fill(BG)).show(ctx, |ui| add(ui, &mut images));
        });
        canvas.update(&out.textures_delta);
        if time > 1. && !images.busy() {
            film.push(canvas.draw(&ctx.tessellate(out.shapes, scale), size, scale));
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    film
}

/// Three cards over the app's own artwork, laid out like the game's, for the real scanner to read.
fn offer(meta: &Meta, cards: &[u32]) -> image::RgbImage {
    let (mut art, pitch) = (None, 480.);
    let mut film = alone(vec2(1_600., 800.), 1., 1, |ui, images| {
        let ctx = &ui.ctx().clone();
        let tex = texture(ctx, &mut art, "art", include_bytes!("../../../assets/bridge.jpg"));
        let all = ui.max_rect();
        let part = Rect::from_min_max(pos2(0.33, 0.), pos2(1., 1.));
        egui::Image::new(egui::load::SizedTexture::new(tex, all.size())).uv(part).paint_at(ui, all);
        ui.painter().rect_filled(all, 0., Color32::from_black_alpha(120));
        for (i, id) in cards.iter().enumerate() {
            let info = &meta.augs[&id.to_string()];
            let r = Rect::from_center_size(pos2(800. + pitch * (i as f32 - 1.), 525.), vec2(pitch * 0.88, 600.));
            card_frame(ui, r, 34., RARITIES.iter().position(|x| x.0 == info.rarity), CARD, 4.);
            let icon = images.get(ctx, &meta.aug_icon(*id).unwrap_or_default());
            paint_icon(ui, Rect::from_center_size(pos2(r.center().x, r.top() + 165.), vec2(150., 150.)), icon, 0.);
            text_at(ui, pos2(r.center().x, r.top() + 0.685 * pitch + 14.), Align2::CENTER_CENTER, &info.name_en, heavy(32.), TEXT);
        }
    });
    film.remove(0)
}

/// The steps on Home by themselves, for as long as it takes until everything on them starts over.
fn tiers(to: &std::path::Path) {
    let mut app = Window::new('e', true, SIZE).app;
    let film = alone(vec2(960., 304.), 1.5, 10 * crate::art::RATE as usize, |ui, _| {
        let light = ui.painter().add(egui::Shape::Noop);
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(ui.max_rect().shrink2(vec2(20., 14.))), |ui| app.steps(ui));
        app.mark.paint(ui.ctx());
        ui.painter().set(light, egui::Shape::Vec(shone(ui.ctx())));
    });
    std::fs::create_dir_all(to).unwrap();
    for (i, picture) in film.iter().enumerate() {
        picture.save(to.join(format!("{i:03}.png"))).unwrap();
    }
}

#[test]
#[ignore = "needs the app's own data folder"]
fn pictures_for_the_readme() {
    let real = PathBuf::from(std::env::var_os("MAYHEM_REAL").expect("MAYHEM_REAL"));
    let out = pictures().expect("MAYHEM_PICTURES");
    for part in ["cache", "img"] {
        copy(&real.join(part), &home().join(part));
    }
    let data = Data::new("http://127.0.0.1:9", 1e6);
    let meta = data.meta().unwrap();
    data.build_priors().unwrap(); // or the ranks differ from the ones on the badges
    let games = matches(&data, &meta);
    let (dir, key) = (home().join("history"), account(USUAL));
    crate::history::save(&dir, &key, &games).unwrap();
    for g in &games {
        let mut log = made_up::fights(g.game_id);
        log.players[0].champion = meta.champ_name(g.champion).into();
        log.save(&crate::fights::Log::file(&dir, &key, g.game_id)).unwrap();
    }
    let cards = mixed(&data, &meta);
    let shot = |name: &str, set: &dyn Fn(&mut App)| {
        if !wanted(name) {
            return;
        }
        let mut w = Window::new(USUAL, true, SIZE);
        set(&mut w.app);
        w.settle();
        if name.ends_with("down") {
            w.events.push(egui::Event::PointerMoved(pos2(SIZE.0 / 2., SIZE.1 / 2.)));
            w.events.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0., -SIZE.1 * 0.8), modifiers: Default::default() });
        }
        (0..6).for_each(|_| w.frame()); // until the creatures have made up their minds
        w.picture(&out.join(format!("{name}.png")));
    };
    shot("home", &|_| {});
    shot("live", &|a| playing(a, &cards));
    shot("champion", &|a| a.show_champion(STRONG[0]));
    shot("augments", &|a| a.show_augment(cards[1]));
    shot("report", &|a| {
        history(a, 0);
        a.report_id = Some(4_996);
    });
    shot("insights", &|a| history(a, 1));
    shot("select", &|a| {
        champ_select(a);
        let mut s = a.shared.write().unwrap();
        let cs = s.champ_select.as_mut().unwrap();
        (cs.my_champ, cs.bench, cs.teammates, cs.trades) = (HER, vec![99, 145, 54, 63, 111], vec![222, 89, 25, 157], vec![]);
    });
    // not in the README, but worth a look with real pictures
    shot("champions", &|a| a.tab = Tab::Champions);
    shot("strongest", &|a| a.show_champion(STRONG[1]));
    shot("champions down", &|a| a.tab = Tab::Champions);
    shot("table", &|a| (a.tab, a.cfg.champion_table) = (Tab::Champions, true));
    shot("loading", &|a| {
        playing(a, &cards);
        let mut s = a.shared.write().unwrap();
        (s.board, s.game) = (None, None);
        s.cards.clear();
        s.scan_health.offers.clear();
    });
    shot("waiting", &|a| {
        playing(a, &cards);
        a.shared.write().unwrap().cards.clear();
    });
    shot("practice", &|a| lab(a, lab::PRACTICE));
    let questions = crate::draft::past_questions(&games);
    let answered = |a: &mut App, right: bool| {
        let q = &questions[if right { 5 } else { 9 }];
        let worst = q.cards.iter().max_by_key(|c| c.1 .0).unwrap().0;
        (a.practice.answer, a.practice.question) = (Some(if right { q.best() } else { worst }), Some(q.clone()));
        lab(a, lab::PRACTICE);
    };
    shot("practice, right", &|a| answered(a, true));
    shot("practice, wrong", &|a| answered(a, false));
    shot("patch", &|a| a.tab = Tab::Changes);
    shot("goals", &|a| a.tab = Tab::Challenges);
    shot("planner", &|a| {
        a.lab.plan = crate::config::Plan { champion: HER, augments: cards.to_vec(), items: vec![6655, 3020, 4645], ..Default::default() };
        lab(a, lab::PLANNER);
    });
    shot("collection", &|a| lab(a, lab::COLLECTION));
    shot("settings", &|a| settings(a, 9));
    shot("settings, search", &|a| {
        settings(a, 1);
        a.settings_query = "timer".into();
    });
    shot("search", &|a| search(a, "mi"));
    shot("keys", &|a| a.shell.keys = true);
    let game = |id: u64| games.iter().find(|g| g.game_id == id).unwrap();
    let lost = games.iter().find(|g| !g.win).unwrap();
    for (name, card) in [
        ("share won", share::Card::of_match(&games[0], Some(&meta), true)),
        ("share hers", share::Card::of_match(game(4_996), Some(&meta), true)),
        ("share lost", share::Card::of_match(lost, Some(&meta), true)),
        ("share all", share::Card::of_all("My collection", &games, &meta, vec![("139 of 239".into(), "augments played".into()), ("14 of 41".into(), "pairs completed".into())])),
    ] {
        if wanted(name) {
            card.picture(1.).save(out.join(format!("{name}.png"))).unwrap();
        }
    }
    shot("shared", &|a| a.share(share::Card::of_match(&games[0], Some(&meta), true)));
    if wanted("offer") {
        offer(&meta, &cards).save(out.join("offer.png")).unwrap();
    }
    if wanted("tiers") {
        tiers(&out.join("tiers"));
    }
}
