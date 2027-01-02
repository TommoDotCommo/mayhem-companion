//! In-game overlay: per-pixel-alpha layered windows drawn with Direct2D + DirectWrite.
//!
//! Windows are click-through, never take focus, hidden from screen capture, and only
//! redrawn when their content changes (no render loop, zero idle cost). Badges move while they come
//! in, and what's on fire goes through a few pictures that are kept.

use crate::art::{self, rank_box, Ranks, Ready, LEAST};
use crate::capture::View;
use crate::config::Config;
use crate::draft::Call;
use crate::face::{glow, outline, rays, reacts, Blank, Face, FEET, FONT, FONT_NAME, INK, LIGHT, MEDIUM, REACTS, SEMI, YELLOW};
use crate::model::Tier;
use crate::state::{ordinal, rank_band, Badge, RelicRef};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_APP_WAKE: u32 = WM_APP + 1;

// ------------------------------------------------------------------ public API

#[derive(Clone, Debug, Default)]
pub struct PanelCol {
    pub title: String,
    pub color: [u8; 3],
    pub rows: Vec<(Tier, String, f64)>,
    pub avoid: Vec<(Tier, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct PanelContent {
    /// The one line to read first, e.g. the next item to buy.
    pub lead: Option<(String, String)>,
    /// What the creature makes of the champion, see `Face`.
    pub mood: f64,
    pub title: String,
    pub subtitle: String,
    pub cols: Vec<PanelCol>,
    pub builds: Vec<(String, String)>,
    pub footer: String,
}

/// The strip at the top of the game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hud {
    /// Push or not, the word for it, why, and the next structure.
    pub call: Option<(bool, String, String, Option<String>)>,
    /// Yours or theirs, and seconds until it's back.
    pub inhibitors: Vec<(bool, u32)>,
}

/// For the loading screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MatchCard {
    pub chance: Option<f64>,
    /// Physical share of the enemy team's damage, in percent.
    pub physical: Option<u32>,
    pub tips: Vec<String>,
}
impl MatchCard {
    pub fn new(m: &crate::matchup::Matchup) -> Self {
        MatchCard { chance: m.chance, physical: m.physical[1], tips: m.tips.clone() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Sleeping,
    UntilNext,
    Offline,
    Lobby,
    Mayhem,
}

impl Activity {
    fn label(self) -> &'static str {
        match self {
            Self::Sleeping => "Sleeping · Resume from tray",
            Self::UntilNext => "Paused until next game",
            Self::Offline => "Dormant · Waiting for League",
            Self::Lobby => "Dormant · Waiting for Mayhem",
            Self::Mayhem => "Active · ARAM Mayhem",
        }
    }
}

pub enum OverlayCmd {
    Activity(Activity),
    FollowGame,
    Configure(Box<Config>),
    Badges(Vec<Badge>),
    Panel(Option<PanelContent>),
    /// Some(show) or None = toggle.
    PanelVisible(Option<bool>),
    /// Dead or alive, and whether augment cards are up: opens and closes the panel by itself.
    Death { dead: bool, cards: bool },
    Hud(Hud),
    Matchup(Option<MatchCard>),
}

#[derive(Clone)]
pub struct OverlayHandle {
    tx: Sender<OverlayCmd>,
    tid: Arc<AtomicU32>,
}

impl OverlayHandle {
    /// Goes nowhere: replays only look at what would have been shown.
    pub fn silent() -> Self {
        OverlayHandle { tx: channel().0, tid: Default::default() }
    }

    pub fn send(&self, cmd: OverlayCmd) {
        match &cmd {
            OverlayCmd::Badges(b) => crate::world::did("cards", &describe(b), None),
            OverlayCmd::PanelVisible(Some(show)) => crate::world::did("panel", if *show { "open" } else { "closed" }, None),
            OverlayCmd::Death { dead, cards } => {
                let text = if !dead { "alive" } else if *cards { "dead, cards up" } else { "dead" };
                crate::world::did("death", text, None);
            }
            _ => {}
        }
        let _ = self.tx.send(cmd);
        let tid = self.tid.load(Ordering::Acquire);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_APP_WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// Badges in a line, for the log and for recordings.
pub fn describe(badges: &[Badge]) -> String {
    let one = |b: &Badge| {
        let rank = b.rank.map(|(r, of)| format!(" ({r}/{of})")).unwrap_or_default();
        let verdict = b.verdict.as_ref().map(|v| format!(" {:?}", v.call)).unwrap_or_default();
        format!("{} {}{rank}{verdict}", b.name, b.tier.label())
    };
    if badges.is_empty() {
        return "none".into();
    }
    badges.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// What the creature makes of each card, or nothing without figures to go by. The better its tier, the
/// wider its eyes, and then the further up the champion's list it is. All of them look at the best one,
/// which looks at you.
pub fn faces(badges: &[Badge]) -> Vec<Option<Face>> {
    let called = |b: &Badge, calls: &[Call]| b.verdict.as_ref().is_some_and(|v| calls.contains(&v.call));
    let best = badges.iter().find(|b| called(b, &[Call::Take, Call::Keep])).map(|b| b.x + b.w / 2.);
    let one = |b: &Badge| {
        let good = match b.rank {
            Some((rank, of)) if of > 1 => 1. - (rank - 1) as f64 / (of - 1) as f64,
            _ if b.delta.is_finite() => crate::face::good(b.delta),
            _ => return None,
        };
        let aside = best.map_or(0., |x| x - (b.x + b.w / 2.));
        let gaze = if aside.abs() < b.w.max(1.) { [0., 0.1] } else { [aside.signum() as f64, 0.1] };
        Some(Face { mood: crate::face::mood(b.tier, good), gaze, asleep: false })
    };
    badges.iter().map(one).collect()
}

/// Where each layer is, how big, and its pixels.
pub type Layers = HashMap<isize, (i32, i32, i32, i32, Vec<u8>)>;
/// Debug (`--render`): keep each drawn layer here instead of showing windows. Nothing moves then, unless it's for
/// a film.
pub static CAPTURE: std::sync::Mutex<Option<Layers>> = std::sync::Mutex::new(None);
pub static FILM: AtomicBool = AtomicBool::new(false);

fn capturing() -> bool {
    CAPTURE.lock().map(|c| c.is_some()).unwrap_or(false)
}

pub fn spawn(cfg: Config, relics: RelicRef) -> OverlayHandle {
    let (tx, rx) = channel();
    let tid = Arc::new(AtomicU32::new(0));
    let tid2 = tid.clone();
    std::thread::Builder::new()
        .name("overlay".into())
        .spawn(move || {
            if let Err(e) = unsafe { run(cfg, rx, tid2, relics) } {
                log::error!("overlay stopped: {e}");
            }
        })
        .expect("spawn overlay");
    OverlayHandle { tx, tid }
}

/// By name and by kind, winit's: an Explorer window is called Mayhaps too if the app's folder is.
/// The other name is what a window left open by a version before 0.19 is called.
pub fn companion_hwnd() -> Option<HWND> {
    [crate::NAME, "Mayhem Companion"].map(windows::core::HSTRING::from).iter().find_map(|name| unsafe { FindWindowW(w!("Window Class"), name).ok().filter(|h| !h.is_invalid()) })
}

/// Show/raise the companion (starting it if needed), or minimise it if it's in front.
pub fn toggle_companion() {
    match companion_hwnd() {
        Some(hwnd) => unsafe {
            if GetForegroundWindow() == hwnd && !IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            } else {
                bring_to_front(hwnd);
            }
        },
        None => crate::spawn_self(&["--companion"]),
    }
}

/// Bring the companion to the front, starting it if it isn't running.
pub fn ensure_companion() {
    if crate::clock::simulated() {
        return;
    }
    match companion_hwnd() {
        Some(hwnd) => unsafe { bring_to_front(hwnd) },
        None => crate::spawn_self(&["--companion"]),
    }
}

pub fn focus_companion() {
    if let Some(hwnd) = companion_hwnd() {
        unsafe { bring_to_front(hwnd) }
    }
}

pub fn quit() -> ! {
    log::info!("quit");
    crate::ipc::send(&crate::ipc::ToCompanion::Close);
    unsafe {
        if let Some(nid) = TRAY.get() {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid.0);
        }
    }
    std::process::exit(0);
}

// ------------------------------------------------------------------ app icon + tray

struct TrayData(NOTIFYICONDATAW);
unsafe impl Send for TrayData {}
unsafe impl Sync for TrayData {}
static TRAY: std::sync::OnceLock<TrayData> = std::sync::OnceLock::new();
const WM_APP_TRAY: u32 = WM_APP + 2;
const WM_APP_TRAY_FWD: u32 = WM_APP + 3;
const WM_APP_RESTORE_TRAY: u32 = WM_APP + 4;
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

unsafe fn add_tray(hinst: HINSTANCE) -> Option<HWND> {
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("AramOverlayLayer"),
        w!("AramMayhemTray"),
        WS_POPUP,
        0,
        0,
        0,
        0,
        HWND::default(),
        HMENU::default(),
        hinst,
        None,
    )
    .ok()?;
    let nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        ..Default::default()
    };
    TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
    let _ = TRAY.set(TrayData(nid));
    update_tray(hinst, Activity::Offline, NIM_ADD);
    Some(hwnd)
}

unsafe fn update_tray(hinst: HINSTANCE, activity: Activity, action: NOTIFY_ICON_MESSAGE) {
    let Some(tray) = TRAY.get() else { return };
    let mut nid = tray.0;
    let size = GetSystemMetrics(SM_CXSMICON);
    let id = if activity == Activity::Mayhem { 1usize } else { 2 };
    if let Ok(handle) = LoadImageW(hinst, PCWSTR(id as *const u16), IMAGE_ICON, size, size, LR_SHARED) {
        nid.hIcon = HICON(handle.0);
    }
    for (slot, c) in nid.szTip.iter_mut().zip(format!("{} — {}", crate::NAME, activity.label()).encode_utf16()) {
        *slot = c;
    }
    let _ = Shell_NotifyIconW(action, &nid);
}

unsafe fn tray_menu(hwnd: HWND, activity: Activity) -> u32 {
    let Ok(menu) = CreatePopupMenu() else { return 0 };
    let label = windows::core::HSTRING::from(activity.label());
    let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, &label);
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let usage = windows::core::HSTRING::from(crate::runtime::usage());
    let _ = AppendMenuW(menu, MF_GRAYED, 0, &usage);
    if matches!(activity, Activity::Sleeping | Activity::UntilNext) {
        let _ = AppendMenuW(menu, MF_STRING, 7, w!("Resume now"));
    } else {
        let _ = AppendMenuW(menu, MF_STRING, 5, w!("Sleep until I resume"));
        let _ = AppendMenuW(menu, MF_STRING, 6, w!("Pause until next game"));
    }
    let _ = AppendMenuW(menu, MF_STRING, 1, w!("Open Mayhaps"));
    let flags = if activity == Activity::Mayhem { MF_STRING } else { MF_GRAYED };
    let _ = AppendMenuW(menu, flags, 2, w!("Show / hide in-game panel"));
    let flags = if crate::setup::starts_with_windows() { MF_STRING | MF_CHECKED } else { MF_STRING };
    let _ = AppendMenuW(menu, flags, 3, w!("Start with Windows"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, 4, w!("Quit"));
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, None);
    let _ = DestroyMenu(menu);
    cmd.0 as u32
}

