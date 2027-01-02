//! ARAM Mayhem: live augment tier badges in game + a companion app for champ select
//! and build browsing. One native Windows executable.
//!
//!   mayhem-companion.exe                   normal use
//!   mayhem-companion.exe --demo Yasuo [N]  fake champ select + scan cards on screen as pick N
//!   mayhem-companion.exe --scan Yasuo      read the screen once, log what it sees, exit

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// What the app and its window are called. The exe, the folder with its data and the repository go
/// by its first name, Mayhem Companion: copies from before 0.19 look for those when they update.
pub const NAME: &str = "Mayhaps";
/// Riot's legal notice for fan projects.
pub const LEGAL: &str = "Mayhaps isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.";

mod advisor;
mod combos;
mod draft;
mod odds;
mod relics;
mod collection;
mod art;
mod face;
mod balance;
mod capture;
mod config;
mod setup;
mod data;
mod engine;
mod ipc;
mod item_sets;
mod insights;
mod history;
mod facts;
mod challenges;
mod diagnostics;
mod lcu;
mod logger;
mod model;
mod net;
mod overlay;
mod scan;
mod runtime;
mod state;
mod ui;
mod updates;
mod clock;
mod prior;
mod builds;
mod fights;
mod squad;
mod replay;
mod tape;
mod world;
mod matchup;
mod board;
mod callouts;
mod lang;
mod voice;
mod stream;

use config::Config;
use state::{ScanCtl, Shared};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

/// Start another copy of this exe (the companion window or the background service).
pub fn spawn_self(args: &[&str]) {
    match std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(args).spawn()) {
        Ok(_) => log::info!("started {args:?}"),
        Err(e) => log::error!("couldn't start {args:?}: {e}"),
    }
}

/// True if this is the first process holding `name`.
fn single_instance(name: &str) -> bool {
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let _ = CreateMutexW(None, false, PCWSTR(wide.as_ptr()));
        GetLastError() != ERROR_ALREADY_EXISTS
    }
}

fn main() {
    // physical pixels everywhere: capture coordinates, overlay placement and the UI agree
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("");
    if mode == "--replay" {
        let path = std::path::PathBuf::from(args.get(1).map(String::as_str).unwrap_or_default());
        let (report, same) = replay::run(&path).unwrap_or_else(|e| (format!("Couldn't replay: {e}\n"), false));
        println!("{report}");
        let _ = std::fs::write(path.with_extension("txt"), &report); // release builds have no console
        std::process::exit(i32::from(!same));
    }
    logger::init(if mode == "--companion" { "ui " } else { "svc" });
    let cfg = Config::load();
    diagnostics::ENABLED.store(cfg.save_diagnostics, std::sync::atomic::Ordering::Relaxed);
    world::ENABLED.store(cfg.record_games, std::sync::atomic::Ordering::Relaxed);
    let data = data::Data::new(&cfg.data_url, cfg.cache_hours);
    match mode {
        "--scan" => scan_once(&cfg, &data, args.get(1).map(String::as_str).unwrap_or("Annie")),
        "--companion" => run_companion(cfg, data, &args),
        "--render" => render_debug(&cfg, &data, &args[1..]),
        "--balance" => match data.balance() {
            Ok(b) => {
                for id in [145u32, 12, 432, 157, 103, 81, 222] {
                    if let Some(c) = b.get(&id) {
                        let mods: Vec<String> = c
                            .mods
                            .iter()
                            .map(|m| format!("{} {} (aram {:?}, mayhem {:?})", m.stat.label(), m.value_text(), m.aram, m.mayhem))
                            .collect();
                        log::info!("balance {id}: {} | notes: {:?}", mods.join("; "), c.notes);
                    } else {
                        log::info!("balance {id}: none");
                    }
                }
            }
            Err(e) => log::error!("balance: {e}"),
        },
        "--find-minimap" => find_minimap_in(args.get(1).map(String::as_str).unwrap_or("")),
        _ => run_service(cfg, data, &args),
    }
}

