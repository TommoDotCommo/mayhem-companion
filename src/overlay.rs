//! In-game overlay: per-pixel-alpha layered windows drawn with Direct2D + DirectWrite.
//!
//! Windows are click-through, never take focus, hidden from screen capture, and only
//! redrawn when their content changes (no render loop, zero idle cost).

use crate::capture::View;
use crate::config::Config;
use crate::draft::Call;
use crate::face::{Blank, Face, FONT, FONT_NAME, YELLOW};
use crate::model::Tier;
use crate::state::{ordinal, rank_band, Badge, RelicRef};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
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

/// What the creature makes of each card, or nothing without figures to go by. The further up the
/// champion's list a card is, the wider its eyes. All of them look at the best one, which looks at you.
pub fn faces(badges: &[Badge]) -> Vec<Option<Face>> {
    let called = |b: &Badge, calls: &[Call]| b.verdict.as_ref().is_some_and(|v| calls.contains(&v.call));
    let best = badges.iter().find(|b| called(b, &[Call::Take, Call::Keep])).map(|b| b.x + b.w / 2.);
    let one = |b: &Badge| {
        let mood = match b.rank {
            Some((rank, of)) if of > 1 => 1. - (rank - 1) as f64 / (of - 1) as f64,
            _ if b.delta.is_finite() => crate::face::mood(b.delta),
            _ => return None,
        };
        let aside = best.map_or(0., |x| x - (b.x + b.w / 2.));
        let gaze = if aside.abs() < b.w.max(1.) { [0., 0.1] } else { [aside.signum() as f64, 0.1] };
        Some(Face { mood, gaze, asleep: false })
    };
    badges.iter().map(one).collect()
}

/// Debug (`--render`): keep each drawn layer's pixels here instead of showing windows.
pub static CAPTURE: std::sync::Mutex<Option<HashMap<isize, (i32, i32, i32, i32, Vec<u8>)>>> = std::sync::Mutex::new(None);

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

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("AramMayhem");

fn autostart_enabled() -> bool {
    use windows::Win32::System::Registry::*;
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_READ, &mut key).is_err() {
            return false;
        }
        let found = RegQueryValueExW(key, RUN_VALUE, None, None, None, None).is_ok();
        let _ = RegCloseKey(key);
        found
    }
}

fn set_autostart(on: bool) {
    use windows::Win32::System::Registry::*;
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_SET_VALUE, &mut key).is_err() {
            return;
        }
        if on {
            let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
            let cmd: Vec<u16> = format!("\"{exe}\" --background").encode_utf16().chain(Some(0)).collect();
            let bytes = std::slice::from_raw_parts(cmd.as_ptr() as *const u8, cmd.len() * 2);
            let _ = RegSetValueExW(key, RUN_VALUE, 0, REG_SZ, Some(bytes));
        } else {
            let _ = RegDeleteValueW(key, RUN_VALUE);
        }
        let _ = RegCloseKey(key);
    }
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
    let flags = if autostart_enabled() { MF_STRING | MF_CHECKED } else { MF_STRING };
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
const BG: [u8; 3] = [0x14, 0x0f, 0x24];
const BG2: [u8; 3] = [0x25, 0x1c, 0x40];
const FG: [u8; 3] = [0xf7, 0xf4, 0xff];
const DIM: [u8; 3] = [0xc0, 0xb7, 0xd8];
const GOOD: [u8; 3] = [0x54, 0xe8, 0xb6];
const BAD: [u8; 3] = [0xff, 0x80, 0x94];
/// The creature's purple, light enough to read.
const FUR: [u8; 3] = [0xc6, 0xa8, 0xff];
/// Words on any of the bright ones.
const INK: [u8; 3] = [0x1c, 0x0b, 0x40];
/// How much taller the creature is than the strip it stands in.
const FACE: f32 = 1.25;
/// How wide a badge is at least, of the way from one card to the next.
const CARD: f32 = 0.86;

struct Text {
    layout: IDWriteTextLayout,
    w: f32,
    h: f32,
    /// From the top to what the first line stands on.
    base: f32,
}

struct Painter {
    rt: ID2D1DCRenderTarget,
    dw: IDWriteFactory,
    /// The app's own font.
    own: Option<IDWriteFontCollection1>,
    formats: HashMap<(u32, i32), IDWriteTextFormat>,
    /// The creature in every mood, by how many pixels wide.
    faces: HashMap<usize, Vec<Blank>>,
}