unsafe fn bring_to_front(hwnd: HWND) {
    if IsIconic(hwnd).as_bool() {
        let _ = ShowWindow(hwnd, SW_RESTORE);
    } else {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
    let _ = SetForegroundWindow(hwnd);
}

pub fn parse_hotkey(text: &str) -> Option<(u32, u32)> {
    let parts: Vec<String> = text.split('+').map(|p| p.trim().to_ascii_lowercase()).collect();
    let (key, mods) = parts.split_last()?;
    let mut m = MOD_NOREPEAT.0;
    for p in mods {
        m |= match p.as_str() {
            "alt" => MOD_ALT.0,
            "ctrl" | "control" => MOD_CONTROL.0,
            "shift" => MOD_SHIFT.0,
            "win" => MOD_WIN.0,
            _ => return None,
        };
    }
    let vk = if let Some(n) = key.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        if !(1..=24).contains(&n) {
            return None;
        }
        0x6F + n
    } else {
        match key.as_str() {
            "space" => 0x20,
            "tab" => 0x09,
            "insert" => 0x2D,
            "home" => 0x24,
            "end" => 0x23,
            "pageup" => 0x21,
            "pagedown" => 0x22,
            "`" => 0xC0,
            k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => k.to_ascii_uppercase().chars().next()? as u32,
            _ => return None,
        }
    };
    Some((m, vk))
}

// ------------------------------------------------------------------ drawing helpers

fn rt_props() -> D2D1_RENDER_TARGET_PROPERTIES {
    D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0,
        dpiY: 96.0,
        usage: D2D1_RENDER_TARGET_USAGE_NONE,
        minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
    }
}

fn dib_info(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn color(rgb: [u8; 3], a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: rgb[0] as f32 / 255.0, g: rgb[1] as f32 / 255.0, b: rgb[2] as f32 / 255.0, a }
}

// the window's colours, see ui/widgets.rs
const PANEL: [u8; 3] = [0x16, 0x0a, 0x31];
const CARD: [u8; 3] = [0x1f, 0x10, 0x42];
const CARD_HI: [u8; 3] = [0x36, 0x1a, 0x70];
const LIT: [u8; 3] = [0x4f, 0x29, 0xa0];
/// How often the shortcuts are looked at while a match is on, in ms.
const KEYS_EVERY: u32 = 30;

const FG: [u8; 3] = [0xff, 0xfd, 0xf8];
const DIM: [u8; 3] = [0xc0, 0xb2, 0xe0];
const GOOD: [u8; 3] = [0x2f, 0xe3, 0x9b];
const BAD: [u8; 3] = [0xff, 0x5c, 0x6c];
const FUR: [u8; 3] = [0x6a, 0x1b, 0xe0];
/// How wide a badge is at least, of the way from one card to the next.
const WIDE: f32 = 0.86;

struct Text {
    layout: IDWriteTextLayout,
    w: f32,
    h: f32,
    /// From the top to what the first line stands on.
    base: f32,
}

struct Painter {
    d2d: ID2D1Factory,
    kind: D2D1_RENDER_TARGET_TYPE,
    /// Gone for good once the graphics driver is updated or crashes.
    rt: ID2D1DCRenderTarget,
    /// When there was last a new one.
    renewed: Option<std::time::Instant>,
    dw: IDWriteFactory,
    /// The app's own font.
    own: Option<IDWriteFontCollection1>,
    formats: HashMap<(u32, i32), IDWriteTextFormat>,
    /// The creature in every mood, by how many pixels wide.
    faces: HashMap<usize, Vec<Blank>>,
    /// All pictures of every tier's letter, by how big the type is in tenths of a pixel.
    ranks: HashMap<u32, [Vec<Ready>; 7]>,
}

/// Windows can't load a font from memory before 10 version 1703. There, everything is in Segoe UI.
unsafe fn own_font(dw: &IDWriteFactory) -> windows::core::Result<IDWriteFontCollection1> {
    let dw: IDWriteFactory5 = dw.cast()?;
    let loader = dw.CreateInMemoryFontFileLoader()?;
    dw.RegisterFontFileLoader(&loader)?;
    let set = dw.CreateFontSetBuilder()?;
    for font in [FONT, SEMI, MEDIUM] {
        set.AddFontFile(&loader.CreateInMemoryFontFileReference(&dw, font.as_ptr().cast(), font.len() as u32, None)?)?;
    }
    dw.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)
}

/// For titles and numbers, for names, and for the rest.
const TITLE: DWRITE_FONT_WEIGHT = DWRITE_FONT_WEIGHT_EXTRA_BOLD;
const NAME: DWRITE_FONT_WEIGHT = DWRITE_FONT_WEIGHT_SEMI_BOLD;
const PLAIN: DWRITE_FONT_WEIGHT = DWRITE_FONT_WEIGHT_MEDIUM;

impl Painter {
    /// `kind` says whether the graphics card does the work, which takes a quarter of a second to set up.
    unsafe fn new(kind: D2D1_RENDER_TARGET_TYPE) -> windows::core::Result<Painter> {
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        // one of its own, so the font goes when it does
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
        let own = own_font(&dw).inspect_err(|e| log::warn!("overlay font: {e}")).ok();
        let rt = Self::target(&d2d, kind)?;
        Ok(Painter { d2d, kind, rt, renewed: None, dw, own, formats: HashMap::new(), faces: HashMap::new(), ranks: HashMap::new() })
    }

    unsafe fn target(d2d: &ID2D1Factory, kind: D2D1_RENDER_TARGET_TYPE) -> windows::core::Result<ID2D1DCRenderTarget> {
        let rt = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES { r#type: kind, ..rt_props() })?;
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        Ok(rt)
    }

    /// Something couldn't be drawn, so from here on it's done on a new target. Making one takes a moment and the
    /// graphics card may need longer than that, so it isn't tried all the time.
    unsafe fn renew(&mut self, e: windows::core::Error) -> windows::core::Result<()> {
        if self.renewed.is_some_and(|at| at.elapsed().as_secs() < 5) {
            return Err(e);
        }
        log::warn!("overlay: starting over, as it couldn't draw: {e}");
        self.renewed = Some(std::time::Instant::now());
        self.rt = Self::target(&self.d2d, self.kind).inspect_err(|e| log::warn!("overlay: that didn't work either: {e}"))?;
        Ok(())
    }

    unsafe fn text(&mut self, s: &str, size: f32, weight: DWRITE_FONT_WEIGHT) -> Text {
        let key = ((size * 10.0) as u32, weight.0);
        if !self.formats.contains_key(&key) {
            let family = windows::core::HSTRING::from(if self.own.is_some() { FONT_NAME } else { "Segoe UI" });
            let own = self.own.as_ref().and_then(|c| c.cast::<IDWriteFontCollection>().ok());
            let f = self
                .dw
                .CreateTextFormat(&family, own.as_ref(), weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us"))
                .expect("text format");
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            self.formats.insert(key, f);
        }
        let wide: Vec<u16> = s.encode_utf16().collect();
        let layout = self.dw.CreateTextLayout(&wide, &self.formats[&key], 4000.0, 1000.0).expect("text layout");
        let (mut m, mut line, mut lines) = (DWRITE_TEXT_METRICS::default(), [DWRITE_LINE_METRICS::default()], 0);
        let _ = layout.GetMetrics(&mut m);
        let _ = layout.GetLineMetrics(Some(&mut line), &mut lines);
        Text { layout, w: m.widthIncludingTrailingWhitespace, h: m.height, base: line[0].baseline }
    }

    /// Text that breaks into lines `width` wide.
    unsafe fn block(&mut self, s: &str, size: f32, weight: DWRITE_FONT_WEIGHT, width: f32) -> Text {
        let t = self.text(s, size, weight);
        let _ = t.layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
        let _ = t.layout.SetMaxWidth(width);
        let mut m = DWRITE_TEXT_METRICS::default();
        let _ = t.layout.GetMetrics(&mut m);
        Text { w: m.widthIncludingTrailingWhitespace, h: m.height, ..t }
    }

    /// Without one there's nothing to draw with. Then the drawing fails as a whole in the end.
    unsafe fn brush(&self, rgb: [u8; 3], a: f32) -> Option<ID2D1SolidColorBrush> {
        self.rt.CreateSolidColorBrush(&color(rgb, a), None).ok()
    }

    unsafe fn fill(&self, x: f32, y: f32, w: f32, h: f32, r: f32, rgb: [u8; 3], a: f32) {
        let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, radiusX: r, radiusY: r };
        if let Some(brush) = self.brush(rgb, a) {
            self.rt.FillRoundedRectangle(&rr, &brush);
        }
    }

    unsafe fn stroke(&self, x: f32, y: f32, w: f32, h: f32, r: f32, rgb: [u8; 3], width: f32) {
        let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, radiusX: r, radiusY: r };
        if let Some(brush) = self.brush(rgb, 1.) {
            self.rt.DrawRoundedRectangle(&rr, &brush, width, None);
        }
    }

