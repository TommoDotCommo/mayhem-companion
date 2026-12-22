//! Speaks callouts with the voices built into Windows, on a thread of its own.
use std::collections::VecDeque;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Once, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Media::Speech::*;
use windows::Win32::System::Com::*;

/// Advice about the next few seconds is worth nothing after this long in the queue.
const STALE: Duration = Duration::from_secs(4);

pub struct Voice {
    tx: Sender<(String, bool, Instant)>,
}

impl Voice {
    /// `name` "" = the Windows default. The thread ends with the last `Voice`.
    pub fn start(name: &str, volume: u32, speed: i32) -> Voice {
        let (tx, rx) = channel::<(String, bool, Instant)>();
        let name = name.to_string();
        let run = move || unsafe {
            let _com = Com::new();
            let voice: ISpVoice = match CoCreateInstance(&SpVoice, None, CLSCTX_ALL) {
                Ok(v) => v,
                Err(e) => return log::error!("voice callouts: {e}"),
            };
            if let Some((_, token)) = tokens().into_iter().find(|t| t.0 == name) {
                let _ = voice.SetVoice(&token);
            }
            let _ = voice.SetVolume(volume.min(100) as u16);
            let _ = voice.SetRate(speed.clamp(-10, 10));
            let mut queue: VecDeque<(String, Instant)> = VecDeque::new();
            let mut said = false;
            loop {
                let next = if queue.is_empty() { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { rx.recv_timeout(Duration::from_millis(80)) };
                let flags = match next {
                    Ok((text, true, at)) => {
                        queue = [(text, at)].into();
                        SPF_PURGEBEFORESPEAK.0
                    }
                    Ok((text, false, at)) => {
                        queue.push_back((text, at));
                        0
                    }
                    Err(RecvTimeoutError::Timeout) => 0,
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                queue.retain(|(_, at)| at.elapsed() < STALE);
                let mut state = SPVOICESTATUS::default();
                // "not done" and not "speaking": it takes a moment to start
                let busy = said && voice.GetStatus(&mut state, &mut PWSTR::null()).is_ok() && state.dwRunningState & SPRS_DONE.0 as u32 == 0;
                if busy && flags == 0 {
                    continue;
                }
                let Some((text, _)) = queue.pop_front() else { continue };
                said = true;
                if let Err(e) = voice.Speak(&HSTRING::from(text), (SPF_ASYNC.0 | SPF_IS_NOT_XML.0 | flags) as u32, None) {
                    log::warn!("voice callouts: {e}");
                }
            }
            let _ = voice.WaitUntilDone(6000);
        };
        let _ = std::thread::Builder::new().name("voice".into()).spawn(run);
        Voice { tx }
    }

    /// `now` cuts off whatever is being said.
    pub fn say(&self, text: &str, now: bool) {
        let _ = self.tx.send((text.into(), now, Instant::now()));
    }
}

struct Com(bool);
impl Com {
    unsafe fn new() -> Com {
        Com(CoInitializeEx(None, COINIT_MULTITHREADED).is_ok())
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

unsafe fn text(p: windows::core::Result<PWSTR>) -> Option<String> {
    let p = p.ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

/// Installed voices: the classic ones, and those that come with Windows' language packs.
unsafe fn tokens() -> Vec<(String, ISpObjectToken)> {
    let mut out: Vec<(String, ISpObjectToken)> = vec![];
    for place in [SPCAT_VOICES, w!("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech_OneCore\\Voices")] {
        let Ok(category) = CoCreateInstance::<_, ISpObjectTokenCategory>(&SpObjectTokenCategory, None, CLSCTX_ALL) else { continue };
        if category.SetId(place, false).is_err() {
            continue;
        }
        let Ok(all) = category.EnumTokens(PCWSTR::null(), PCWSTR::null()) else { continue };
        let mut n = 0;
        let _ = all.GetCount(&mut n);
        for token in (0..n).filter_map(|i| all.Item(i).ok()) {
            let Some(name) = text(token.GetStringValue(PCWSTR::null())) else { continue };
            // "Microsoft Zira Desktop - English (United States)" and "Microsoft Zira - English (United States)"
            let plain = |s: &str| s.replace(" Desktop", "");
            if !out.iter().any(|o| plain(&o.0) == plain(&name)) {
                out.push((name, token));
            }
        }
    }
    out
}

/// Names to choose from. Empty at first: Windows takes a moment to list them, then `ready` is called.
pub fn names(ready: fn()) -> &'static [String] {
    static LIST: OnceLock<Vec<String>> = OnceLock::new();
    static ASKED: Once = Once::new();
    ASKED.call_once(|| {
        std::thread::spawn(move || unsafe {
            let _com = Com::new();
            let _ = LIST.set(tokens().into_iter().map(|t| t.0).collect());
            ready();
        });
    });
    LIST.get().map_or(&[], |l| l)
}

/// "Microsoft Zira Desktop - English (United States)" -> "Zira, English (United States)"
pub fn short(name: &str) -> String {
    name.trim_start_matches("Microsoft ").replace(" Desktop", "").replace(" - ", ", ")
}
