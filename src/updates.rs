//! Verified GitHub release downloads, installed on the next service launch.
use crate::{
    config::{data_dir, Config},
    state::{repaint, SharedRef},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const RELEASE: &str = "https://api.github.com/repos/TommoDotCommo/mayhem-companion/releases/latest";
/// What the repository, and the program in a release, may be called. Versions before 0.19 know only
/// the first, so both keep it until hardly anybody has one of those.
const NAMES: [&str; 2] = ["mayhem-companion", "mayhaps"];
const CHECK: Duration = Duration::from_secs(6 * 3600);
/// How often to look for a quiet moment while an update waits.
const RETRY: Duration = Duration::from_secs(600);
/// How long to leave an update alone after it didn't take.
const AGAIN: Duration = Duration::from_secs(7 * 24 * 3600);
static WATCH: std::sync::OnceLock<std::thread::Thread> = std::sync::OnceLock::new();
static CHECKING: AtomicBool = AtomicBool::new(false);
#[derive(Serialize, Deserialize)]
struct Pending {
    version: String,
    hash: String,
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn newer(tag: &str) -> bool {
    let Ok(version) = semver::Version::parse(tag.trim_start_matches('v')) else {
        return false;
    };
    version.pre.is_empty() && version > semver::Version::parse(env!("CARGO_PKG_VERSION")).unwrap()
}
fn ours(url: &str) -> bool {
    NAMES.iter().any(|n| url.starts_with(&format!("https://github.com/TommoDotCommo/{n}/releases/download/")))
}
fn folder() -> std::path::PathBuf {
    data_dir().join("updates")
}
/// A verified download waiting to be installed.
fn staged(dir: &std::path::Path) -> Option<Pending> {
    let pending: Pending = serde_json::from_slice(&std::fs::read(dir.join("pending.json")).ok()?).ok()?;
    (newer(&pending.version) && hash(&std::fs::read(dir.join("pending.exe")).ok()?) == pending.hash).then_some(pending)
}
/// Did we try to install exactly this lately? Then something is wrong with it or with this PC, and
/// trying again unasked could go on forever.
fn tried(dir: &std::path::Path, hash: &str) -> bool {
    let file = dir.join("attempt.json");
    let recent = file.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().map_or(true, |t| t < AGAIN));
    recent && attempt(dir).is_some_and(|a| a.hash == hash)
}
/// The last install we started, unless we've since become that version.
fn attempt(dir: &std::path::Path) -> Option<Pending> {
    serde_json::from_slice::<Pending>(&std::fs::read(dir.join("attempt.json")).ok()?).ok().filter(|a| newer(&a.version))
}
/// Why the last install failed, while it still matters.
pub fn last_error() -> Option<String> {
    let dir = folder();
    attempt(&dir)?;
    let bytes = std::fs::read(dir.join("install-error.txt")).ok()?;
    // Windows PowerShell writes UTF-16
    let text = if bytes.starts_with(&[0xff, 0xfe]) {
        String::from_utf16_lossy(&bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    text.lines().map(str::trim).find(|l| !l.is_empty()).map(String::from)
}
fn status(shared: &SharedRef, message: String) {
    let ready = staged(&folder()).map(|p| p.version).unwrap_or_default();
    let mut s = shared.write().unwrap();
    s.update_status = message;
    s.update_ready = ready;
    drop(s);
    repaint();
}
pub fn check_async(shared: SharedRef, asked: bool) {
    if CHECKING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        status(&shared, "Checking for app updates…".into());
        let result = check(asked);
        status(&shared, result.unwrap_or_else(|e| format!("App update failed: {e}")));
        CHECKING.store(false, Ordering::SeqCst);
        if let Some(t) = WATCH.get() {
            t.unpark();
        }
    });
}
fn check(asked: bool) -> Result<String, String> {
    let release: serde_json::Value = crate::net::web()
        .get(RELEASE)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .into_json()
        .map_err(|e| e.to_string())?;
    let tag = release["tag_name"].as_str().ok_or("Release has no version")?;
    if !newer(tag) {
        return Ok("App is up to date".into());
    }
    let asset = release["assets"]
        .as_array()
        .ok_or("Release has no assets")?
        .iter()
        .find(|a| NAMES.iter().any(|n| a["name"] == format!("{n}.exe")))
        .ok_or("Release has no Windows executable")?;
    let url = asset["browser_download_url"].as_str().ok_or("Missing download URL")?;
    if !ours(url) {
        return Err("Unexpected release download URL".into());
    }
    let expected = asset["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("Release has no SHA-256 digest")?;
    let ready = format!("{tag} is ready to install.");
    if staged(&folder()).is_some_and(|p| p.version == tag && p.hash == expected.to_ascii_lowercase()) {
        return Ok(ready);
    }
    if !asked && tried(&folder(), &expected.to_ascii_lowercase()) {
        return Err(format!("{tag} didn't install last time. Check for app updates to try it again."));
    }
    let bytes = crate::net::get_within(url, Duration::from_secs(1200))?;
    if Some(bytes.len() as u64) != asset["size"].as_u64() || hash(&bytes) != expected.to_ascii_lowercase() || !bytes.starts_with(b"MZ") {
        return Err("Downloaded executable failed verification".into());
    }
    let dir = folder();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Remove the marker first: an interrupted write must never install a partial download.
    let _ = std::fs::remove_file(dir.join("pending.json"));
    std::fs::write(dir.join("pending.exe"), bytes).map_err(|e| e.to_string())?;
    let pending = Pending {
        version: tag.into(),
        hash: expected.to_ascii_lowercase(),
    };
    std::fs::write(dir.join("pending.json"), serde_json::to_vec(&pending).unwrap()).map_err(|e| e.to_string())?;
    Ok(ready)
}
pub fn start(shared: SharedRef) {
    std::thread::spawn(move || {
        let _ = WATCH.set(std::thread::current());
        let mut next = std::time::Instant::now();
        loop {
            let automatic = crate::runtime::automatic_updates(&Config::load());
            if std::time::Instant::now() >= next {
                next = std::time::Instant::now() + CHECK;
                if automatic {
                    check_async(shared.clone(), false);
                }
            }
            let ready = !shared.read().unwrap().update_ready.is_empty();
            if ready && automatic && idle(&shared) && install_pending(true, false) {
                log::info!("restarting to update");
                crate::overlay::quit();
            }
            let rest = next.saturating_duration_since(std::time::Instant::now());
            std::thread::park_timeout(if ready { rest.min(RETRY) } else { rest }); // a finished check wakes it
        }
    });
}
/// Whether the window has been open before, and with this version.
#[derive(Debug, PartialEq)]
pub enum Opened {
    First,
    /// From this version.
    Updated(String),
    Again,
}
pub fn opened() -> Opened {
    opened_in(&data_dir())
}
fn opened_in(dir: &std::path::Path) -> Opened {
    let (file, now) = (dir.join("last-version.txt"), env!("CARGO_PKG_VERSION"));
    let before = std::fs::read_to_string(&file).ok();
    if before.as_deref() != Some(now) {
        let _ = std::fs::write(file, now);
    }
    match before {
        None => Opened::First,
        Some(v) if v == now => Opened::Again,
        Some(v) => Opened::Updated(v),
    }
}
/// Nobody would notice a restart.
fn idle(shared: &SharedRef) -> bool {
    shared.read().unwrap().client == crate::state::Client::NotRunning
        && !crate::ipc::connected()
        && !crate::runtime::PAUSED.load(Ordering::Relaxed)
}
/// The button in the companion: install now and open the window again.
pub fn install_now(shared: &SharedRef) {
    if install_pending(false, true) {
        log::info!("restarting to update");
        crate::overlay::quit();
    }
    status(shared, "There's no update to install. Check for app updates again.".into());
}
fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}
fn installer_script(pid: u32, dir: &std::path::Path, target: &std::path::Path, expected_hash: &str, background: bool) -> String {
    let q = |p: &std::path::Path| ps_quote(&p.to_string_lossy());
    format!(
        r#"
$ErrorActionPreference = 'Stop'
Wait-Process -Id {pid} -ErrorAction SilentlyContinue
$target = {target}
$source = {source}
$backup = $target + '.previous'
$replacement = $target + '.update'
try {{
    if ((Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash.ToLower() -ne {hash}) {{ throw 'Checksum mismatch' }}
    Copy-Item -LiteralPath $source -Destination $replacement -Force
    if ((Get-FileHash -LiteralPath $replacement -Algorithm SHA256).Hash.ToLower() -ne {hash}) {{ throw 'Copied update checksum mismatch' }}
    $moved = $false
    for ($i = 0; $i -lt 30; $i++) {{
        try {{ Move-Item -LiteralPath $target -Destination $backup -Force; $moved = $true; break }}
        catch {{ Start-Sleep -Seconds 1 }}
    }}
    if (!$moved) {{ throw 'Executable is still in use' }}
    try {{ Move-Item -LiteralPath $replacement -Destination $target -Force }}
    catch {{ Move-Item -LiteralPath $backup -Destination $target -Force; throw }}
    Remove-Item -LiteralPath {marker} -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $source -Force -ErrorAction SilentlyContinue
}} catch {{
    $reason = $_
    try {{ $reason | Out-File -LiteralPath {error} }} catch {{ }}
}}
Start-Process -FilePath $target {args}
"#,
        pid = pid,
        target = q(target),
        source = q(&dir.join("pending.exe")),
        hash = ps_quote(expected_hash),
        marker = q(&dir.join("pending.json")),
        error = q(&dir.join("install-error.txt")),
        args = if background { "-ArgumentList '--background'" } else { "" }
    )
}

/// Run a detached helper that waits for this process to release the executable.
/// The old executable is backed up and restored if replacing it fails.
/// Unless `asked`, an update is only tried once: if the helper gets killed, the next launch must still work.
pub fn install_pending(background: bool, asked: bool) -> bool {
    let install = || -> Result<(), String> {
        let dir = folder();
        let marker = dir.join("pending.json");
        let pending: Pending = serde_json::from_slice(&std::fs::read(&marker).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        if !newer(&pending.version) {
            let _ = std::fs::remove_file(marker);
            return Err("Ignoring older staged update".into());
        }
        if !asked && tried(&dir, &pending.hash) {
            return Err("Already tried this update".into());
        }
        let source = dir.join("pending.exe");
        let bytes = std::fs::read(&source).map_err(|e| e.to_string())?;
        if hash(&bytes) != pending.hash {
            return Err("Staged update failed verification".into());
        }
        let _ = std::fs::remove_file(dir.join("install-error.txt"));
        std::fs::write(dir.join("attempt.json"), serde_json::to_vec(&pending).unwrap_or_default()).map_err(|e| e.to_string())?;
        let target = std::env::current_exe().map_err(|e| e.to_string())?;
        let script = installer_script(std::process::id(), &dir, &target, &pending.hash, background);
        use base64::Engine as _;
        let encoded = base64::engine::general_purpose::STANDARD.encode(script.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>());
        let mut command = std::process::Command::new("powershell.exe");
        command.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-EncodedCommand", &encoded]);
        // Let Windows PowerShell initialise its own modules when launched from PowerShell 7.
        command.env_remove("PSModulePath");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        command.spawn().map_err(|e| e.to_string())?;
        Ok(())
    };
    match install() {
        Ok(()) => true,
        Err(e) => {
            log::debug!("pending update: {e}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_knows_the_first_time_and_an_update() {
        let dir = std::env::temp_dir().join(format!("mayhem-opened-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(opened_in(&dir), Opened::First);
        assert_eq!(opened_in(&dir), Opened::Again);
        std::fs::write(dir.join("last-version.txt"), "0.14.0").unwrap();
        assert_eq!(opened_in(&dir), Opened::Updated("0.14.0".into()));
        assert_eq!(opened_in(&dir), Opened::Again);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn release_order_and_quoting() {
        assert!(newer("v99.0.0"));
        assert!(!newer("v99.0.0-beta.1"));
        assert!(!newer("v0.1.0"));
        assert!(!newer("bad"));
        assert_eq!(ps_quote("Tom's folder"), "'Tom''s folder'");
        let from = |place: &str| ours(&format!("https://github.com/{place}/releases/download/v1.0.0/mayhaps.exe"));
        assert!(from("TommoDotCommo/mayhem-companion") && from("TommoDotCommo/mayhaps"));
        assert!(!from("TommoDotCommo/other") && !from("Somebody/mayhaps") && !ours("http://github.com/TommoDotCommo/mayhaps/releases/download/"));
        let dir = std::env::temp_dir().join(format!("mayhem-staged-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stage = |version: &str, hash: String| {
            std::fs::write(dir.join("pending.exe"), b"new").unwrap();
            std::fs::write(dir.join("pending.json"), serde_json::to_vec(&Pending { version: version.into(), hash }).unwrap()).unwrap();
            staged(&dir).map(|p| p.version)
        };
        assert_eq!(stage("v99.0.0", hash(b"new")).as_deref(), Some("v99.0.0"));
        assert_eq!(stage("v99.0.0", hash(b"cut short")), None);
        assert_eq!(stage("v0.1.0", hash(b"new")), None);
        // once an install has been started, it isn't repeated unasked, whatever became of it
        let note = |version: &str| {
            let a = Pending { version: version.into(), hash: hash(b"new") };
            std::fs::write(dir.join("attempt.json"), serde_json::to_vec(&a).unwrap()).unwrap();
        };
        assert!(!tried(&dir, &hash(b"new")));
        note("v99.0.0");
        assert!(tried(&dir, &hash(b"new")) && !tried(&dir, &hash(b"newer still")));
        note(concat!("v", env!("CARGO_PKG_VERSION")));
        assert!(!tried(&dir, &hash(b"new")) && attempt(&dir).is_none(), "it worked");
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(hash(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}

#[cfg(all(test, windows))]
mod installer_tests {
    use super::*;
    use base64::Engine as _;

    #[test]
    fn installer_replaces_and_backs_up_or_rejects_tampering_with_quoted_paths() {
        for tampered in [false, true] {
            let dir = std::env::temp_dir().join(format!("mayhem-installer-test-{}-{tampered}", std::process::id()));
            let updates = dir.join("Tom's update folder");
            let app = dir.join("Tom's app folder");
            std::fs::create_dir_all(&updates).unwrap();
            std::fs::create_dir_all(&app).unwrap();
            let target = app.join("companion.exe");
            let started = dir.join("restarted.txt");
            let old = b"old executable";
            // Use a valid signed Windows executable rather than malformed .exe bytes that scanners may quarantine.
            let new = std::fs::read(std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("whoami.exe")).unwrap();
            std::fs::write(&target, old).unwrap();
            std::fs::write(updates.join("pending.exe"), &new).unwrap();
            std::fs::write(updates.join("pending.json"), b"test marker").unwrap();
            let expected = if tampered { "0".repeat(64) } else { hash(&new) };
            // Stub only the final restart: exercise the real file replacement script without launching a second app.
            let script = format!(
                "function Start-Process {{ param($FilePath, $ArgumentList) Set-Content -LiteralPath {} -Value $FilePath }}\n{}",
                ps_quote(&started.to_string_lossy()),
                installer_script(2147483647, &updates, &target, &expected, false)
            );
            let encoded = base64::engine::general_purpose::STANDARD.encode(script.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>());
            let status = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded])
                .env_remove("PSModulePath")
                .status()
                .unwrap();
            assert!(status.success());
            assert_eq!(updates.join("pending.json").exists(), tampered, "a failed one can be tried again");
            assert_eq!(std::fs::read_to_string(&started).unwrap().trim(), target.to_string_lossy());
            if tampered {
                assert_eq!(std::fs::read(&target).unwrap(), old);
                assert!(updates.join("install-error.txt").exists());
                assert!(!app.join("companion.exe.previous").exists());
            } else {
                assert_eq!(std::fs::read(&target).unwrap(), new, "Installer error: {}", std::fs::read_to_string(updates.join("install-error.txt")).unwrap_or_default());
                assert_eq!(std::fs::read(app.join("companion.exe.previous")).unwrap(), old);
                assert!(!updates.join("pending.exe").exists());
                assert!(!updates.join("install-error.txt").exists());
            }
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}