    /// A picture with its top left corner there.
    unsafe fn picture(&self, pixels: &[[u8; 4]], [wide, high]: [usize; 2], x: f32, y: f32) {
        let pixels: Vec<[u8; 4]> = pixels.iter().map(|[r, g, b, a]| [*b, *g, *r, *a]).collect();
        let (size, kind) = (D2D_SIZE_U { width: wide as u32, height: high as u32 }, D2D1_BITMAP_PROPERTIES { pixelFormat: rt_props().pixelFormat, dpiX: 96., dpiY: 96. });
        if let Ok(picture) = self.rt.CreateBitmap(size, Some(pixels.as_ptr().cast()), size.width * 4, &kind) {
            let (x, y) = (x.round(), y.round()); // pixel on pixel, or the fur goes soft
            let at = D2D_RECT_F { left: x, top: y, right: x + wide as f32, bottom: y + high as f32 };
            self.rt.DrawBitmap(&picture, Some(&at), 1., D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
    }

    /// The creature, standing at the bottom of a box this big, whose top left corner is here. Its hair, flames
    /// and lightning stick out of that. `time` is for what doesn't keep still.
    unsafe fn face(&mut self, face: Face, time: f64, size: f32, x: f32, y: f32) {
        let side = size.round() as usize;
        let all = self.faces.entry(side).or_insert_with(|| Blank::all(side));
        let blank = &all[face.at(time)];
        let more = blank.size() as f32 - side as f32;
        let (pixels, size) = (blank.looking(face.gaze), [blank.size(); 2]);
        self.picture(&pixels, size, x - more / 2., y - more);
    }

    /// The light behind it, in a box whose upper corners are round. `back` is what color that has.
    unsafe fn glow(&self, mood: f64, middle: [f32; 2], edges: [f32; 4], round: f32, [back, light]: [[u8; 3]; 2]) {
        let bright = glow(mood);
        if bright == 0. {
            return;
        }
        let light = std::array::from_fn(|i| (back[i] as f32 + (light[i] as f32 - back[i] as f32) * bright).round() as u8);
        let at = |p: &[f32; 2]| D2D_POINT_2F { x: p[0], y: p[1] };
        let path = || -> windows::core::Result<ID2D1PathGeometry> {
            let path = self.rt.GetFactory()?.CreatePathGeometry()?;
            let sink = path.Open()?;
            for ray in rays(middle, &outline(edges, [round, round, 0., 0.]), 0.) {
                sink.BeginFigure(at(&ray[0]), D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLines(&ray[1..].iter().map(at).collect::<Vec<_>>());
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
            sink.Close()?;
            Ok(path)
        };
        if let (Ok(path), Some(brush)) = (path(), self.brush(light, 1.)) {
            self.rt.FillGeometry(&path, &brush, None);
        }
    }

    unsafe fn draw(&self, t: &Text, x: f32, y: f32, rgb: [u8; 3]) {
        if let Some(brush) = self.brush(rgb, 1.) {
            self.ink(t, x, y, &brush);
        }
    }

    unsafe fn ink(&self, t: &Text, x: f32, y: f32, brush: impl windows::core::Param<ID2D1Brush>) {
        self.rt.DrawTextLayout(D2D_POINT_2F { x, y }, &t.layout, brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
    }

    /// From one colour to another further down.
    unsafe fn blend(&self, [top, bottom]: [f32; 2], [from, to]: [[u8; 3]; 2]) -> windows::core::Result<ID2D1LinearGradientBrush> {
        let stops = [(0., from), (1., to)].map(|(position, rgb)| D2D1_GRADIENT_STOP { position, color: color(rgb, 1.) });
        let stops = self.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let [start, end] = [top, bottom].map(|y| D2D_POINT_2F { x: 0., y });
        self.rt.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: start, endPoint: end }, None, &stops)
    }

    /// The letter of a tier, as in the window: `t` is what it takes up in type of this size, from this corner.
    /// `which` is the picture of it.
    unsafe fn rank(&mut self, t: &Text, size: f32, x: f32, y: f32, tier: Tier, which: usize) {
        if size >= LEAST {
            let all = self.ranks.entry((size * 10.) as u32).or_insert_with(|| {
                let ranks = Ranks::open();
                Tier::ALL.map(|tier| (0..art::pictures(tier)).map(|i| ranks.at(tier, i, size)).collect())
            });
            let (pixels, wide) = all[tier as usize][which].clone();
            // the middle of a capital
            let [left, top, ..] = rank_box([x + t.w / 2., y + t.base - size * 0.33], size);
            return self.picture(&pixels, wide, left, top);
        }
        let deep = (t.h * 0.07).max(1.5);
        for down in (1..=deep.ceil() as usize).rev() {
            self.draw(t, x, y - deep / 2. + (down as f32).min(deep), tier.edge_rgb());
        }
        let y = y - deep / 2.;
        // from the top of a capital to what it stands on
        match self.blend([y + t.base * 0.25, y + t.base], [tier.top_rgb(), tier.rgb()]) {
            Ok(brush) if tier.top_rgb() != tier.rgb() => self.ink(t, x, y, &brush),
            _ => self.draw(t, x, y, tier.rgb()),
        }
    }

    /// Two parts: what's at the top in one colour, and the rest, which begins at `cut`, in another.
    /// `edge` is how much of the first goes around the second.
    #[allow(clippy::too_many_arguments)]
    unsafe fn sheet(&self, y: f32, w: f32, h: f32, r: f32, cut: f32, edge: f32, head: [u8; 3], body: [u8; 3]) {
        let within = |top: f32, bottom: f32| self.rt.PushAxisAlignedClip(&D2D_RECT_F { left: 0., top, right: w, bottom }, D2D1_ANTIALIAS_MODE_ALIASED);
        // without an edge it ends where the other begins, or it shows through at the corners
        within(0., if edge > 0. { h } else { cut });
        self.fill(0., y, w, h - y, r, head, 1.);
        self.rt.PopAxisAlignedClip();
        within(cut, h);
        self.fill(edge, y, w - 2. * edge, h - y - edge, r - edge, body, 1.);
        self.rt.PopAxisAlignedClip();
    }
}

/// A picture in memory that a window can show.
struct Canvas {
    mem: HDC,
    dib: HBITMAP,
    /// What was in there before.
    old: HGDIOBJ,
    bits: *const u8,
    size: [i32; 2],
}

impl Canvas {
    /// If it can't be drawn it's tried once more, after starting over.
    unsafe fn new(painter: &mut Painter, size: [i32; 2], draw: impl Fn(&mut Painter)) -> Option<Canvas> {
        let [w, h] = size.map(|k| k.max(1));
        let mem = CreateCompatibleDC(HDC::default());
        let mut bits = std::ptr::null_mut();
        let Ok(dib) = CreateDIBSection(mem, &dib_info(w, h), DIB_RGB_COLORS, &mut bits, HANDLE::default(), 0) else {
            let _ = DeleteDC(mem);
            return None;
        };
        let canvas = Canvas { mem, dib, old: SelectObject(mem, dib), bits: bits.cast(), size: [w, h] };
        let once = |p: &mut Painter| {
            p.rt.BindDC(mem, &RECT { left: 0, top: 0, right: w, bottom: h })?;
            p.rt.BeginDraw();
            p.rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            draw(p);
            p.rt.EndDraw(None, None)
        };
        once(painter).or_else(|e| painter.renew(e).and_then(|_| once(painter))).ok()?;
        Some(canvas)
    }

    /// Blue, green and red multiplied by how solid the pixel is, which comes last.
    fn pixels(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.bits, (self.size[0] * self.size[1] * 4) as usize) }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.mem, self.old);
            let _ = DeleteObject(self.dib);
            let _ = DeleteDC(self.mem);
        }
    }
}

// ------------------------------------------------------------------ one badge

/// When a badge is drawn: how long ago its card was dealt, and the time for what doesn't keep still, both
/// in seconds.
#[derive(Clone, Copy)]
struct Moment {
    age: f64,
    time: f64,
}
/// Once everything is where it belongs.
const SETTLED: Moment = Moment { age: 9., time: 0. };
/// How long a badge takes to slide in.
const SLIDES: f64 = 0.16;

/// One card's badge: how big it is, how much of that is only there for what sticks out at the top, and what
/// draws it. Everything on it is measured in `u`. The card to take is yellow.
unsafe fn badge<'a>(
    p: &mut Painter,
    b: &'a Badge,
    face: Option<Face>,
    cfg: &Config,
    u: f32,
    card_w: f32,
    when: Moment,
) -> ([f32; 2], f32, impl Fn(&mut Painter) + 'a) {
    let pad = u * 0.55;
    let compact = cfg.badge_mode == "Compact";
    // the one thing to read first: what to do with this card
    let verdict = b.verdict.as_ref().filter(|_| cfg.badge_verdict).map(|v| {
        let head = p.text(v.call.label(), u * 1.1, TITLE);
        let why = (!compact).then(|| p.text(&v.why.replace(" · ", ", "), u * 0.66, NAME));
        (v, head, why)
    });
    let best = verdict.as_ref().is_some_and(|(v, ..)| v.call.best());
    let edge = if best { (u * 0.15).round().max(2.) } else { 0. };
    let strip = verdict.as_ref().map_or(0., |(_, head, why)| (edge + head.h + why.as_ref().map_or(0., |t| t.h * 0.9) + u * 0.3).round());
    // it stands on the figures, and sticks out at the top: more on the best one, where it's bigger
    let face = face.filter(|_| strip > 0. && cfg.badge_face);
    let face_w = if face.is_some() { (strip * if best { 1.34 } else { 1.12 }).round() } else { 0. };
    // and it jumps when it's good
    let high = face.map_or(1., |f| f.room() + if f.room() > 1. { 0.2 } else { 0. });
    let over = (face_w * (high - FEET) - strip).max(0.).ceil();
    let left = if face.is_some() { pad * 0.5 + face_w + pad * 0.6 } else { pad * 1.2 } + edge;
    let (bar, gap) = (u * 0.3, u * 0.14);
    let strip_w = verdict.as_ref().map_or(0., |(_, head, why)| {
        left + (head.w + pad * 2.2 + 3. * (bar + gap)).max(why.as_ref().map_or(0., |t| t.w) + pad) + edge
    });

    let type_size = u * 2.4;
    let letter = p.text(b.tier.label(), type_size, TITLE);
    let shard = crate::advisor::shard(b.aug_id).is_some();
    let wr = if shard {
        "Stat fit".into()
    } else if b.wr.is_finite() {
        format!("{:.1}%", b.wr * 100.0)
    } else {
        "no data".into()
    };
    let wr = p.text(&wr, u * 1.15, TITLE);
    let sub = match (b.round, b.global) {
        (_, true) => "all champions".to_string(),
        (Some(r), _) if !b.build.is_empty() => format!("round {r}, {}", b.build),
        (Some(r), _) => format!("round {r} win rate"),
        (None, _) if !b.build.is_empty() => format!("with {}", b.build),
        (None, _) => "win rate".to_string(),
    };
    let sub = p.text(if shard { "estimate" } else { &sub }, u * 0.62, NAME);
    let place = b.rank.map(|(r, of)| (rank_band(r, of), p.text(&ordinal(r), u * 1.0, TITLE), p.text(&format!("of {of}"), u * 0.62, NAME)));
    let row = u * 2.4;
    // letters that aren't as wide still stand under each other
    let letter_w = letter.w.max(u * 1.6);
    let place_w = place.as_ref().map_or(0., |(_, a, b)| a.w.max(b.w) + pad * 1.6);
    let row_w = pad * 2. + letter_w + pad + wr.w.max(sub.w) + pad + place_w + edge * 2.;

    // what kind of card it is, and what there is to know about it with yours
    let kinds = b.kinds.join(", ");
    let some = if cfg.badge_mode == "Detailed" { 6 } else { 3 };
    let notes = b.note.split(" · ").filter(|s| !s.is_empty()).take(some).map(|s| (s, FG));
    let lines: Vec<_> = std::iter::once((kinds.as_str(), DIM))
        .filter(|k| !k.0.is_empty())
        .chain(notes)
        .filter(|_| !compact)
        .map(|(s, ink)| (p.text(s, u * 0.67, NAME), ink))
        .collect();
    let line = u * 0.95;

    let w = lines.iter().fold(card_w.max(row_w).max(strip_w), |w, (t, _)| w.max(t.w + u + edge * 2.)).ceil();
    let cut = over + strip;
    let foot = if lines.is_empty() { u * 0.15 } else { u * 0.32 };
    let h = (cut + u * 0.1 + row + line * lines.len() as f32 + foot + edge).ceil();
    let tier = b.tier;
    let draw = move |p: &mut Painter| {
        let round = u * 0.34;
        p.sheet(over, w, h, round, cut, edge, if best { YELLOW } else if strip > 0. { CARD_HI } else { CARD }, CARD);
        let stands = [edge + pad * 0.5, cut - face_w * (1. - FEET)];
        let (mood, up) = face.map_or((0., 0.), |f| reacts(f.mood, when.age));
        p.glow(mood, stands.map(|at| at + face_w / 2.), [0., over, w, cut], round, if best { [YELLOW, LIGHT] } else { [CARD_HI, LIT] });
        if let Some((v, head, why)) = &verdict {
            let (ink, small) = if best { (INK, INK) } else { (v.call.rgb(), DIM) };
            let y = over + edge + u * 0.12;
            p.draw(head, left, y, ink);
            if let Some(why) = why {
                p.draw(why, left, y + head.h * 0.96, small);
            }
            // how sure the samples are: one to three bars
            for i in 0..3 {
                let tall = u * (0.3 + 0.22 * i as f32);
                let x = w - edge - pad - (3 - i) as f32 * (bar + gap) + gap;
                p.fill(x, y + head.base - tall, bar, tall, 1.0, ink, if i < v.sure as usize { 1.0 } else { 0.3 });
            }
        }
        let mid = cut + u * 0.1 + row / 2.;
        p.rank(&letter, type_size, edge + pad + (letter_w - letter.w) / 2., mid - letter.h / 2., tier, art::at(tier, when.time).0);
        let x = edge + pad * 2. + letter_w;
        let y = mid - (wr.h + sub.h * 0.88) / 2.;
        p.draw(&wr, x, y, FG);
        p.draw(&sub, x, y + wr.h * 0.94, DIM);
        if let Some((band, big, small)) = &place {
            let (back, ink) = match band {
                1 => (GOOD, INK),
                -1 => (BAD, INK),
                _ => (CARD_HI, FG),
            };
            let x = w - edge - pad * 0.75 - place_w;
            p.fill(x, mid - row / 2. + u * 0.14, place_w, row - u * 0.28, u * 0.24, back, 1.);
            let y = mid - (big.h + small.h * 0.85) / 2.;
            p.draw(big, x + (place_w - big.w) / 2., y, ink);
            p.draw(small, x + (place_w - small.w) / 2., y + big.h * 0.9, ink);
        }
        for (i, (t, ink)) in lines.iter().enumerate() {
            p.draw(t, (w - t.w) / 2., mid + row / 2. + line * i as f32, *ink);
        }
        if let Some(face) = face {
            p.face(Face { mood, ..face }, when.time, face_w, stands[0], stands[1] - up as f32 * face_w);
        }
    };
    ([w, h], over, draw)
}

/// A made-up card worth taking.
fn example() -> Badge {
    Badge {
        note: "Pair with Terror, +4.2 pts · Needs Infinity Edge · ★ 5/5 · 1240 games".into(),
        aug_id: 0,
        name: "Jeweled Gauntlet".into(),
        x: 0.,
        y: 0.,
        w: 0.,
        h: 0.,
        tier: Tier::SPlus,
        wr: 0.584,
        delta: 0.07,
        round: Some(3),
        global: false,
        rank: Some((2, 47)),
        kinds: vec!["AP".into(), "Cooldown".into()],
        verdict: Some(crate::draft::Verdict { call: Call::Take, why: "3.4 pts ahead".into(), sure: 3 }),
        build: "crit".into(),
    }
}