/// Windows can't load a font from memory before 10 version 1703. There, everything is in Segoe UI.
unsafe fn own_font(dw: &IDWriteFactory) -> windows::core::Result<IDWriteFontCollection1> {
    let dw: IDWriteFactory5 = dw.cast()?;
    let loader = dw.CreateInMemoryFontFileLoader()?;
    dw.RegisterFontFileLoader(&loader)?;
    let file = loader.CreateInMemoryFontFileReference(&dw, FONT.as_ptr().cast(), FONT.len() as u32, None)?;
    let set = dw.CreateFontSetBuilder()?;
    set.AddFontFile(&file)?;
    dw.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)
}

/// In the app's own font, which has one weight only.
const TITLE: DWRITE_FONT_WEIGHT = DWRITE_FONT_WEIGHT_EXTRA_BOLD;

impl Painter {
    /// `kind` says whether the graphics card does the work, which takes a quarter of a second to set up.
    unsafe fn new(kind: D2D1_RENDER_TARGET_TYPE) -> windows::core::Result<Painter> {
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        // one of its own, so the font goes when it does
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
        let own = own_font(&dw).inspect_err(|e| log::warn!("overlay font: {e}")).ok();
        let rt = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES { r#type: kind, ..rt_props() })?;
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        Ok(Painter { rt, dw, own, formats: HashMap::new(), faces: HashMap::new() })
    }

    unsafe fn text(&mut self, s: &str, size: f32, weight: DWRITE_FONT_WEIGHT) -> Text {
        let key = ((size * 10.0) as u32, weight.0);
        if !self.formats.contains_key(&key) {
            let own = self.own.as_ref().filter(|_| weight == TITLE);
            let family = windows::core::HSTRING::from(if own.is_some() { FONT_NAME } else { "Segoe UI" });
            let own = own.and_then(|c| c.cast::<IDWriteFontCollection>().ok());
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

    unsafe fn brush(&self, rgb: [u8; 3], a: f32) -> ID2D1SolidColorBrush {
        self.rt.CreateSolidColorBrush(&color(rgb, a), None).expect("brush")
    }

    unsafe fn fill(&self, x: f32, y: f32, w: f32, h: f32, r: f32, rgb: [u8; 3], a: f32) {
        let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, radiusX: r, radiusY: r };
        self.rt.FillRoundedRectangle(&rr, &self.brush(rgb, a));
    }

    unsafe fn stroke(&self, x: f32, y: f32, w: f32, h: f32, r: f32, rgb: [u8; 3], width: f32) {
        let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, radiusX: r, radiusY: r };
        self.rt.DrawRoundedRectangle(&rr, &self.brush(rgb, 1.0), width, None);
    }

    /// The creature, its top left corner here.
    unsafe fn face(&mut self, face: Face, size: f32, x: f32, y: f32) {
        let side = size.round() as usize;
        let all = self.faces.entry(side).or_insert_with(|| Blank::all(side));
        let blank = &all[face.which()];
        let pixels: Vec<[u8; 4]> = blank.looking(face.gaze).into_iter().map(|[r, g, b, a]| [b, g, r, a]).collect();
        let side = blank.size() as u32;
        let kind = D2D1_BITMAP_PROPERTIES { pixelFormat: rt_props().pixelFormat, dpiX: 96., dpiY: 96. };
        if let Ok(picture) = self.rt.CreateBitmap(D2D_SIZE_U { width: side, height: side }, Some(pixels.as_ptr().cast()), side * 4, &kind) {
            let (x, y) = (x.round(), y.round()); // pixel on pixel, or the fur goes soft
            let at = D2D_RECT_F { left: x, top: y, right: x + side as f32, bottom: y + side as f32 };
            self.rt.DrawBitmap(&picture, Some(&at), 1., D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
    }

    unsafe fn draw(&self, t: &Text, x: f32, y: f32, rgb: [u8; 3]) {
        self.rt.DrawTextLayout(D2D_POINT_2F { x, y }, &t.layout, &self.brush(rgb, 1.0), D2D1_DRAW_TEXT_OPTIONS_NONE);
    }
}

/// Draws a picture this big and hands it on: the screen, what holds the picture, and its pixels,
/// with blue, green and red multiplied by how solid they are, which comes last.
unsafe fn bitmap(painter: &mut Painter, w: i32, h: i32, draw: impl FnOnce(&mut Painter), then: impl FnOnce(HDC, HDC, &[u8])) {
    let screen = GetDC(HWND::default());
    let mem = CreateCompatibleDC(screen);
    let mut bits = std::ptr::null_mut();
    if let Ok(dib) = CreateDIBSection(mem, &dib_info(w, h), DIB_RGB_COLORS, &mut bits, HANDLE::default(), 0) {
        let old = SelectObject(mem, dib);
        if painter.rt.BindDC(mem, &RECT { left: 0, top: 0, right: w, bottom: h }).is_ok() {
            painter.rt.BeginDraw();
            painter.rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            draw(painter);
            let _ = painter.rt.EndDraw(None, None);
            then(screen, mem, std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize));
        }
        SelectObject(mem, old);
        let _ = DeleteObject(dib);
    }
    let _ = DeleteDC(mem);
    ReleaseDC(HWND::default(), screen);
}

// ------------------------------------------------------------------ one badge

/// One card's badge: how big it is, and what draws it. Everything on it is measured in `u`.
unsafe fn badge<'a>(
    p: &mut Painter,
    b: &'a Badge,
    face: Option<Face>,
    cfg: &Config,
    u: f32,
    card_w: f32,
) -> ([f32; 2], impl FnOnce(&mut Painter) + 'a) {
    let pad = u * 0.55;
    let tier_t = p.text(b.tier.label(), u * 1.25, TITLE);
    let shard = crate::advisor::shard(b.aug_id).is_some();
    let wr = if shard {
        "Stat fit".into()
    } else if b.wr.is_finite() {
        format!("{:.1}%", b.wr * 100.0)
    } else {
        "no data".into()
    };
    let wr_t = p.text(&wr, u * 1.1, TITLE);
    let sub = match (b.round, b.global) {
        (_, true) => "all champions".to_string(),
        (Some(r), _) if !b.build.is_empty() => format!("round {r}, {}", b.build),
        (Some(r), _) => format!("round {r} win rate"),
        (None, _) if !b.build.is_empty() => format!("with {}", b.build),
        (None, _) => "win rate".to_string(),
    };
    let sub = if shard { "estimate".into() } else { sub };
    let sub_t = p.text(&sub, u * 0.62, DWRITE_FONT_WEIGHT_SEMI_BOLD);
    let compact = cfg.badge_mode == "Compact";
    let rank_t = b.rank.map(|(r, of)| {
        (p.text(&ordinal(r), u * 1.0, TITLE), p.text(&format!("of {of}"), u * 0.62, DWRITE_FONT_WEIGHT_SEMI_BOLD))
    });
    let kinds_t = (!compact && !b.kinds.is_empty())
        .then(|| p.text(&b.kinds.join(" / "), u * 0.66, DWRITE_FONT_WEIGHT_SEMI_BOLD));
    // the one thing to read first: what to do with this card
    let verdict = b.verdict.as_ref().filter(|_| cfg.badge_verdict).map(|v| {
        let head = p.text(v.call.label(), u * 1.0, TITLE);
        let why = (!compact).then(|| p.text(&v.why, u * 0.66, DWRITE_FONT_WEIGHT_SEMI_BOLD));
        (v, head, why)
    });
    let strip_h = verdict.as_ref().map_or(0., |(_, head, why)| head.h + why.as_ref().map_or(0., |t| t.h) + u * 0.35);
    let meter_w = u * 1.9;
    // it stands in the strip, and its eyebrows stick out when they're up
    let face = face.filter(|_| strip_h > 0. && cfg.badge_face);
    let face_w = if face.is_some() { (strip_h * FACE).round() } else { 0. };
    let over = if face.is_some() { (face_w - strip_h).max(0.) } else { 0. };
    let strip_w = verdict.as_ref().map_or(0., |(_, head, why)| {
        face_w + (head.w + meter_w + pad * 3.).max(why.as_ref().map_or(0., |t| t.w) + pad * 2.) + 6.
    });
    let row1 = u * 2.5;
    let row2 = kinds_t.as_ref().map(|t| t.h + pad * 0.9).unwrap_or(0.0);
    let tier_w = (tier_t.w + 2.0 * pad).max(row1 - 6.0);
    let rank_w = rank_t.as_ref().map(|(a, b)| a.w.max(b.w) + 2.0 * pad).unwrap_or(0.0);
    let content_w = tier_w + pad + wr_t.w.max(sub_t.w) + pad * 2.0 + rank_w;
    let kinds_w = kinds_t.as_ref().map(|t| t.w + 2.0 * pad).unwrap_or(0.0);
    let w = card_w.max(content_w).max(kinds_w).max(strip_w).ceil();
    let notes: Vec<_> = b
        .note
        .split(" · ")
        .filter(|s| !s.is_empty() && !compact)
        .take(if cfg.badge_mode == "Detailed" { 6 } else { 3 })
        .map(|s| p.text(s, u * 0.67, DWRITE_FONT_WEIGHT_SEMI_BOLD))
        .collect();
    let w = notes.iter().fold(w, |width, text| width.max((text.w + u).ceil()));
    let note_h = notes.len() as f32 * u * 0.95;
    // everything below the strip starts at `top`
    let top = over + 3.0 + if strip_h > 0.0 { strip_h + 3.0 } else { 0.0 };
    let h = (top + note_h + row1 + row2 + 3.0 + if row2 > 0.0 { 3.0 } else { 0.0 }).ceil();
    let tier = b.tier;
    // the single best / worst augment of the whole set gets a coloured frame
    let border = match b.rank {
        Some((1, _)) => GOOD,
        Some((r, of)) if r == of && of > 1 => BAD,
        _ => verdict.as_ref().map_or(tier.rgb(), |(v, ..)| v.call.rgb()),
    };
    let band = b.rank.map(|(r, of)| rank_band(r, of)).unwrap_or(0);
    let draw = move |p: &mut Painter| {
        p.fill(0.5, over + 0.5, w - 1.0, h - over - 1.0, 7.0, BG, 0.95);
        if let Some((v, head, why)) = &verdict {
            let left = 3.0 + pad + (face_w - pad * 0.1).max(0.);
            p.fill(3.0, over + 3.0, w - 6.0, strip_h, 5.0, v.call.rgb(), 1.0);
            p.draw(head, left, over + 3.0 + u * 0.12, INK);
            // how sure the samples are: one to three bars
            let (bar, gap) = (u * 0.42, u * 0.18);
            for i in 0..3 {
                let height = u * (0.38 + 0.2 * i as f32);
                let x = w - 3.0 - pad - (3 - i) as f32 * (bar + gap) + gap;
                let alpha = if i < v.sure as usize { 1.0 } else { 0.25 };
                p.fill(x, over + 3.0 + u * 0.12 + head.h * 0.82 - height, bar, height, 1.0, INK, alpha);
            }
            if let Some(why) = why {
                p.draw(why, left, over + 3.0 + u * 0.12 + head.h, INK);
            }
        }
        // tier block
        p.fill(3.0, top, tier_w, row1, 5.0, tier.rgb(), 1.0);
        p.draw(&tier_t, 3.0 + (tier_w - tier_t.w) / 2.0, top + (row1 - tier_t.h) / 2.0, tier.text_rgb());
        // win rate + what it is
        let tx = 3.0 + tier_w + pad;
        let block = wr_t.h + sub_t.h * 0.9;
        let ty = top + (row1 - block) / 2.0;
        p.draw(&wr_t, tx, ty, FG);
        p.draw(&sub_t, tx, ty + wr_t.h * 0.95, DIM);
        // rank, right-aligned
        if let Some((big, small)) = &rank_t {
            let rx = w - 3.0 - rank_w;
            let rgb = match band {
                1 => [0x1f, 0x7a, 0x45],
                -1 => [0x9b, 0x2c, 0x2c],
                _ => [0x32, 0x27, 0x4f],
            };
            p.fill(rx, top, rank_w, row1, 5.0, rgb, 1.0);
            let block = big.h + small.h * 0.85;
            let ry = top + (row1 - block) / 2.0;
            p.draw(big, rx + (rank_w - big.w) / 2.0, ry, FG);
            p.draw(small, rx + (rank_w - small.w) / 2.0, ry + big.h * 0.92, [0xdd, 0xd6, 0xee]);
        }
        if let Some(t) = &kinds_t {
            let fy = top + row1 + 3.0;
            p.fill(3.0, fy, w - 6.0, row2, 4.0, BG2, 1.0);
            p.draw(t, (w - t.w) / 2.0, fy + (row2 - t.h) / 2.0, DIM);
        }
        for (index, note) in notes.iter().enumerate() {
            p.draw(note, (w - note.w) / 2., h - note_h - 3. + index as f32 * u * 0.95, FG);
        }
        p.stroke(1.0, over + 1.0, w - 2.0, h - over - 2.0, 7.0, border, 2.0);
        if let Some(face) = face {
            p.face(face, face_w, 3.0 + pad * 0.45, over + 3.0 + strip_h - face_w);
        }
    };
    ([w, h], draw)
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
        let ([w, h], draw) = badge(&mut p, &b, face, cfg, pitch / 19. * cfg.badge_scale, pitch * CARD);
        let mut out = vec![];
        bitmap(&mut p, w as i32, h as i32, draw, |_, _, pixels| out = pixels.chunks_exact(4).map(|c| [c[2], c[1], c[0], c[3]]).collect());
        (!out.is_empty()).then_some(([w as usize, h as usize], out))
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

struct Overlay {
    cfg: Config,
    hinst: HINSTANCE,
    painter: Option<Painter>,
    activity: Activity,
    raise_timer: usize,
    relic_timer: usize,
    game_keys: Vec<(i32, String)>,
    badges: Vec<Layer>,
    panel: Option<Layer>,
    panel_content: Option<PanelContent>,
    panel_shown: bool,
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
            game_keys,
            badges: vec![],
            panel: None,
            panel_content: None,
            panel_shown: false,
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
            for timer in [self.raise_timer, self.relic_timer] {
                let _ = KillTimer(HWND::default(), timer);
            }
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

    /// Render `draw` into a w x h premultiplied bitmap and push it to the layered window.
    unsafe fn present(painter: &mut Painter, layer: &mut Layer, x: i32, y: i32, w: i32, h: i32, draw: impl FnOnce(&mut Painter)) {
        let (w, h) = (w.max(1), h.max(1));
        bitmap(painter, w, h, draw, |screen, mem, pixels| {
            if let Ok(mut cap) = CAPTURE.lock() {
                if let Some(cap) = cap.as_mut() {
                    cap.insert(layer.hwnd.0 as isize, (x, y, w, h, pixels.to_vec()));
                }
            }
            let blend =
                BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let _ = UpdateLayeredWindow(
                layer.hwnd,
                screen,
                Some(&POINT { x, y }),
                Some(&SIZE { cx: w, cy: h }),
                mem,
                Some(&POINT { x: 0, y: 0 }),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            layer.rect = (x, y, w, h);
        });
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
        if badges.is_empty() {
            for layer in self.badges.iter_mut().filter(|l| l.visible) {
                Self::show(layer, false);
            }
            return;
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
        let u = pitch / 19.0 * self.cfg.badge_scale;
        let card_w = pitch * CARD;
        let title_top = badges.iter().map(|b| b.y).fold(f32::INFINITY, f32::min);
        let bottom = title_top - pitch * 0.685 - u * 0.3;
        let faces = faces(badges);
        for (i, layer) in self.badges.iter_mut().enumerate() {
            let Some(b) = badges.get(i) else {
                if layer.visible {
                    Self::show(layer, false);
                }
                continue;
            };
            let Some(p) = self.painter.as_mut() else { return };
            let ([w, h], draw) = badge(p, b, faces[i], &self.cfg, u, card_w);
            let x = (b.x + b.w / 2.0 - w / 2.0) as i32;
            let y = (bottom - h).max(0.0) as i32;
            Self::present(p, layer, x + self.view.x, y + self.view.y, w as i32, h as i32, draw);
            if !layer.visible {
                Self::show(layer, true);
            }
        }
    }

    // ---- the F8 panel

    unsafe fn render_panel(&mut self) {
        if self.suspended {
            return;
        }
        let Some(c) = self.panel_content.clone() else {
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
        let sub = p.text(&c.subtitle, s * 0.85, DWRITE_FONT_WEIGHT_NORMAL);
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
                        p.text(n, s, DWRITE_FONT_WEIGHT_NORMAL),
                        p.text(&format!("{:.1}%", wr * 100.0), s * 0.85, DWRITE_FONT_WEIGHT_NORMAL),
                    )
                })
                .collect();
            let avoid: Vec<_> =
                col.avoid.iter().map(|(t, n)| p.text(&format!("✗ {}  {n}", t.label()), s * 0.8, DWRITE_FONT_WEIGHT_NORMAL)).collect();
            let name_w = rows.iter().map(|r| r.2.w).fold(0.0, f32::max);
            let wr_w = rows.iter().map(|r| r.3.w).fold(0.0, f32::max);
            let w = (s * 1.9 + name_w + s * 0.8 + wr_w).max(avoid.iter().map(|a| a.w).fold(head.w, f32::max));
            cols.push(ColT { head, color: col.color, rows, avoid, w, name_w });
        }
        let builds: Vec<_> = c
            .builds
            .iter()
            .map(|(k, v)| (p.text(&format!("{k}:"), s * 0.85, DWRITE_FONT_WEIGHT_NORMAL), p.text(v, s * 0.85, DWRITE_FONT_WEIGHT_NORMAL)))
            .collect();
        let label_w = builds.iter().map(|b| b.0.w).fold(0.0, f32::max);
        let footer = p.text(&c.footer, s * 0.75, DWRITE_FONT_WEIGHT_NORMAL);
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
            + s * 0.7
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
        Self::present(p, layer, x + view.x, y + view.y, w as i32, h as i32, |p| {
            p.fill(0.5, 0.5, w - 1.0, h - 1.0, 8.0, BG, 0.94);
            p.stroke(0.5, 0.5, w - 1.0, h - 1.0, 8.0, [0x35, 0x2c, 0x4e], 1.0);
            let mut y = pad;
            p.face(Face { mood: c.mood, ..Default::default() }, face_w, pad, y + (top_h - face_w) / 2.);
            let left = pad + face_w + s * 0.6;
            p.draw(&title, left, y, FG);
            p.draw(&sub, left, y + title.h, DIM);
            y += top_h + s * 0.7;
            if let Some((k, v)) = &lead {
                p.fill(pad * 0.5, y, w - pad, v.h + s * 0.6, 6.0, BG2, 1.0);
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
                    p.draw(tt, x, on - tt.base, tier.rgb());
                    p.draw(nt, x + s * 1.9, ry, FG);
                    p.draw(wt, x + col.w - wt.w, on - wt.base, DIM);
                    ry += row_h;
                }
                ry += s * 0.2;
                for a in &col.avoid {
                    p.draw(a, x, ry, [0xd6, 0x7a, 0x92]);
                    ry += s * 1.15;
                }
                let _ = col.name_w;
                x += col.w + gap;
            }
            y += s * 1.5 + max_rows * row_h + max_avoid * s * 1.15 + s * 0.6;
            if !builds.is_empty() {
                p.fill(pad * 0.5, y - 0.25 * s, w - pad, builds.len() as f32 * 1.35 * s + 0.5 * s, 6.0, BG2, 0.96);
            }
            for (k, v) in &builds {
                p.draw(k, pad, y, FUR);
                p.draw(v, pad + label_w + s * 0.5, y, FG);
                y += s * 1.35;
            }
            y += s * 0.5;
            p.draw(&footer, pad, y, DIM);
        });
        let shown = self.panel_shown;
        let layer = self.panel.as_mut().unwrap();
        if layer.visible != shown {
            Self::show(layer, shown);
        }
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
            let next = target.as_ref().map(|t| p.text(&format!("Next: {t}"), s * 0.8, DWRITE_FONT_WEIGHT_SEMI_BOLD));
            (*push, p.text(word, s * 1.35, TITLE), p.text(why, s * 0.95, DWRITE_FONT_WEIGHT_SEMI_BOLD), next)
        });
        let clocks: Vec<_> = hud
            .inhibitors
            .iter()
            .map(|(ours, left)| {
                let label = p.text(if *ours { "Your inhibitor" } else { "Their inhibitor" }, s * 0.8, DWRITE_FONT_WEIGHT_SEMI_BOLD);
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
        Self::present(p, layer, self.view.x + x as i32, self.view.y + y as i32, w as i32, h as i32, |p| {
            if let Some((push, word, why, next)) = &call {
                let ink = if *push { GOOD } else { BAD };
                let x = (w - call_w) / 2.;
                p.fill(x, 1., call_w, call_h, s * 0.35, BG, 0.92);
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
                p.fill(x, y, chip(c), clocks_h, s * 0.3, BG, 0.92);
                p.fill(x, y, s * 0.2, clocks_h, s * 0.1, side, 1.);
                p.draw(label, x + pad, y + (clocks_h - label.h) / 2., DIM);
                p.draw(time, x + pad * 1.6 + label.w, y + (clocks_h - time.h) / 2., if *left <= 20 { YELLOW } else { FG });
                x += chip(c) + gap;
            }
        });
        if !layer.visible {
            Self::show(layer, true);
        }
        self.hud_drawn = Some(hud);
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
        let s = (vh / 1440. * 19. * self.cfg.panel_scale).max(10.);
        // beside the players' cards, not over them
        let w = (vw * 0.155).clamp(s * 10., s * 17.).ceil();
        let (pad, room) = (s * 0.9, w - s * 1.8);
        let head = p.text("Your draft", s, TITLE);
        let chance = m.chance.map(|c| {
            let big = p.text(&format!("{:.0}%", c * 100.), s * 2.6, TITLE);
            (c as f32, big, p.block("to win, going by the champions alone", s * 0.78, DWRITE_FONT_WEIGHT_SEMI_BOLD, room))
        });
        let damage = m.physical.map(|a| {
            let line = format!("Their damage: {a}% physical, {}% magic", 100 - a);
            (a as f32 / 100., p.block(&line, s * 0.8, DWRITE_FONT_WEIGHT_SEMI_BOLD, room))
        });
        let tips: Vec<_> = m.tips.iter().map(|t| p.block(t, s * 0.85, DWRITE_FONT_WEIGHT_NORMAL, room - s * 0.7)).collect();
        let (bar, gap) = (s * 0.4, s * 0.55);
        let mut h = pad * 2. + head.h;
        h += chance.as_ref().map_or(0., |(_, big, sub)| big.h + bar + s * 0.35 + sub.h);
        h += damage.as_ref().map_or(0., |(_, t)| gap + t.h + s * 0.25 + bar);
        h += tips.iter().map(|t| t.h + gap).sum::<f32>();
        let h = h.ceil();
        let (x, y) = ((vw * 0.006) as i32, ((vh - h) / 2.).max(0.) as i32);
        let layer = self.match_layer.as_mut().unwrap();
        Self::present(p, layer, self.view.x + x, self.view.y + y, w as i32, h as i32, |p| {
            p.fill(0.5, 0.5, w - 1., h - 1., 8., BG, 0.94);
            let mut y = pad;
            p.draw(&head, pad, y, DIM);
            y += head.h;
            let split = |p: &Painter, y: f32, share: f32, a: [u8; 3], b: [u8; 3]| {
                let cut = (room - 3.) * share.clamp(0.02, 0.98);
                p.fill(pad, y, cut, bar, bar / 2., a, 1.);
                p.fill(pad + cut + 3., y, room - 3. - cut, bar, bar / 2., b, 1.);
            };
            if let Some((c, big, sub)) = &chance {
                p.draw(big, pad, y, FG);
                y += big.h;
                // beside the number, which it's looking at
                let side = (head.h + big.h).min(room - big.w - s * 0.4);
                p.face(Face { mood: crate::face::mood(*c as f64 - 0.5), gaze: [-1., 0.2], asleep: false }, side, w - pad - side, y - side);
                split(p, y, *c, GOOD, BAD);
                y += bar + s * 0.35;
                p.draw(sub, pad, y, DIM);
                y += sub.h;
            }
            if let Some((share, t)) = &damage {
                y += gap;
                p.draw(t, pad, y, FG);
                y += t.h + s * 0.25;
                split(p, y, *share, [0xf0, 0x9a, 0x5a], [0x6f, 0x9c, 0xff]);
                y += bar;
            }
            for t in &tips {
                y += gap;
                p.fill(pad, y + s * 0.12, 3., t.h - s * 0.24, 1.5, FUR, 1.);
                p.draw(t, pad + s * 0.7, y, FG);
                y += t.h;
            }
        });
        if !layer.visible {
            Self::show(layer, true);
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
            labels.iter().map(|l| l.as_ref().map(|(t, rem)| (p.text(t, s, DWRITE_FONT_WEIGHT_BOLD), *rem))).collect();
        let size = ms.round() as i32;
        let layer = self.relic_layer.as_mut().unwrap();
        Self::present(p, layer, self.view.x + mx.round() as i32, self.view.y + my.round() as i32, size, size, |p| {
            for (i, t) in texts.iter().enumerate() {
                let Some((t, rem)) = t else { continue };
                let (cx, cy) = (RELIC_UV[i].0 * ms, RELIC_UV[i].1 * ms);
                let (bw, bh) = (t.w + s * 0.55, t.h + s * 0.2);
                let (bx, by) = ((cx - bw / 2.0).clamp(1.0, ms - bw - 1.0), (cy - bh / 2.0).clamp(1.0, ms - bh - 1.0));
                let side = if i < 2 { [0x3a, 0xa0, 0xff] } else { [0xff, 0x5a, 0x5a] };
                p.fill(bx, by, bw, bh, bh * 0.3, BG, 0.92);
                p.stroke(bx + 0.5, by + 0.5, bw - 1.0, bh - 1.0, bh * 0.3, side, 1.5);
                let rgb = if *rem <= 10.0 { YELLOW } else { FG };
                p.draw(t, bx + (bw - t.w) / 2.0, by + (bh - t.h) / 2.0, rgb);
            }
        });
        if !layer.visible {
            Self::show(layer, true);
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
                    self.render_panel();
                }
            }
            OverlayCmd::PanelVisible(v) => {
                self.panel_shown = v.unwrap_or(!self.panel_shown);
                self.auto_panel.by_hand(self.panel_shown);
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

unsafe fn run(cfg: Config, rx: Receiver<OverlayCmd>, tid: Arc<AtomicU32>, relics: RelicRef) -> windows::core::Result<()> {
    // make sure this thread has a message queue before publishing its id
    let mut msg = MSG::default();
    let _ = PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_NOREMOVE);
    tid.store(GetCurrentThreadId(), Ordering::Release);

    let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
    let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst, lpszClassName: w!("AramOverlayLayer"), ..Default::default() };
    RegisterClassW(&class);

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
                1 => ov.handle(OverlayCmd::PanelVisible(None)),
                2 => toggle_companion(),
                3 => quit(),
                4 if ov.activity == Activity::Mayhem => crate::diagnostics::REQUESTED.store(true, Ordering::Relaxed),
                5 if ov.activity == Activity::Mayhem => crate::runtime::send(crate::state::UiCmd::Rescan),
                id @ 11..=14 => ov.mark_relic(id - 11),
                _ => {}
            },
            WM_APP_RESTORE_TRAY => update_tray(hinst, ov.activity, NIM_ADD),
            WM_APP_TRAY_FWD => match (msg.lParam.0 as u32) & 0xffff {
                WM_LBUTTONUP => ensure_companion(),
                WM_RBUTTONUP => {
                    let cmd = tray.map(|h| tray_menu(h, ov.activity)).unwrap_or(0);
                    match cmd {
                        1 => ensure_companion(),
                        2 => ov.handle(OverlayCmd::PanelVisible(None)),
                        3 => set_autostart(!autostart_enabled()),
                        4 => quit(),
                        5 | 6 => crate::runtime::send(crate::state::UiCmd::Sleep { until_next: cmd == 6 }),
                        7 => crate::runtime::send(crate::state::UiCmd::Resume),
                        _ => {}
                    }
                }
                _ => {}
            },
            WM_TIMER if msg.wParam.0 == ov.relic_timer => {
                ov.render_relics();
                ov.render_hud();
                ov.render_matchup();
            }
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
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_go_by_the_rank_and_look_at_the_best_card() {
        let card = |x: f32, rank, delta, call: Option<Call>| Badge {
            x,
            w: 200.,
            rank,
            delta,
            verdict: call.map(|call| crate::draft::Verdict { call, why: String::new(), sure: 1 }),
            ..example()
        };
        let of = |cards: &[Badge]| -> Vec<_> { faces(cards).into_iter().map(|f| f.map(|f| (f.mood, f.gaze[0]))).collect() };
        // the worst of its kind, one from the middle and the best, which is the one to take
        let three = [card(100., Some((47, 47)), 0.05, Some(Call::Reroll)), card(600., Some((24, 47)), -0.05, Some(Call::Skip)), card(1_100., Some((1, 47)), 0., Some(Call::Take))];
        assert_eq!(of(&three), [Some((0., 1.)), Some((0.5, 1.)), Some((1., 0.))]);
        // the same when it's in the middle and the others are still to be rerolled
        let middle = [card(100., None, 0.05, Some(Call::Reroll)), card(600., Some((1, 1)), 0., Some(Call::Keep)), card(1_100., None, -0.05, Some(Call::Reroll))];
        assert_eq!(of(&middle), [Some((1., 1.)), Some((0.5, 0.)), Some((0., -1.))]);
        // nothing to go by, and no card to look at
        assert_eq!(of(&[card(100., None, f64::NAN, None), card(600., Some((1, 9)), 0., Some(Call::Close))]), [None, Some((1., 0.))]);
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