/// The always-on part: client events, imports, card scanning, overlay, tray icon.
fn run_service(cfg: Config, data: Arc<data::Data>, args: &[String]) {
    let background = args.iter().any(|a| a == "--background");
    if !single_instance("AramMayhem.Service") {
        // already running: a double-click means "show me the window"
        if !background {
            overlay::ensure_companion();
        }
        return;
    }
    // Windows starts us with --background, so that has to install too
    if (args.is_empty() || background && cfg.auto_update_app) && updates::install_pending(background, false) {
        return;
    }
    log::info!("service starting ({})", env!("CARGO_PKG_VERSION"));
    let shared = Arc::new(RwLock::new(Shared::default()));
    updates::start(shared.clone());
    let scan = Arc::new(Mutex::new(ScanCtl {
        max_round: 1,
        ..Default::default()
    }));
    let relics: state::RelicRef = Arc::new(Mutex::new(state::RelicClock::default()));
    let overlay = overlay::spawn(cfg.clone(), relics.clone());
    if cfg.scan_cards {
        scan::spawn(cfg.clone(), scan.clone(), shared.clone(), relics.clone(), overlay.clone());
    } else {
        scan.lock().unwrap().error = Some("card scanning disabled in config".into());
    }
    let (tx, rx) = mpsc::channel();
    let _ = runtime::COMMANDS.set(tx.clone());
    ipc::serve(shared.clone(), tx.clone());
    let mut engine = engine::Engine::new(cfg.clone(), data.clone(), shared.clone(), scan.clone(), relics, overlay.clone());
    engine.me = Some(tx.clone());
    if args.first().map(String::as_str) == Some("--demo") {
        let champ = args.get(1).cloned().unwrap_or_else(|| "Annie".into());
        let round = args.get(2).and_then(|r| r.parse().ok()).unwrap_or(1);
        if let Err(e) = engine.demo(&champ, round) {
            log::error!("demo: {e}");
        }
        std::thread::spawn(move || engine.demo_run(rx));
    } else {
        lcu::spawn(cfg.league_dir.clone(), tx);
        std::thread::Builder::new()
            .name("engine".into())
            .spawn(move || engine.run(rx))
            .expect("spawn engine");
    }
    if !background {
        spawn_self(&["--companion"]);
    }
    loop {
        std::thread::park(); // quitting happens from the tray / hotkey
    }
}