/// How badges look with these settings, for the page where you choose them: the size, and pixels with
/// red, green and blue multiplied by how solid they are. From one card to the next is `pitch`.
pub fn sample(cfg: &Config, pitch: f32) -> Option<([usize; 2], Vec<[u8; 4]>)> {
    let b = example();
    let face = faces(std::slice::from_ref(&b))[0];
    unsafe {
        // while somebody drags the slider there's one of these every frame
        let mut p = Painter::new(D2D1_RENDER_TARGET_TYPE_SOFTWARE).inspect_err(|e| log::warn!("no badge to show: {e}")).ok()?;
        let ([w, h], _, draw) = badge(&mut p, &b, face, cfg, pitch / 19. * cfg.badge_scale, pitch * WIDE, SETTLED);
        let made = Canvas::new(&mut p, [w as i32, h as i32], draw)?;
        Some((made.size.map(|k| k as usize), made.pixels().chunks_exact(4).map(|c| [c[2], c[1], c[0], c[3]]).collect()))
    }
}

// ------------------------------------------------------------------ layered windows

struct Layer {
    hwnd: HWND,
    visible: bool,
    rect: (i32, i32, i32, i32),
}

impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_NCHITTEST {
        return LRESULT(HTTRANSPARENT as isize);
    }
    if msg >= 0xc000 && msg == TASKBAR_CREATED.load(Ordering::Relaxed) && TRAY.get().is_some_and(|tray| tray.0.hWnd == hwnd) {
        let _ = PostThreadMessageW(GetCurrentThreadId(), WM_APP_RESTORE_TRAY, wp, lp);
        return LRESULT(0);
    }
    if msg == WM_APP_TRAY {
        let _ = PostThreadMessageW(GetCurrentThreadId(), WM_APP_TRAY_FWD, wp, lp);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

/// Windows announces shortcuts, but in some matches League keeps them from getting here. So in the game the keys
/// are looked at as well, and whichever notices a press first counts.
#[derive(Default)]
struct Presses {
    held: Vec<i32>,
    /// What was pressed last, whether Windows announced it, and when.
    last: Option<(i32, bool, std::time::Instant)>,
}

impl Presses {
    /// Is this a new press, and not the other way of noticing the last one?
    fn is_new(&mut self, id: i32, announced: bool, now: std::time::Instant) -> bool {
        let echo = self.last.is_some_and(|(i, a, at)| i == id && a != announced && now.duration_since(at).as_millis() < 250);
        if !echo {
            self.last = Some((id, announced, now));
        }
        !echo
    }

    /// Has it just gone down?
    fn went_down(&mut self, id: i32, down: bool) -> bool {
        let was = self.held.contains(&id);
        if down && !was {
            self.held.push(id);
        } else if !down {
            self.held.retain(|k| *k != id);
        }
        down && !was
    }
}

#[test]
fn a_press_counts_once_however_it_is_noticed() {
    let (mut p, t) = (Presses::default(), std::time::Instant::now());
    let at = |ms| t + std::time::Duration::from_millis(ms);
    assert!(p.is_new(1, true, at(0)) && !p.is_new(1, false, at(20)));
    // twice in a row, and another key right after
    assert!(p.is_new(1, true, at(150)) && !p.is_new(1, false, at(170)) && p.is_new(4, false, at(180)));
    // when Windows never says anything
    assert!(p.is_new(1, false, at(1000)) && p.is_new(1, false, at(1150)));
    assert!(p.went_down(1, true) && !p.went_down(1, true) && !p.went_down(1, false) && p.went_down(1, true));
}

/// Opens the panel on death and closes it again, without fighting the player's own F8.
#[derive(Default)]
struct AutoPanel {
    /// We opened it, so we close it.
    ours: bool,
    /// Closed by hand: leave it closed until the next death.
    muted: bool,
}

impl AutoPanel {
    fn by_hand(&mut self, shown: bool) {
        self.muted = !shown;
        self.ours = false;
    }

    fn death(&mut self, dead: bool, cards: bool, shown: bool) -> Option<bool> {
        if !dead {
            self.muted = false;
        }
        let want = dead && !cards && !self.muted;
        if want && !shown {
            self.ours = true;
            Some(true)
        } else if !want && self.ours {
            self.ours = false;
            shown.then_some(false)
        } else {
            None
        }
    }
}

#[test]
fn death_panel_never_overrides_the_player() {
    let mut p = AutoPanel::default();
    assert_eq!(p.death(true, false, false), Some(true));
    assert_eq!(p.death(true, true, true), Some(false)); // out of the way of the cards
    assert_eq!(p.death(true, false, false), Some(true));
    assert_eq!(p.death(false, false, true), Some(false));
    // closed by hand: stays closed for this death only
    assert_eq!(p.death(true, false, false), Some(true));
    p.by_hand(false);
    assert_eq!(p.death(true, false, false), None);
    assert_eq!(p.death(false, false, false), None);
    assert_eq!(p.death(true, false, false), Some(true));
    // opened by hand: respawning doesn't close it
    let mut p = AutoPanel::default();
    p.by_hand(true);
    assert_eq!(p.death(true, false, true), None);
    assert_eq!(p.death(false, false, true), None);
}

/// A badge that's up.
struct Dealt {
    badge: Badge,
    face: Option<Face>,
    since: std::time::Instant,
    /// Once it has settled it goes through these over and over, as its letter does. Most have one. With each
    /// goes where it belongs.
    pictures: Vec<Option<(Canvas, [i32; 2])>>,
    /// The one that's on the screen.
    up: Option<usize>,
}

impl Dealt {
    /// What it looks like at some moment, and where that goes. `place` is as in `Overlay`.
    unsafe fn picture(&self, p: &mut Painter, cfg: &Config, [u, card_w, bottom]: [f32; 3], when: Moment) -> Option<(Canvas, [i32; 2])> {
        let ([w, h], over, draw) = badge(p, &self.badge, self.face, cfg, u, card_w, when);
        // what sticks out at the top may be off the screen, the badge itself may not
        let at = [self.badge.x + self.badge.w / 2.0 - w / 2.0, (bottom - h).max(-over)];
        Some((Canvas::new(p, [w as i32, h as i32], draw)?, at.map(|k| k as i32)))
    }
}

struct Overlay {
    cfg: Config,
    hinst: HINSTANCE,
    painter: Option<Painter>,
    activity: Activity,
    raise_timer: usize,
    relic_timer: usize,
    /// Runs while something on a badge moves.
    move_timer: usize,
    keys_timer: usize,
    presses: Presses,
    game_keys: Vec<(i32, String)>,
    badges: Vec<Layer>,
    dealt: Vec<Dealt>,
    /// How big things on them are, how wide they are at least and where they end.
    badge_place: [f32; 3],
    panel: Option<Layer>,
    panel_content: Option<PanelContent>,
    panel_shown: bool,
    /// Only the next buy, as it opens by itself. Opened by hand it's all there.
    panel_brief: bool,
    auto_panel: AutoPanel,
    dpi_scale: f32,
    view: View,
    follow: bool,
    suspended: bool,
    relics: RelicRef,
    relic_layer: Option<Layer>,
    relic_key: String,
    hud: Hud,
    hud_layer: Option<Layer>,
    /// What the strip shows now; None = nothing.
    hud_drawn: Option<Hud>,
    matchup: Option<MatchCard>,
    match_layer: Option<Layer>,
}

fn game_bindings(cfg: &Config) -> Vec<(i32, String)> {
    let mut keys = vec![(1, cfg.panel_hotkey.clone()), (4, cfg.capture_hotkey.clone()), (5, cfg.rescan_hotkey.clone())];
    keys.extend(cfg.relic_hotkeys.iter().take(4).enumerate().map(|(i, k)| (11 + i as i32, k.clone())));
    keys
}

unsafe fn register_key(id: i32, combo: &str) {
    if combo.trim().is_empty() {
        return;
    }
    match parse_hotkey(combo) {
        Some((m, vk)) => {
            if RegisterHotKey(HWND::default(), id, HOT_KEY_MODIFIERS(m), vk).is_err() {
                log::error!("hotkey {combo} is taken by another app; change it in config.json");
            }
        }
        None => log::error!("can't parse hotkey {combo}"),
    }
}

impl Overlay {
    fn new(cfg: Config, hinst: HINSTANCE, relics: RelicRef, game_keys: Vec<(i32, String)>, dpi_scale: f32) -> Self {
        Self {
            cfg,
            hinst,
            painter: None,
            activity: Activity::Offline,
            raise_timer: 0,
            relic_timer: 0,
            move_timer: 0,
            keys_timer: 0,
            presses: Default::default(),
            game_keys,
            badges: vec![],
            dealt: vec![],
            badge_place: [0.; 3],
            panel: None,
            panel_content: None,
            panel_shown: false,
            panel_brief: false,
            auto_panel: Default::default(),
            dpi_scale,
            view: View::primary(),
            follow: false,
            suspended: false,
            relics,
            relic_layer: None,
            relic_key: String::new(),
            hud: Default::default(),
            hud_layer: None,
            hud_drawn: None,
            matchup: None,
            match_layer: None,
        }
    }

    unsafe fn start_rendering(&mut self) -> windows::core::Result<()> {
        self.painter = Some(Painter::new(D2D1_RENDER_TARGET_TYPE_DEFAULT)?);
        self.raise_timer = SetTimer(HWND::default(), 0, 1500, None);
        self.relic_timer = SetTimer(HWND::default(), 0, 200, None);
        if !capturing() {
            for (id, combo) in &self.game_keys {
                register_key(*id, combo);
            }
            self.keys_timer = SetTimer(HWND::default(), 0, KEYS_EVERY, None);
        }
        Ok(())
    }

    unsafe fn set_activity(&mut self, next: Activity) {
        if next == self.activity {
            return;
        }
        if next == Activity::Mayhem {
            if let Err(e) = self.start_rendering() {
                log::error!("overlay unavailable: {e}");
                return;
            }
        } else if self.activity == Activity::Mayhem {
            self.keep_moving(None);
            self.dealt.clear();
            for timer in [self.raise_timer, self.relic_timer, self.keys_timer].into_iter().filter(|t| *t != 0) {
                let _ = KillTimer(HWND::default(), timer);
            }
            self.keys_timer = 0;
            self.presses = Default::default();
            self.raise_timer = 0;
            self.relic_timer = 0;
            for (id, _) in &self.game_keys {
                let _ = UnregisterHotKey(HWND::default(), *id);
            }
            self.badges.clear();
            self.panel = None;
            self.panel_shown = false;
            self.auto_panel = Default::default();
            self.panel_content = None;
            self.relic_layer = None;
            self.relic_key.clear();
            self.hud = Default::default();
            self.hud_layer = None;
            self.hud_drawn = None;
            self.matchup = None;
            self.match_layer = None;
            self.follow = false;
            self.suspended = false;
            self.view = View::primary();
            self.dpi_scale = self.view.dpi as f32 / 96.;
            self.painter = None;
            crate::scan::OWN_WINDOWS.lock().unwrap().clear();
        }
        if self.activity == Activity::Mayhem && self.cfg.trim_on_idle {
            crate::runtime::trim();
        }
        crate::runtime::ACTIVE.store(next == Activity::Mayhem, Ordering::Relaxed);
        self.activity = next;
        log::info!("service: {}", next.label());
        update_tray(self.hinst, next, NIM_MODIFY);
    }

    unsafe fn new_layer(&self) -> Layer {
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("AramOverlayLayer"),
            w!(""),
            WS_POPUP,
            0,
            0,
            1,
            1,
            HWND::default(),
            HMENU::default(),
            self.hinst,
            None,
        )
        .expect("overlay window");
        if self.cfg.hide_from_capture {
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        }
        Layer { hwnd, visible: false, rect: (0, 0, 0, 0) }
    }

    /// Draws it this big, puts it there and shows it if it's wanted. If it can't be drawn nothing is shown, not
    /// even what was there before, as that's no longer true.
    unsafe fn present(painter: &mut Painter, layer: &mut Layer, wanted: bool, [x, y, w, h]: [i32; 4], draw: impl Fn(&mut Painter)) -> bool {
        let made = Canvas::new(painter, [w, h], draw);
        if let Some(made) = &made {
            Self::put(layer, made, [x, y], 1.);
        }
        let shown = wanted && made.is_some();
        if layer.visible != shown {
            Self::show(layer, shown);
        }
        made.is_some()
    }

    /// What the window shows, and where it is. `solid` goes from 0, when there's nothing to see, to 1.
    unsafe fn put(layer: &mut Layer, made: &Canvas, [x, y]: [i32; 2], solid: f32) {
        let [w, h] = made.size;
        let solid = (solid.clamp(0., 1.) * 255.) as u8;
        if let Ok(mut cap) = CAPTURE.lock() {
            if let Some(cap) = cap.as_mut() {
                let pixels = made.pixels().iter().map(|p| (*p as u32 * solid as u32 / 255) as u8);
                cap.insert(layer.hwnd.0 as isize, (x, y, w, h, pixels.collect()));
            }
        }
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: solid, AlphaFormat: AC_SRC_ALPHA as u8 };
        let (at, size, from) = (POINT { x, y }, SIZE { cx: w, cy: h }, POINT::default());
        let _ = UpdateLayeredWindow(layer.hwnd, HDC::default(), Some(&at), Some(&size), made.mem, Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA);
        layer.rect = (x, y, w, h);
    }

    unsafe fn show(layer: &mut Layer, on: bool) {
        if capturing() {
            layer.visible = on;
            if !on {
                if let Ok(mut cap) = CAPTURE.lock() {
                    cap.as_mut().map(|c| c.remove(&(layer.hwnd.0 as isize)));
                }
            }
            return;
        }
        if on {
            let _ = ShowWindow(layer.hwnd, SW_SHOWNOACTIVATE);
            Self::raise(layer);
        } else {
            let _ = ShowWindow(layer.hwnd, SW_HIDE);
        }
        layer.visible = on;
    }

    unsafe fn raise(layer: &Layer) {
        let _ = SetWindowPos(layer.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }

    // ---- tier badges above the augment cards

    unsafe fn sync_view(&mut self) {
        if !self.follow {
            return;
        }
        let next = View::game();
        if next == Some(self.view) && !self.suspended || next.is_none() && self.suspended {
            return;
        }
        self.suspended = next.is_none();
        self.set_badges(&[]);
        self.relic_layer = None;
        self.relic_key.clear();
        self.hud_layer = None;
        self.hud_drawn = None;
        self.match_layer = None;
        self.panel = None;
        self.tell_scanner();
        if let Some(view) = next {
            self.view = view;
            self.dpi_scale = view.dpi as f32 / 96.;
            if self.panel_shown {
                self.render_panel();
            }
        }
    }

    unsafe fn set_badges(&mut self, badges: &[Badge]) {
        while self.badges.len() < badges.len() {
            let layer = self.new_layer();
            self.badges.push(layer);
        }
        for layer in self.badges[badges.len()..].iter_mut().filter(|l| l.visible) {
            Self::show(layer, false);
        }
        if badges.is_empty() {
            self.dealt.clear();
            return self.keep_moving(None);
        }
        // One size for the whole offer, from the card spacing: OCR text boxes vary with
        // descenders ("Mystic" vs "Sneakerhead"), the distance between cards doesn't.
        // Measured on the cards: card width = 0.9 pitch, card top = 0.685 pitch above the title.
        let cap = badges.iter().map(|b| b.h).fold(f32::INFINITY, f32::min).clamp(12.0, 40.0);
        let mut centres: Vec<f32> = badges.iter().map(|b| b.x + b.w / 2.0).collect();
        centres.sort_by(f32::total_cmp);
        let gap = centres.windows(2).map(|w| w[1] - w[0]).filter(|d| *d > cap * 8.0).fold(f32::INFINITY, f32::min);
        let gap = if gap > cap * 32.0 { gap / 2.0 } else { gap }; // cards 1 and 3 only
        let pitch = if gap.is_finite() { gap } else { cap * 20.0 };
        // it's a pixel more or less every time, and the creature would have to be made anew
        let pitch = (pitch / 4.).round() * 4.;
        let u = pitch / 19.0 * self.cfg.badge_scale;
        let title_top = badges.iter().map(|b| b.y).fold(f32::INFINITY, f32::min);
        self.badge_place = [u, pitch * WIDE, title_top - pitch * 0.685 - u * 0.3];
        let Some(p) = self.painter.as_mut() else { return };
        let one = |(b, face): (&Badge, _)| Dealt { badge: b.clone(), face, since: std::time::Instant::now(), pictures: vec![], up: None };
        let old = std::mem::replace(&mut self.dealt, badges.iter().zip(faces(badges)).map(one).collect());
        // the first of a size takes a moment to make, so that's done before anything moves
        for d in &mut self.dealt {
            let made = d.picture(p, &self.cfg, self.badge_place, SETTLED);
            d.pictures.push(made);
        }
        let now = std::time::Instant::now();
        for d in &mut self.dealt {
            // a card that was there already doesn't come in again
            let same = |o: &&Dealt| (o.badge.aug_id, &o.badge.name) == (d.badge.aug_id, &d.badge.name);
            d.since = old.iter().find(same).map_or(now, |o| o.since);
        }
        self.draw_badges();
    }

    /// Puts up what they look like now, and sees to it that this goes on for as long as something moves.
    unsafe fn draw_badges(&mut self) {
        let Some(p) = self.painter.as_mut() else { return };
        let still = if capturing() { !FILM.load(Ordering::Relaxed) } else { !crate::ui::animations_wanted() };
        let time = self.dealt.first().map_or(0., |d| d.since.elapsed().as_secs_f64());
        // how many seconds they all stay as they are
        let mut rests = f64::INFINITY;
        for (d, layer) in self.dealt.iter_mut().zip(&mut self.badges) {
            let age = d.since.elapsed().as_secs_f64();
            let tier = d.badge.tier;
            let (which, more) = if still { (0, f64::INFINITY) } else { art::at(tier, time) };
            let which = (still || age > REACTS).then_some(which);
            rests = rests.min(if which.is_some() { more } else { 1. / 60. });
            if which.is_some() && which == d.up {
                continue;
            }
            let when = which.map_or(Moment { age, time }, |i| Moment { time: (i as f64 + 0.5) / art::lap(tier).1, ..SETTLED });
            // the way it still has to go
            let left = (1. - when.age / SLIDES).max(0.).powi(2) as f32;
            d.pictures.resize_with(art::pictures(tier), || None);
            let fresh;
            let made = match which {
                Some(i) => {
                    if d.pictures[i].is_none() {
                        d.pictures[i] = d.picture(p, &self.cfg, self.badge_place, when);
                    }
                    &d.pictures[i]
                }
                None => {
                    fresh = d.picture(p, &self.cfg, self.badge_place, when);
                    &fresh
                }
            };
            let Some((made, [x, y])) = made else {
                // what's there may be of another card
                if layer.visible {
                    Self::show(layer, false);
                }
                d.up = None;
                rests = rests.min(1.);
                continue;
            };
            let below = left * self.badge_place[0] * 0.8;
            Self::put(layer, made, [self.view.x + x, self.view.y + y + below as i32], 1. - left);
            d.up = which;
            if !layer.visible {
                Self::show(layer, true);
            }
        }
        self.keep_moving(rests.is_finite().then(|| (rests * 1000.).ceil() as u32));
    }

    /// Draws them again after so many milliseconds, or no more.
    unsafe fn keep_moving(&mut self, wait: Option<u32>) {
        if self.move_timer != 0 {
            let _ = KillTimer(HWND::default(), self.move_timer);
        }
        self.move_timer = wait.map_or(0, |ms| SetTimer(HWND::default(), 0, ms, None));
    }

    // ---- the F8 panel

    /// What to buy and nothing else, small enough to shop beside.
    unsafe fn render_brief(&mut self, (what, line): (String, String)) {
        if self.panel.is_none() {
            self.panel = Some(self.new_layer());
        }
        let Some(p) = self.painter.as_mut() else { return };
        let view = crate::capture::display(&self.cfg.overlay_monitor).unwrap_or(self.view);
        let dpi = view.dpi as f32 / 96.;
        // it's small as it is: whoever shrinks the panel still has to be able to read this
        let s = (15. * dpi * self.cfg.panel_scale).max(view.height as f32 / 80.).min(view.width as f32 / 78.).min(view.height as f32 / 42.);
        let (item, rest) = line.split_once(" · ").unwrap_or((&line, ""));
        let what = p.text(&what, s * 0.8, TITLE);
        let hint = p.text(&format!("{} hides", self.cfg.panel_hotkey), s * 0.7, PLAIN);
        let item = p.text(item, s * 1.15, TITLE);
        let rest: Vec<_> = rest.split(" · ").filter(|t| !t.is_empty()).map(|t| p.text(t, s * 0.85, PLAIN)).collect();
        let pad = s * 0.7;
        let inner = rest.iter().map(|t| t.w).fold(item.w.max(what.w + s * 1.5 + hint.w), f32::max);
        let (w, h) = ((inner + 2. * pad).ceil(), (2. * pad + what.h + item.h + rest.iter().map(|t| t.h).sum::<f32>()).ceil());
        let x = if self.cfg.panel_x < 0 { view.width - w as i32 + self.cfg.panel_x } else { self.cfg.panel_x };
        let x = x.clamp(0, (view.width - w as i32).max(0));
        let y = ((self.cfg.panel_y as f32 * dpi) as i32).clamp(0, (view.height - h as i32).max(0));
        let layer = self.panel.as_mut().unwrap();
        Self::present(p, layer, self.panel_shown, [x + view.x, y + view.y, w as i32, h as i32], |p| {
            p.fill(0., 0., w, h, 6., CARD, 0.94);
            p.draw(&what, pad, pad, GOOD);
            p.draw(&hint, w - pad - hint.w, pad + what.base - hint.base, DIM);
            let mut y = pad + what.h;
            p.draw(&item, pad, y, FG);
            y += item.h;
            for t in &rest {
                p.draw(t, pad, y, DIM);
                y += t.h;
            }
        });
        self.tell_scanner();
    }

    unsafe fn render_panel(&mut self) {
        if self.suspended {
            return;
        }
        if let Some(lead) = self.panel_content.as_ref().filter(|_| self.panel_brief).and_then(|c| c.lead.clone()) {
            return self.render_brief(lead);
        }
        // nothing to buy: then there's nothing to say
        let Some(c) = self.panel_content.clone().filter(|_| !self.panel_brief) else {
            if let Some(l) = self.panel.as_mut() {
                Self::show(l, false);
            }
            self.tell_scanner();
            return;
        };
        if self.panel.is_none() {
            self.panel = Some(self.new_layer());
        }
        let Some(p) = self.painter.as_mut() else { return };
        let view = crate::capture::display(&self.cfg.overlay_monitor).unwrap_or(self.view);
        let dpi = view.dpi as f32 / 96.;
        let s = (15.0 * dpi * self.cfg.panel_scale).min(view.width as f32 / 78.).min(view.height as f32 / 42.);
        let pad = s;
        let title = p.text(&c.title, s * 1.5, TITLE);
        let sub = p.text(&c.subtitle, s * 0.85, PLAIN);
        let top_h = title.h + sub.h;
        let face_w = (top_h * 1.05).round();
        let lead = c.lead.as_ref().map(|(k, v)| (p.text(k, s * 0.95, TITLE), p.text(v, s * 1.15, TITLE)));
        let lead_h = lead.as_ref().map_or(0., |(_, v)| v.h + s * 1.1);
        let row_h = s * 1.55;
        struct ColT {
            head: Text,
            color: [u8; 3],
            rows: Vec<(Tier, Text, Text, Text)>,
            avoid: Vec<Text>,
            w: f32,
            name_w: f32,
        }
        let mut cols = vec![];
        for col in &c.cols {
            let head = p.text(&col.title, s, TITLE);
            let rows: Vec<_> = col
                .rows
                .iter()
                .map(|(t, n, wr)| {
                    (
                        *t,
                        p.text(t.label(), s, TITLE),
                        p.text(n, s, PLAIN),
                        p.text(&format!("{:.1}%", wr * 100.0), s * 0.85, PLAIN),
                    )
                })
                .collect();
            let avoid: Vec<_> =
                col.avoid.iter().map(|(t, n)| p.text(&format!("✗ {}  {n}", t.label()), s * 0.8, PLAIN)).collect();
            let name_w = rows.iter().map(|r| r.2.w).fold(0.0, f32::max);
            let wr_w = rows.iter().map(|r| r.3.w).fold(0.0, f32::max);
            let w = (s * 1.9 + name_w + s * 0.8 + wr_w).max(avoid.iter().map(|a| a.w).fold(head.w, f32::max));
            cols.push(ColT { head, color: col.color, rows, avoid, w, name_w });
        }
        let builds: Vec<_> = c
            .builds
            .iter()
            .map(|(k, v)| (p.text(&format!("{k}:"), s * 0.85, PLAIN), p.text(v, s * 0.85, PLAIN)))
            .collect();
        let label_w = builds.iter().map(|b| b.0.w).fold(0.0, f32::max);
        let footer = p.text(&c.footer, s * 0.75, PLAIN);
        let gap = s * 1.3;
        let cols_w: f32 = cols.iter().map(|c| c.w).sum::<f32>() + gap * (cols.len().saturating_sub(1)) as f32;
        let builds_w = builds.iter().map(|b| label_w + s * 0.5 + b.1.w).fold(0.0, f32::max);
        let max_rows = cols.iter().map(|c| c.rows.len()).max().unwrap_or(0) as f32;
        let max_avoid = cols.iter().map(|c| c.avoid.len()).max().unwrap_or(0) as f32;
        let lead_w = lead.as_ref().map_or(0., |(k, v)| k.w + v.w + s * 1.6);
        let inner_w = cols_w.max(lead_w).max(face_w + s * 0.6 + title.w.max(sub.w)).max(builds_w).max(footer.w);
        let w = (inner_w + 2.0 * pad).ceil();
        let h = (pad
            + top_h
            + s * 0.9
            + lead_h
            + s * 1.5
            + max_rows * row_h
            + max_avoid * s * 1.15
            + s * 0.6
            + builds.len() as f32 * s * 1.35
            + s * 0.5
            + footer.h
            + pad)
            .ceil();
        let (sw, _) = (view.width, 0);
        let x = if self.cfg.panel_x < 0 { sw - w as i32 + self.cfg.panel_x } else { self.cfg.panel_x };
        let y = (self.cfg.panel_y as f32 * dpi) as i32;
        let x = x.clamp(0, (sw - w as i32).max(0));
        let y = y.clamp(0, (view.height - h as i32).max(0));
        let layer = self.panel.as_mut().unwrap();
        Self::present(p, layer, self.panel_shown, [x + view.x, y + view.y, w as i32, h as i32], |p| {
            // the window's bar on top, purple edge and all
            let (bar, under) = ((pad * 1.4 + top_h).round(), (s * 0.18).round());
            p.sheet(0., w, h, 8., bar, 0., YELLOW, PANEL);
            let face = Face { mood: c.mood, ..Default::default() };
            // it stands on the edge, so its hair has room when that's on fire
            let stands = [pad, bar - face_w * (1. - FEET)];
            p.glow(face.mood, stands.map(|at| at + face_w / 2.), [0., 0., w, bar], 8., [YELLOW, LIGHT]);
            p.fill(0., bar, w, under, 0., FUR, 1.);
            p.face(face, 0., face_w, stands[0], stands[1]);
            let mut y = pad * 0.7;
            let left = pad + face_w + s * 0.6;
            p.draw(&title, left, y, INK);
            p.draw(&sub, left, y + title.h, INK);
            y = pad + top_h + s * 0.9;
            if let Some((k, v)) = &lead {
                p.fill(pad * 0.5, y, w - pad, v.h + s * 0.6, 6.0, CARD_HI, 1.0);
                p.draw(k, pad + s * 0.2, y + s * 0.3 + v.base - k.base, GOOD);
                p.draw(v, pad + s * 0.9 + k.w, y + s * 0.3, FG);
                y += lead_h;
            }
            let mut x = pad;
            for col in &cols {
                p.draw(&col.head, x, y, col.color);
                let mut ry = y + s * 1.5;
                for (tier, tt, nt, wt) in &col.rows {
                    let on = ry + nt.base;
                    p.rank(tt, s, x, on - tt.base, *tier, 0);
                    p.draw(nt, x + s * 1.9, ry, FG);
                    p.draw(wt, x + col.w - wt.w, on - wt.base, DIM);
                    ry += row_h;
                }
                ry += s * 0.2;
                for a in &col.avoid {
                    p.draw(a, x, ry, BAD);
                    ry += s * 1.15;
                }
                let _ = col.name_w;
                x += col.w + gap;
            }
            y += s * 1.5 + max_rows * row_h + max_avoid * s * 1.15 + s * 0.6;
            if !builds.is_empty() {
                p.fill(pad * 0.5, y - 0.25 * s, w - pad, builds.len() as f32 * 1.35 * s + 0.5 * s, 6.0, CARD, 1.);
            }
            for (k, v) in &builds {
                p.draw(k, pad, y + v.base - k.base, DIM);
                p.draw(v, pad + label_w + s * 0.5, y, FG);
                y += s * 1.35;
            }
            y += s * 0.5;
            p.draw(&footer, pad, y, DIM);
        });
        self.tell_scanner();
    }

    /// The game window is there and in front: people read other things while it loads.
    fn over_game(&self) -> bool {
        capturing() || self.follow && !self.suspended && crate::world::in_front()
    }

    /// Where our own text is, so the scanner doesn't read it as the game's.
    fn tell_scanner(&self) {
        let layers = [&self.panel, &self.hud_layer, &self.match_layer];
        let shown = layers.into_iter().flatten().filter(|l| l.visible).map(|l| l.rect);
        *crate::scan::OWN_WINDOWS.lock().unwrap() = shown.map(|(x, y, w, h)| (x as f32, y as f32, w as f32, h as f32)).collect();
    }

    // ---- push or back off, and inhibitors on their way back

    unsafe fn render_hud(&mut self) {
        // the scoreboard and the cards' ratings use the same place
        let vk = parse_hotkey(&self.cfg.scoreboard_key).map_or(0x09, |k| k.1);
        let busy = self.badges.iter().any(|b| b.visible) || !capturing() && crate::world::key(vk);
        let want = Some(self.hud.clone()).filter(|h| *h != Hud::default() && !busy && self.over_game());
        if want == self.hud_drawn {
            return;
        }
        let Some(hud) = want else {
            if let Some(l) = self.hud_layer.as_mut() {
                Self::show(l, false);
            }
            self.hud_drawn = None;
            return self.tell_scanner();
        };
        if self.hud_layer.is_none() {
            self.hud_layer = Some(self.new_layer());
        }
        let Some(p) = self.painter.as_mut() else { return };
        let s = (self.view.height as f32 / 1440. * 20. * self.cfg.hud_scale).max(9.);
        let (pad, gap) = (s * 0.6, s * 0.45);
        let call = hud.call.as_ref().map(|(push, word, why, target)| {
            let next = target.as_ref().map(|t| p.text(&format!("Next: {t}"), s * 0.8, NAME));
            (*push, p.text(word, s * 1.35, TITLE), p.text(why, s * 0.95, NAME), next)
        });
        let clocks: Vec<_> = hud
            .inhibitors
            .iter()
            .map(|(ours, left)| {
                let label = p.text(if *ours { "Your inhibitor" } else { "Their inhibitor" }, s * 0.8, NAME);
                (*ours, *left, label, p.text(&format!("{}:{:02}", left / 60, left % 60), s, TITLE))
            })
            .collect();
        // the call, then the clocks under it
        let (mut call_w, mut call_h) = (0., 0.);
        if let Some((_, word, why, next)) = &call {
            call_w = word.w + why.w.max(next.as_ref().map_or(0., |t| t.w)) + pad * 4.;
            call_h = (why.h + next.as_ref().map_or(0., |t| t.h)).max(word.h) + s * 0.5;
        }
        let chip = |c: &(bool, u32, Text, Text)| c.2.w + c.3.w + pad * 2.4;
        let clocks_w = clocks.iter().map(chip).sum::<f32>() + gap * clocks.len().saturating_sub(1) as f32;
        let clocks_h = clocks.first().map_or(0., |c| c.3.h + s * 0.25);
        let between = if call_h > 0. && clocks_h > 0. { gap } else { 0. };
        let (w, h) = (call_w.max(clocks_w).ceil() + 2., (call_h + between + clocks_h).ceil() + 2.);
        let (vw, vh) = (self.view.width as f32, self.view.height as f32);
        let x = (self.cfg.hud_x * vw - w / 2.).clamp(0., (vw - w).max(0.));
        let y = (self.cfg.hud_y * vh).clamp(0., (vh - h).max(0.));
        let layer = self.hud_layer.as_mut().unwrap();
        let drawn = Self::present(p, layer, true, [self.view.x + x as i32, self.view.y + y as i32, w as i32, h as i32], |p| {
            if let Some((push, word, why, next)) = &call {
                let ink = if *push { GOOD } else { BAD };
                let x = (w - call_w) / 2.;
                p.fill(x, 1., call_w, call_h, s * 0.35, CARD, 0.96);
                p.fill(x, 1., word.w + pad * 2., call_h, s * 0.35, ink, 1.);
                p.draw(word, x + pad, 1. + (call_h - word.h) / 2., INK);
                let left = x + word.w + pad * 3.;
                let top = 1. + (call_h - why.h - next.as_ref().map_or(0., |t| t.h)) / 2.;
                p.draw(why, left, top, FG);
                if let Some(t) = next {
                    p.draw(t, left, top + why.h, DIM);
                }
            }
            let mut x = (w - clocks_w) / 2.;
            let y = 1. + call_h + between;
            for c in &clocks {
                let (ours, left, label, time) = c;
                let side = if *ours { [0x3a, 0xa0, 0xff] } else { [0xff, 0x5a, 0x5a] };
                p.fill(x, y, chip(c), clocks_h, s * 0.3, CARD, 0.96);
                p.fill(x, y, s * 0.2, clocks_h, s * 0.1, side, 1.);
                p.draw(label, x + pad, y + (clocks_h - label.h) / 2., DIM);
                p.draw(time, x + pad * 1.6 + label.w, y + (clocks_h - time.h) / 2., if *left <= 20 { YELLOW } else { FG });
                x += chip(c) + gap;
            }
        });
        self.hud_drawn = drawn.then_some(hud);
        self.tell_scanner();
    }

    // ---- both teams, while the game loads

    unsafe fn render_matchup(&mut self) {
        let Some(m) = self.matchup.clone().filter(|_| self.over_game()) else {
            if self.match_layer.take().is_some() {
                self.tell_scanner();
            }
            return;
        };
        if self.match_layer.is_some() {
            return; // it doesn't change
        }
        self.match_layer = Some(self.new_layer());
        let Some(p) = self.painter.as_mut() else { return };
        let (vw, vh) = (self.view.width as f32, self.view.height as f32);
        let s = (vh / 1440. * 19. * self.cfg.panel_scale).max(vh / 90.).max(10.);
        // beside the players' cards, not over them
        let w = (vw * 0.155).clamp(s * 10., s * 17.).ceil();
        let (pad, room) = (s * 0.9, w - s * 1.8);
        let head = p.text("Your draft", s, TITLE);
        let chance = m.chance.map(|c| {
            let big = p.text(&format!("{:.0}%", c * 100.), s * 2.6, TITLE);
            (c as f32, big, p.block("to win, going by the champions alone", s * 0.78, NAME, room))
        });
        let damage = m.physical.map(|a| {
            let mut say = |s: f32, what: &str| p.text(what, s, NAME);
            (a as f32 / 100., say(s * 0.78, "Their damage"), say(s * 0.8, &format!("{a}% physical")), say(s * 0.8, &format!("{}% magic", 100 - a)))
        });
        let tips: Vec<_> = m.tips.iter().map(|t| p.block(t, s * 0.85, PLAIN, room - s * 0.7)).collect();
        let (bar, gap) = (s * 0.4, s * 0.55);
        // the same yellow top as the window and the panel
        let (top, under) = ((head.h + s * 0.7).round(), (s * 0.16).round());
        let mut h = top + under + pad * 1.6;
        h += chance.as_ref().map_or(0., |(_, big, sub)| big.h + bar + s * 0.35 + sub.h);
        h += damage.as_ref().map_or(0., |(_, t, one, _)| gap + t.h + s * 0.25 + bar + s * 0.2 + one.h);
        h += tips.iter().map(|t| t.h + gap).sum::<f32>();
        let h = h.ceil();
        let (x, y) = ((vw * 0.006) as i32, ((vh - h) / 2.).max(0.) as i32);
        let layer = self.match_layer.as_mut().unwrap();
        let drawn = Self::present(p, layer, true, [self.view.x + x, self.view.y + y, w as i32, h as i32], |p| {
            p.sheet(0., w, h, 8., top, 0., YELLOW, CARD);
            p.fill(0., top, w, under, 0., FUR, 1.);
            p.draw(&head, pad, (top - head.h) / 2., INK);
            let mut y = top + under + pad * 0.6;
            let split = |p: &Painter, y: f32, share: f32, a: [u8; 3], b: [u8; 3]| {
                let cut = (room - 3.) * share.clamp(0.02, 0.98);
                p.fill(pad, y, cut, bar, 2., a, 1.);
                p.fill(pad + cut + 3., y, room - 3. - cut, bar, 2., b, 1.);
            };
            if let Some((c, big, sub)) = &chance {
                p.draw(big, pad, y, FG);
                y += big.h;
                // beside the number, which it's looking at, and over the edge of the yellow. Two in three is as
                // sure as this ever gets.
                let face = Face { mood: crate::face::good((*c as f64 - 0.5) / 3.), gaze: [-1., 0.2], asleep: false };
                let side = (y - top * 0.5).min(y / (face.room() - FEET)).min(room - big.w - s * 0.4);
                p.face(face, 0., side, w - pad - side, y - side * (1. - FEET));
                split(p, y, *c, GOOD, BAD);
                y += bar + s * 0.35;
                p.draw(sub, pad, y, DIM);
                y += sub.h;
            }
            if let Some((share, t, physical, magic)) = &damage {
                y += gap;
                p.draw(t, pad, y, DIM);
                y += t.h + s * 0.25;
                split(p, y, *share, [0xf0, 0x9a, 0x5a], [0x6f, 0x9c, 0xff]);
                y += bar + s * 0.2;
                p.draw(physical, pad, y, FG);
                p.draw(magic, w - pad - magic.w, y, FG);
                y += physical.h;
            }
            for t in &tips {
                y += gap;
                p.fill(pad, y + s * 0.12, 3., t.h - s * 0.24, 1.5, DIM, 1.);
                p.draw(t, pad + s * 0.7, y, FG);
                y += t.h;
            }
        });
        if !drawn {
            self.match_layer = None;
        }
        self.tell_scanner();
    }

    // ---- heal relic timers, on the minimap over each relic

    unsafe fn render_relics(&mut self) {
        self.sync_view();
        if self.suspended {
            return;
        }
        let c = *self.relics.lock().unwrap();
        let minimap = self.cfg.relic_minimap.map(|m| (m[0], m[1], m[2])).or(c.minimap);
        match minimap.filter(|_| c.active) {
            Some(m) => self.render_relics_minimap(&c, m),
            None => {
                // not in a game, or the minimap hasn't been found yet: nothing to show
                if let Some(l) = self.relic_layer.as_mut() {
                    if l.visible {
                        Self::show(l, false);
                    }
                }
                self.relic_key.clear();
            }
        }
    }

    /// A timer over each relic that's down, on the minimap (the game's own "+" icon marks
    /// the ones that are up).
    unsafe fn render_relics_minimap(&mut self, c: &crate::state::RelicClock, (mx, my, ms): (f32, f32, f32)) {
        use crate::state::RELIC_UV;
        let now = c.now();
        let labels: Vec<Option<(String, f64)>> = (0..4)
            .map(|i| {
                let rem = c.ready_at[i] - now;
                (rem > 0.0).then(|| (crate::relics::countdown(rem, c.margin[i]), rem))
            })
            .collect();
        let key = format!("mm{:?}{mx}{my}{ms}", labels.iter().map(|l| l.as_ref().map(|l| &l.0)).collect::<Vec<_>>());
        if key == self.relic_key {
            return;
        }
        self.relic_key = key;
        if labels.iter().all(|l| l.is_none()) {
            if let Some(l) = self.relic_layer.as_mut() {
                if l.visible {
                    Self::show(l, false);
                }
            }
            return;
        }
        if self.relic_layer.is_none() {
            self.relic_layer = Some(self.new_layer());
        }
        let Some(p) = self.painter.as_mut() else { return };
        let s = (ms * 0.042).clamp(11.0, 28.0) * self.cfg.panel_scale;
        let texts: Vec<Option<(Text, f64)>> =
            labels.iter().map(|l| l.as_ref().map(|(t, rem)| (p.text(t, s, NAME), *rem))).collect();
        let size = ms.round() as i32;
        let layer = self.relic_layer.as_mut().unwrap();
        let drawn = Self::present(p, layer, true, [self.view.x + mx.round() as i32, self.view.y + my.round() as i32, size, size], |p| {
            for (i, t) in texts.iter().enumerate() {
                let Some((t, rem)) = t else { continue };
                let (cx, cy) = (RELIC_UV[i].0 * ms, RELIC_UV[i].1 * ms);
                let (bw, bh) = (t.w + s * 0.55, t.h + s * 0.2);
                let (bx, by) = ((cx - bw / 2.0).clamp(1.0, ms - bw - 1.0), (cy - bh / 2.0).clamp(1.0, ms - bh - 1.0));
                let side = if i < 2 { [0x3a, 0xa0, 0xff] } else { [0xff, 0x5a, 0x5a] };
                p.fill(bx, by, bw, bh, bh * 0.3, CARD, 0.96);
                p.stroke(bx + 0.5, by + 0.5, bw - 1.0, bh - 1.0, bh * 0.3, side, 1.5);
                let rgb = if *rem <= 10.0 { YELLOW } else { FG };
                p.draw(t, bx + (bw - t.w) / 2.0, by + (bh - t.h) / 2.0, rgb);
            }
        });
        if !drawn {
            self.relic_key.clear();
        }
    }

    /// Hotkey: relic `i` was just taken (press again within 3 s to undo).
    fn mark_relic(&mut self, i: usize) {
        let mut c = self.relics.lock().unwrap();
        if !c.active {
            return;
        }
        crate::world::note(crate::tape::Entry::MarkRelic(i));
        c.mark(i, self.cfg.relic_beam_delay, self.cfg.relic_respawn);
        drop(c);
        self.relic_key.clear();
        unsafe { self.render_relics() };
    }

    /// Five times a second in a match.
    /// Look at the shortcuts ourselves, in case nobody announces them.
    unsafe fn look_at_keys(&mut self) {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        let down = |vk: u32| GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0;
        let mods = [(MOD_ALT.0, 0x12), (MOD_CONTROL.0, 0x11), (MOD_SHIFT.0, 0x10)];
        let held = mods.iter().filter(|m| down(m.1)).fold(0, |all, m| all | m.0);
        for (id, combo) in self.game_keys.clone() {
            let Some((m, vk)) = parse_hotkey(&combo) else { continue };
            let pressed = down(vk) && m & !MOD_NOREPEAT.0 == held;
            if self.presses.went_down(id, pressed) && self.over_game() {
                self.pressed(id, false);
            }
        }
    }

    /// One of the shortcuts that only work during a match.
    unsafe fn pressed(&mut self, id: i32, announced: bool) {
        if self.activity != Activity::Mayhem || !self.presses.is_new(id, announced, std::time::Instant::now()) {
            return;
        }
        match id {
            1 => {
                self.handle(OverlayCmd::PanelVisible(None));
                let (now, how) = (if self.panel_shown { "opened" } else { "closed" }, if announced { "announced" } else { "looked up" });
                log::info!("panel {now} by hand (key {how})");
            }
            4 => crate::diagnostics::REQUESTED.store(true, Ordering::Relaxed),
            5 => crate::runtime::send(crate::state::UiCmd::Rescan),
            11..=14 => self.mark_relic(id as usize - 11),
            _ => {}
        }
    }

    unsafe fn tick(&mut self) {
        self.render_relics();
        self.render_hud();
        self.render_matchup();
        // it's there already, unless it couldn't be drawn
        if self.panel_shown && self.panel_content.as_ref().is_some_and(|c| !self.panel_brief || c.lead.is_some()) && !self.panel.as_ref().is_some_and(|l| l.visible) {
            self.render_panel();
        }
    }

    unsafe fn handle(&mut self, cmd: OverlayCmd) {
        match cmd {
            OverlayCmd::Activity(next) => self.set_activity(next),
            OverlayCmd::Configure(cfg) => {
                let keys = game_bindings(&cfg);
                if !capturing() {
                    if self.cfg.companion_hotkey != cfg.companion_hotkey
                        || self.cfg.quit_hotkey != cfg.quit_hotkey
                        || keys != self.game_keys
                    {
                        for id in [2, 3] {
                            let _ = UnregisterHotKey(HWND::default(), id);
                        }
                        if self.activity == Activity::Mayhem {
                            for (id, _) in &self.game_keys {
                                let _ = UnregisterHotKey(HWND::default(), *id);
                            }
                            for (id, key) in &keys {
                                register_key(*id, key);
                            }
                        }
                        register_key(2, &cfg.companion_hotkey);
                        register_key(3, &cfg.quit_hotkey);
                    }
                }
                self.game_keys = keys;
                self.cfg = *cfg;
                self.render_panel();
                self.hud_layer = None;
                self.hud_drawn = None;
                self.match_layer = None;
                self.matchup = self.matchup.take().filter(|_| self.cfg.matchup_card);
                self.tell_scanner();
                self.render_hud();
                self.render_matchup();
            }
            // Ignore any final scanner results queued just as the game ended.
            _ if self.activity != Activity::Mayhem => {}
            OverlayCmd::FollowGame => {
                self.follow = true;
                self.sync_view();
            }
            OverlayCmd::Badges(b) => {
                self.sync_view();
                if !self.suspended {
                    self.set_badges(&b);
                    self.render_hud();
                }
            }
            OverlayCmd::Hud(h) => {
                self.hud = h;
                self.render_hud();
            }
            OverlayCmd::Matchup(m) => {
                self.sync_view();
                self.matchup = m;
                self.match_layer = None;
                self.render_matchup();
            }
            OverlayCmd::Panel(c) => {
                self.panel_content = c;
                if self.panel_shown {
                    self.render_panel();
                }
            }
            OverlayCmd::Death { dead, cards } => {
                if let Some(show) = self.auto_panel.death(dead, cards, self.panel_shown) {
                    self.panel_shown = show;
                    self.panel_brief = show;
                    self.render_panel();
                }
            }
            OverlayCmd::PanelVisible(v) => {
                self.panel_shown = v.unwrap_or(!self.panel_shown);
                self.panel_brief = false;
                match v {
                    None => self.auto_panel.by_hand(self.panel_shown),
                    // tidying up before a match isn't the player closing it
                    Some(_) => self.auto_panel.ours = false,
                }
                if self.panel_content.is_none() && self.panel_shown {
                    self.panel_content = Some(PanelContent {
                        mood: Face::default().mood,
                        title: crate::NAME.into(),
                        subtitle: "waiting for a Mayhem game".into(),
                        footer: format!("{} hide · {} open Mayhaps", self.cfg.panel_hotkey, self.cfg.companion_hotkey),
                        ..Default::default()
                    });
                }
                self.render_panel();
            }
        }
    }
}

unsafe fn register_layers(hinst: HINSTANCE) {
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst, lpszClassName: w!("AramOverlayLayer"), ..Default::default() });
}

unsafe fn run(cfg: Config, rx: Receiver<OverlayCmd>, tid: Arc<AtomicU32>, relics: RelicRef) -> windows::core::Result<()> {
    // make sure this thread has a message queue before publishing its id
    let mut msg = MSG::default();
    let _ = PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_NOREMOVE);
    tid.store(GetCurrentThreadId(), Ordering::Release);

    let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
    register_layers(hinst);

    let dpi_scale = GetDpiForSystem() as f32 / 96.0;
    let debug = capturing();
    let game_keys = game_bindings(&cfg);
    if !debug {
        register_key(2, &cfg.companion_hotkey);
        register_key(3, &cfg.quit_hotkey);
    }
    let tray = if debug { Default::default() } else { add_tray(hinst) };

    let mut ov = Overlay::new(cfg, hinst, relics, game_keys, dpi_scale);
    if debug {
        ov.handle(OverlayCmd::Activity(Activity::Mayhem));
    }
    while let Ok(cmd) = rx.try_recv() {
        ov.handle(cmd);
    }
    while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
        match msg.message {
            WM_APP_WAKE => {
                while let Ok(cmd) = rx.try_recv() {
                    ov.handle(cmd);
                }
            }
            WM_HOTKEY => match msg.wParam.0 {
                2 => toggle_companion(),
                3 => quit(),
                id => ov.pressed(id as i32, true),
            },
            WM_APP_RESTORE_TRAY => update_tray(hinst, ov.activity, NIM_ADD),
            WM_APP_TRAY_FWD => match (msg.lParam.0 as u32) & 0xffff {
                WM_LBUTTONUP => ensure_companion(),
                WM_RBUTTONUP => {
                    let cmd = tray.map(|h| tray_menu(h, ov.activity)).unwrap_or(0);
                    match cmd {
                        1 => ensure_companion(),
                        2 => ov.handle(OverlayCmd::PanelVisible(None)),
                        3 => crate::setup::start_with_windows(!crate::setup::starts_with_windows()),
                        4 => quit(),
                        5 | 6 => crate::runtime::send(crate::state::UiCmd::Sleep { until_next: cmd == 6 }),
                        7 => crate::runtime::send(crate::state::UiCmd::Resume),
                        _ => {}
                    }
                }
                _ => {}
            },
            WM_TIMER if msg.wParam.0 == ov.relic_timer => ov.tick(),
            WM_TIMER if ov.keys_timer != 0 && msg.wParam.0 == ov.keys_timer => ov.look_at_keys(),
            WM_TIMER if ov.move_timer != 0 && msg.wParam.0 == ov.move_timer => ov.draw_badges(),
            WM_TIMER if msg.wParam.0 == ov.raise_timer => {
                // borderless games can push themselves above us; reassert topmost
                for l in ov.badges.iter().chain([&ov.panel, &ov.relic_layer, &ov.hud_layer, &ov.match_layer].into_iter().flatten()) {
                    if l.visible {
                        Overlay::raise(l);
                    }
                }
            }
            _ => {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        // what was drawn is kept in the size it was needed
        crate::face::let_go();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_go_by_the_tier_and_look_at_the_best_card() {
        let card = |x: f32, tier, rank, delta, call: Option<Call>| Badge {
            x,
            w: 200.,
            tier,
            rank,
            delta,
            verdict: call.map(|call| crate::draft::Verdict { call, why: String::new(), sure: 1 }),
            ..example()
        };
        let of = |cards: &[Badge]| -> Vec<_> { faces(cards).into_iter().map(|f| f.map(|f| (f.mood, f.gaze[0]))).collect() };
        // the worst of its kind, one from the middle and the best, which is the one to take
        let three = [card(100., Tier::F, Some((47, 47)), 0.05, Some(Call::Reroll)), card(600., Tier::B, Some((24, 47)), -0.05, Some(Call::Skip)), card(1_100., Tier::SPlus, Some((1, 47)), 0., Some(Call::Take))];
        assert_eq!(of(&three), [Some((0., 1.)), Some((0.5, 1.)), Some((1., 0.))]);
        // the same when it's in the middle and the others are still to be rerolled
        let middle = [card(100., Tier::SPlus, None, 0.05, Some(Call::Reroll)), card(600., Tier::B, Some((1, 1)), 0., Some(Call::Keep)), card(1_100., Tier::F, None, -0.05, Some(Call::Reroll))];
        assert_eq!(of(&middle), [Some((1., 1.)), Some((0.5, 0.)), Some((0., -1.))]);
        // nothing to go by, and no card to look at
        assert_eq!(of(&[card(100., Tier::B, None, f64::NAN, None), card(600., Tier::SPlus, Some((1, 9)), 0., Some(Call::Close))]), [None, Some((1., 0.))]);
        assert_eq!(of(&[]), []);
    }

    /// Straight from what draws it over the game.
    #[test]
    fn the_sample_badge_follows_the_settings() {
        let of = |mode: &str, verdict, face, scale| {
            let cfg = Config { badge_mode: mode.into(), badge_verdict: verdict, badge_face: face, badge_scale: scale, ..Default::default() };
            let ([w, h], pixels) = sample(&cfg, 228.).expect("a badge");
            assert_eq!(pixels.len(), w * h);
            // the fur is the only thing on it this purple
            (w, h, pixels.iter().filter(|p| p[3] == 255 && p[2] > 180 && p[0] > 90 && p[1] < 100).count())
        };
        let (w, h, fur) = of("Standard", true, true, 1.);
        assert!(w >= 196 && h > 100 && fur > 150, "{w}x{h}, {fur} pixels of fur");
        let plain = of("Standard", true, false, 1.);
        assert!(plain.1 < h && plain.2 < 5, "{plain:?}");
        assert!(of("Standard", false, true, 1.).2 < 5, "nowhere for it to stand");
        assert!(of("Compact", true, true, 1.).1 < h && of("Detailed", true, true, 1.).1 > h && of("Standard", true, true, 1.25).1 > h);
    }

    #[test]
    fn what_fails_is_drawn_again_but_not_all_the_time() {
        unsafe {
            let mut p = Painter::new(D2D1_RENDER_TARGET_TYPE_SOFTWARE).unwrap();
            let mut drawn = |failing: usize| {
                let tries = std::cell::Cell::new(0);
                let made = Canvas::new(&mut p, [8, 8], |p| {
                    tries.set(tries.get() + 1);
                    p.fill(0., 0., 8., 8., 0., YELLOW, 1.);
                    // what's never taken off again makes all of it fail
                    if tries.get() <= failing {
                        p.rt.PushAxisAlignedClip(&D2D_RECT_F { left: 0., top: 0., right: 4., bottom: 4. }, D2D1_ANTIALIAS_MODE_ALIASED);
                    }
                });
                (tries.get(), made.map(|m| m.pixels()[..4].to_vec()))
            };
            let yellow = Some(vec![YELLOW[2], YELLOW[1], YELLOW[0], 255]);
            assert_eq!(drawn(0), (1, yellow.clone()));
            assert_eq!(drawn(1), (2, yellow.clone()));
            assert_eq!(drawn(1), (1, None));
            assert_eq!(drawn(0), (1, yellow));
        }
    }

    /// As when the graphics driver is updated in the middle of a match. What was there before may be of another
    /// card or another time, so it may not stay.
    #[test]
    fn everything_comes_back_after_the_graphics_card_was_gone() {
        unsafe {
            *CAPTURE.lock().unwrap() = Some(Default::default()); // nothing is really shown
            let hinst = GetModuleHandleW(None).unwrap().into();
            register_layers(hinst);
            let relics = RelicRef::default();
            *relics.lock().unwrap() = crate::state::RelicClock { active: true, ready_at: [60.; 4], minimap: Some((100., 100., 300.)), ..Default::default() };
            let mut ov = Overlay::new(Config::default(), hinst, relics.clone(), vec![], 1.);
            ov.handle(OverlayCmd::Activity(Activity::Mayhem));
            // it's in the middle of something for as long as that takes
            let gone = |ov: &mut Overlay| {
                let p = ov.painter.as_mut().unwrap();
                p.rt.BeginDraw();
                p.renewed = Some(std::time::Instant::now());
            };
            let back = |ov: &mut Overlay| ov.painter.as_mut().unwrap().renewed = None;

            let there = |ov: &Overlay| [&ov.panel, &ov.hud_layer, &ov.match_layer, &ov.relic_layer].map(|l| l.as_ref().is_some_and(|l| l.visible));
            let news = |ov: &mut Overlay, left: u32| {
                relics.lock().unwrap().ready_at = [left as f64; 4];
                ov.handle(OverlayCmd::Panel(Some(PanelContent { title: format!("{left}"), ..Default::default() })));
                ov.handle(OverlayCmd::Hud(Hud { inhibitors: vec![(true, left)], ..Default::default() }));
                ov.handle(OverlayCmd::Matchup(Some(MatchCard { chance: Some(left as f64 / 100.), ..Default::default() })));
                ov.tick();
            };
            ov.handle(OverlayCmd::PanelVisible(Some(true)));
            news(&mut ov, 60);
            assert_eq!(there(&ov), [true; 4]);
            gone(&mut ov);
            news(&mut ov, 50);
            assert_eq!(there(&ov), [false; 4]);
            back(&mut ov);
            ov.tick();
            assert_eq!(there(&ov), [true; 4]);

            let up = |ov: &Overlay| ov.badges.iter().filter(|l| l.visible).count();
            let offer = |ov: &mut Overlay, name: &str| {
                let card = |x| Badge { x, y: 700., w: 200., h: 20., name: name.into(), ..example() };
                ov.handle(OverlayCmd::Badges([400., 900., 1_400.].map(card).to_vec()));
            };
            offer(&mut ov, "one");
            assert_eq!((up(&ov), ov.move_timer), (3, 0));
            gone(&mut ov);
            offer(&mut ov, "another");
            assert_eq!(up(&ov), 0);
            assert_ne!(ov.move_timer, 0, "nothing tries again");
            back(&mut ov);
            ov.draw_badges();
            assert_eq!((up(&ov), ov.move_timer), (3, 0));
            ov.handle(OverlayCmd::Activity(Activity::Offline));
            *CAPTURE.lock().unwrap() = None;
        }
    }

    #[test]
    fn dormant_releases_renderer_and_timers_and_can_wake_again() {
        unsafe {
            // No tray, visible windows or registered keys in this test.
            let hinst = GetModuleHandleW(None).unwrap().into();
            let mut ov = Overlay::new(Config::default(), hinst, Default::default(), vec![], 1.);
            assert!(ov.painter.is_none());
            for idle in [Activity::Lobby, Activity::Offline] {
                ov.handle(OverlayCmd::Activity(Activity::Mayhem));
                assert!(ov.painter.is_some());
                assert_ne!(ov.raise_timer, 0);
                assert_ne!(ov.relic_timer, 0);
                let timer = ov.relic_timer;
                ov.handle(OverlayCmd::Activity(Activity::Mayhem));
                assert_eq!(timer, ov.relic_timer);
                ov.handle(OverlayCmd::Panel(Some(PanelContent::default())));
                ov.handle(OverlayCmd::Activity(idle));
                ov.handle(OverlayCmd::PanelVisible(Some(true)));
                assert_eq!((ov.raise_timer, ov.relic_timer), (0, 0));
                assert!(ov.painter.is_none() && ov.panel_content.is_none() && !ov.panel_shown);
                assert!(ov.activity.label().starts_with("Dormant"));
            }
        }
    }
}

#[cfg(test)]
pub fn test_handle() -> OverlayHandle {
    OverlayHandle::silent()
}