/// The companion window: its own process so its GPU memory goes away when it closes.
fn run_companion(cfg: Config, data: Arc<data::Data>, args: &[String]) {
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let (tab, select) = (arg("--tab"), arg("--select"));
    if !single_instance("AramMayhem.Companion") {
        overlay::focus_companion();
        return;
    }
    let shared = Arc::new(RwLock::new(Shared::default()));
    let (tx, rx) = mpsc::channel();
    ipc::connect(shared.clone(), rx);
    data.start_refresh(state::repaint);
    {
        let d = data.clone();
        std::thread::spawn(move || {
            let _ = d.meta();
            state::repaint();
        });
    }
    let viewport = egui::ViewportBuilder::default()
        .with_title(NAME)
        .with_icon(egui::IconData::default()) // none; `placement::set_icon` has better ones
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size(ui::SMALLEST)
        .with_visible(false); // shown on the first frame, at the remembered position
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        vsync: true,
        ..Default::default()
    };
    let result = eframe::run_native(
        NAME,
        options,
        Box::new(move |cc| {
            let _ = state::EGUI_CTX.set(cc.egui_ctx.clone());
            ui::setup(&cc.egui_ctx);
            let mut app = ui::App::new(cfg, data, shared, tx);
            app.open(tab.as_deref(), select.as_deref());
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = result {
        log::error!("window: {e}");
    }
    std::process::exit(0);
}

/// One full sweep of the screen; logs every OCR line and the matched cards.
fn scan_once(cfg: &Config, data: &Arc<data::Data>, champ: &str) {
    let run = || -> Result<(), String> {
        let meta = data.meta()?;
        let cid = meta.find_champ(champ).ok_or("unknown champion")?;
        let detail = data.champ(cid)?;
        let kit = data.builds(cid).inspect_err(|e| log::warn!("builds: {e}")).ok();
        let ratings = Arc::new(builds::ratings(&meta, &detail, cid, kit.as_deref(), &[], cfg));
        let mut scanner = scan::Scanner::new(cfg)?;
        let t = std::time::Instant::now();
        let mut lines = 0;
        for (x, y, w, h) in scanner.sweep_bands() {
            for words in scanner.reader().read(x, y, w, h)? {
                lines += 1;
                let text: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
                log::info!("scan  y={:5}  {}", words[0].y as i32, text.join(" "));
            }
        }
        log::info!("full sweep: {lines} lines in {} ms", t.elapsed().as_millis());
        let t = std::time::Instant::now();
        let hits = scanner.scan(&meta, true);
        let locked = t.elapsed();
        let t = std::time::Instant::now();
        let again = scanner.scan(&meta, false);
        let strip = t.elapsed();
        let mut cached = std::time::Duration::ZERO;
        for _ in 0..20 {
            let t = std::time::Instant::now();
            let _ = scanner.scan(&meta, false);
            cached += t.elapsed();
        }
        let cached = cached / 20;
        // a live game repaints every frame: measure a forced strip copy + fingerprint (no OCR)
        let forced = scanner.reader().bench_copy(40);
        // relic timers off the scoreboard (as if Tab were held)
        let relics: state::RelicRef = Arc::new(Mutex::new(state::RelicClock::default()));
        {
            let mut r = relics.lock().unwrap();
            r.start(105.0, 150.0);
            r.game_time = 300.0;
            r.at = Some(std::time::Instant::now());
        }
        let t = std::time::Instant::now();
        scanner.relic_sync(&relics);
        scanner.relic_sync(&relics);
        let r = *relics.lock().unwrap();
        let rem: Vec<String> = r.ready_at.iter().map(|t| format!("{:.0}s", t - r.now())).collect();
        log::info!(
            "relics (blue inner, blue outer, red outer, red inner): {rem:?} in {} ms",
            t.elapsed().as_millis() / 2
        );
        let ctl = ScanCtl {
            meta: Some(meta.clone()),
            ratings,
            max_round: 4,
            ..Default::default()
        };
        for b in scan::make_badges(&hits, &meta, &ctl) {
            log::info!(
                "MATCH {} {} {:.1}% at ({}, {}) rank={:?} gives={:?}",
                b.name,
                b.tier.label(),
                b.wr * 100.0,
                b.x,
                b.y,
                b.rank,
                b.kinds
            );
        }
        log::info!(
            "timing [{}]: find+lock {} ms, strip scan {} ms ({} hits), repeat scan avg {} us, strip copy avg {} us",
            scanner.reader().backend(),
            locked.as_millis(),
            strip.as_millis(),
            again.len(),
            cached.as_micros(),
            forced.as_micros()
        );
        Ok(())
    };
    if let Err(e) = run() {
        log::error!("scan: {e}");
    }
}

/// Debug: run the minimap finder on a full-screen screenshot (PNG/JPEG) and log the result.
fn find_minimap_in(path: &str) {
    let Ok(img) = image::open(path) else {
        log::error!("find-minimap: can't open {path}");
        return;
    };
    let img = img.to_rgba8();
    let (sw, sh) = (img.width() as i32, img.height() as i32);
    for flipped in [false, true] {
        let side = (sh * 55 / 100).min(sw);
        let x0 = if flipped { 0 } else { sw - side };
        let mut buf = Vec::with_capacity((side * side * 4) as usize);
        for y in sh - side..sh {
            for x in x0..x0 + side {
                let p = img.get_pixel(x as u32, y as u32).0;
                buf.extend_from_slice(&[p[2], p[1], p[0], 255]);
            }
        }
        let t = std::time::Instant::now();
        let r = scan::find_minimap(&buf, side, sh, flipped);
        let r = r.map(|(x, y, s)| (x + if flipped { 0.0 } else { x0 as f32 }, y + (sh - side) as f32, s));
        log::info!("find-minimap {path} flipped={flipped}: {r:?} in {} us", t.elapsed().as_micros());
    }
}

/// What the overlay shows, on top of a screenshot.
fn onto(mut out: image::RgbaImage, layers: overlay::Layers) -> image::RgbaImage {
    let (w, h) = (out.width() as i32, out.height() as i32);
    for (lx, ly, lw, lh, px) in layers.into_values() {
        for yy in 0..lh {
            for xx in 0..lw {
                let (sx, sy) = (lx + xx, ly + yy);
                if sx < 0 || sy < 0 || sx >= w || sy >= h {
                    continue;
                }
                let i = ((yy * lw + xx) * 4) as usize;
                let a = px[i + 3] as u32;
                let d = out.get_pixel_mut(sx as u32, sy as u32);
                // premultiplied BGRA over RGBA
                for (c, s) in [(0usize, px[i + 2]), (1, px[i + 1]), (2, px[i])] {
                    d.0[c] = (s as u32 + d.0[c] as u32 * (255 - a) / 255).min(255) as u8;
                }
            }
        }
    }
    out
}

/// Debug: draw the real overlay onto a screenshot without showing any window.
/// `--render <in.png> <out.png> <Champion> [round] [minimap_x minimap_y size] [build=crit] [strip] [loading] [panel] [dead] [film]`
/// Cards are found with the real OCR + matcher; relic timers use demo times. `film` is for how the badges move: then
/// `out` is a folder for a picture every 40 ms.
fn render_debug(cfg: &Config, data: &Arc<data::Data>, args: &[String]) {
    let run = || -> Result<(), String> {
        let (input, output) = (args.first().ok_or("no input")?, args.get(1).ok_or("no output")?);
        let champ = args.get(2).map(String::as_str).unwrap_or("Annie");
        let round: u32 = args.get(3).and_then(|r| r.parse().ok()).unwrap_or(1);
        let mm: Vec<f32> = args.iter().skip(4).filter_map(|v| v.parse().ok()).collect();
        let img = image::open(input).map_err(|e| e.to_string())?.to_rgba8();
        let (w, h) = (img.width() as i32, img.height() as i32);
        let bgra: Vec<u8> = img.pixels().flat_map(|p| [p.0[2], p.0[1], p.0[0], 255]).collect();

        let meta = data.meta()?;
        let cid = meta.find_champ(champ).ok_or("unknown champion")?;
        let detail = data.champ(cid)?;
        let mut ctl = state::ScanCtl::default();
        ctl.champion = cid;
        ctl.kit = data.builds(cid).inspect_err(|e| log::warn!("builds: {e}")).ok();
        ctl.playing = ctl.kit.as_ref().map(|kit| {
            let asked = args.iter().find_map(|a| a.strip_prefix("build=")).and_then(|b| kit.find(b));
            kit.playing(asked.map(|b| (b, 1.)), builds::Why::Common, &[], None)
        });
        let odds = ctl.playing.as_ref().map_or(&[][..], |p| &p.odds);
        ctl.ratings = Arc::new(builds::ratings(&meta, &detail, cid, ctl.kit.as_deref(), odds, cfg));
        ctl.max_round = 4;
        ctl.journal.picks = round.saturating_sub(1);
        let items = data.items()?;
        let core: Vec<u32> = detail
            .clusters
            .groups
            .first()
            .map(|g| g.core.iter().map(|i| i.id).collect())
            .unwrap_or_default();
        ctl.build = model::build_profile(&items, &core);

        let mut reader = scan::Reader::new(&cfg.ocr_language)?;
        let matcher = scan::Matcher::new(&meta, &Default::default());
        let mut hits: Vec<scan::Hit> = vec![];
        let band = 90.min(h);
        let mut y = 0;
        while y + band <= h {
            for hit in matcher.find(&reader.read_image(&bgra, w, y, band)?, &[]) {
                if !hits.iter().any(|o| o.id == hit.id) {
                    hits.push(hit);
                }
            }
            y += 45;
        }
        let mut badges = scan::make_badges(&hits, &meta, &ctl);
        scan::judge_badges(&mut badges, &meta, &ctl, &[], &[]);
        let rarity = scan::anvil_rarity(&hits, |x, y, width, height| {
            if x + width > w || y + height > h {
                return vec![];
            }
            let mut lines = reader.read_image(&bgra, w, y, height).unwrap_or_default();
            for line in &mut lines {
                line.retain(|word| word.x >= x as f32 && word.x < (x + width) as f32);
            }
            lines
        });
        if let Some(t) = rarity {
            log::info!("render: {t} shard values");
            for b in &mut badges {
                b.note = format!("{t} · {}", b.note);
            }
        }
        for b in &badges {
            log::info!("render: {} {} rank={:?} at ({}, {}) h={}", b.name, b.tier.label(), b.rank, b.x, b.y, b.h);
        }

        *overlay::CAPTURE.lock().unwrap() = Some(Default::default());
        let relics: state::RelicRef = Arc::new(Mutex::new(state::RelicClock::default()));
        if mm.len() == 3 {
            let mut r = relics.lock().unwrap();
            r.start(105.0, 150.0);
            r.game_time = 600.0;
            r.at = Some(std::time::Instant::now());
            r.ready_at = [600.0 + 47.0, 590.0, 600.0 + 8.0, 600.0 + 83.0];
            r.minimap = Some((mm[0], mm[1], mm[2]));
        }
        let ov = overlay::spawn(cfg.clone(), relics);
        ov.send(overlay::OverlayCmd::Badges(badges.clone()));
        if args.iter().any(|a| a == "panel") {
            let mut panel = engine::panel(cfg, &meta, &detail, &ctl.rated(), ctl.kit.is_some(), ctl.playing.as_ref(), cid);
            panel.lead = core.first().map(|id| (engine::NEXT_BUY.into(), format!("{} · buy now", meta.item_name(*id))));
            ov.send(overlay::OverlayCmd::Panel(Some(panel)));
            ov.send(overlay::OverlayCmd::PanelVisible(Some(true)));
        }
        if args.iter().any(|a| a == "dead") {
            let lead = Some((engine::NEXT_BUY.into(), "Rabadon's Deathcap · ~740g short · get Needlessly Large Rod now".into()));
            ov.send(overlay::OverlayCmd::Panel(Some(overlay::PanelContent { lead, ..Default::default() })));
            ov.send(overlay::OverlayCmd::Death { dead: true, cards: false });
        }
        if args.iter().any(|a| a == "strip") {
            ov.send(overlay::OverlayCmd::Hud(overlay::Hud {
                call: Some((true, "Push".into(), "3 enemies down, first back in 14 s".into(), Some("inhibitor turret".into()))),
                inhibitors: vec![(false, 151), (true, 17)],
            }));
        }
        if args.iter().any(|a| a == "loading") {
            let mut ids: Vec<u32> = meta.champs.keys().filter_map(|id| id.parse().ok()).filter(|id| *id != cid).collect();
            ids.sort_unstable();
            let team = |from: usize| ids.iter().skip(from).step_by(17).take(5).copied().collect::<Vec<_>>();
            let ours: Vec<u32> = std::iter::once(cid).chain(team(3).into_iter().take(4)).collect();
            ov.send(overlay::OverlayCmd::Matchup(Some(overlay::MatchCard::new(&matchup::build(&meta, &ours, &team(8), Some(true))))));
        }
        let wait = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
        // enough for a debug build too, which is slow to bring the creature to size
        wait(3000);
        let shown = || overlay::CAPTURE.lock().unwrap().clone().unwrap_or_default();
        let save = |layers, path: String| onto(img.clone(), layers).save(path).map_err(|e| e.to_string());
        if args.iter().any(|a| a == "film") {
            // they come in once more, now that nothing has to be made first
            ov.send(overlay::OverlayCmd::Badges(vec![]));
            wait(500);
            overlay::FILM.store(true, std::sync::atomic::Ordering::Relaxed);
            ov.send(overlay::OverlayCmd::Badges(badges));
            let from = std::time::Instant::now();
            let mut film = vec![];
            for i in 1..=170u64 {
                wait((i * 40).saturating_sub(from.elapsed().as_millis() as u64));
                film.push(shown());
            }
            std::fs::create_dir_all(output).map_err(|e| e.to_string())?;
            for (i, layers) in film.into_iter().enumerate() {
                save(layers, format!("{output}/{i:03}.png"))?;
            }
        } else {
            save(shown(), output.clone())?;
        }
        log::info!("render: wrote {output}");
        Ok(())
    };
    if let Err(e) = run() {
        log::error!("render: {e}");
    }
}
