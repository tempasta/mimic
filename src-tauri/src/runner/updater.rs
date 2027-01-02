//! Self-update checks and update flows.
//!
//! Source builds fast-forward the repository with ``git pull --ff-only``.
//! Frozen builds download the latest Windows release zip and swap the
//! executable. Every failure degrades to "skip": Mimic always starts.

use std::env;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::blocking::Client;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::app_state::AppState;
use crate::models::constants::APP_VERSION;
use crate::models::ipc::UpdaterState;
use crate::paths;

pub const REPO_API: &str = "https://api.github.com/repos/tempasta/mimic";
pub const TIMEOUT_SECS: u64 = 5;
pub const DOWNLOAD_TIMEOUT_SECS: u64 = 60;
const SKIP_ENV: &str = "MIMIC_SKIP_UPDATER";
const GIT_TIMEOUT_SECS: u64 = 15;
const CHUNK_SIZE: usize = 65536;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub tag: String,
    pub version: String,
    pub asset_name: String,
    pub url: String,
}

#[derive(Debug, Clone)]
enum PendingUpdate {
    Source,
    Exe(ReleaseAsset),
}

fn pending_slot() -> &'static Mutex<Option<PendingUpdate>> {
    static PENDING: OnceLock<Mutex<Option<PendingUpdate>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(None))
}

/// True when running from a bundled binary rather than ``tauri dev``.
pub fn is_frozen() -> bool {
    !cfg!(debug_assertions)
}

/// Parse "v1.10.2rc1" into numeric components [1, 10, 2].
pub fn version_parts(version: &str) -> Vec<u64> {
    let trimmed = version.trim().trim_start_matches(['v', 'V']);
    let mut parts = Vec::new();
    for piece in trimmed.split('.') {
        let digits: String = piece.chars().take_while(|ch| ch.is_ascii_digit()).collect();
        parts.push(digits.parse::<u64>().unwrap_or(0));
    }
    if parts.is_empty() { vec![0] } else { parts }
}

/// Numerically compare two dotted versions; -1, 0, or 1.
pub fn compare_versions(a: &str, b: &str) -> i32 {
    let mut parts_a = version_parts(a);
    let mut parts_b = version_parts(b);
    let width = parts_a.len().max(parts_b.len());
    parts_a.resize(width, 0);
    parts_b.resize(width, 0);
    for (x, y) in parts_a.iter().zip(parts_b.iter()) {
        if x != y {
            return if x < y { -1 } else { 1 };
        }
    }
    0
}

/// Different short SHA than the local HEAD means an update is available.
pub fn source_update_available(commit: &Value, local_sha: &str) -> bool {
    let remote = commit
        .get("sha")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let local = local_sha.trim();
    if remote.is_empty() || local.is_empty() {
        return false;
    }
    !remote.starts_with(local)
}

/// Extract the Windows zip asset info from a ``/releases/latest`` JSON.
pub fn parse_release_assets(release: &Value) -> Option<ReleaseAsset> {
    if !release.is_object() {
        return None;
    }
    let tag = release
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let version = if tag.to_lowercase().starts_with('v') {
        tag[1..].to_string()
    } else {
        tag.clone()
    };
    let assets = release.get("assets").and_then(Value::as_array)?;
    for asset in assets {
        let name = asset.get("name").and_then(Value::as_str).unwrap_or("");
        let url = asset
            .get("browser_download_url")
            .and_then(Value::as_str)
            .unwrap_or("");
        let lowered = name.to_lowercase();
        if !lowered.ends_with(".zip") || !lowered.contains("windows") {
            continue;
        }
        if url.is_empty() {
            continue;
        }
        return Some(ReleaseAsset {
            tag,
            version,
            asset_name: name.to_string(),
            url: url.to_string(),
        });
    }
    None
}

/// Latest release tag newer than our version.
pub fn exe_update_available(release: &Value, current_version: &str) -> bool {
    let tag = release
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if tag.is_empty() {
        return false;
    }
    compare_versions(tag, current_version) > 0
}

/// Best-effort removal of ``<exe>.old`` left by a previous binary swap.
pub fn cleanup_old_exe(exe_path: &str) -> bool {
    fs::remove_file(format!("{}.old", exe_path)).is_ok()
}

fn push_git_candidates(candidates: &mut Vec<PathBuf>, root: &Path) {
    candidates.push(root.join("Git").join("cmd").join("git.exe"));
    candidates.push(root.join("Git").join("bin").join("git.exe"));
}

fn git_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(explicit) = env::var_os("MIMIC_GIT") {
        if !explicit.is_empty() {
            candidates.push(PathBuf::from(explicit));
        }
    }
    #[cfg(windows)]
    {
        for key in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
            if let Some(root) = env::var_os(key) {
                push_git_candidates(&mut candidates, &PathBuf::from(root));
            }
        }
        if let Some(local) = env::var_os("LocalAppData") {
            push_git_candidates(&mut candidates, &PathBuf::from(local).join("Programs"));
        }
        if let Some(user) = env::var_os("UserProfile") {
            candidates.push(
                PathBuf::from(user)
                    .join("scoop")
                    .join("apps")
                    .join("git")
                    .join("current")
                    .join("cmd")
                    .join("git.exe"),
            );
        }
        candidates.push(PathBuf::from(r"C:\ProgramData\chocolatey\bin\git.exe"));
    }
    candidates
}

fn git_executable() -> PathBuf {
    for candidate in git_candidates() {
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from("git")
}

fn run_git(args: &[&str], timeout: Duration) -> Option<String> {
    let mut child = Command::new(git_executable())
        .args(args)
        .current_dir(paths::base_dir())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0000)
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    let out_handle = thread::spawn(move || {
        let mut text = String::new();
        if let Some(pipe) = stdout.as_mut() {
            let _ = pipe.read_to_string(&mut text);
        }
        text
    });
    let err_handle = thread::spawn(move || {
        let mut text = String::new();
        if let Some(pipe) = stderr.as_mut() {
            let _ = pipe.read_to_string(&mut text);
        }
        text
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let output = out_handle.join().unwrap_or_default();
    let _ = err_handle.join();
    match status {
        Some(status) if status.success() => Some(output.trim().to_string()),
        _ => None,
    }
}

pub fn git_short_sha() -> String {
    run_git(
        &["rev-parse", "--short", "HEAD"],
        Duration::from_secs(GIT_TIMEOUT_SECS),
    )
    .unwrap_or_default()
}

/// Display version: frozen -> "v1.2.0", source -> "v1.2.0-83368f6".
pub fn current_version_label() -> String {
    if is_frozen() {
        return format!("v{}", APP_VERSION);
    }
    let sha = git_short_sha();
    if sha.is_empty() {
        format!("v{}", APP_VERSION)
    } else {
        format!("v{}-{}", APP_VERSION, sha)
    }
}

pub fn fetch_json(url: &str) -> Option<Value> {
    let client = Client::builder()
        .timeout(Duration::from_secs(TIMEOUT_SECS))
        .build()
        .ok()?;
    let response = client
        .get(url)
        .header("User-Agent", "Mimic-Updater")
        .header("Accept", "application/vnd.github+json")
        .send()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    response.json::<Value>().ok()
}

pub fn download_with_progress<F: FnMut(u64, u64)>(
    url: &str,
    dest: &Path,
    mut progress: F,
) -> Result<(), String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(DOWNLOAD_TIMEOUT_SECS))
        .build()
        .map_err(|error| error.without_url().to_string())?;
    let mut response = client
        .get(url)
        .header("User-Agent", "Mimic-Updater")
        .send()
        .map_err(|error| error.without_url().to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    let total = response.content_length().unwrap_or(0);
    let mut file = File::create(dest).map_err(|error| error.to_string())?;
    let mut done: u64 = 0;
    let mut buffer = vec![0u8; CHUNK_SIZE];
    loop {
        let read = response
            .read(&mut buffer)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])
            .map_err(|error| error.to_string())?;
        done += read as u64;
        progress(done, total);
    }
    Ok(())
}

/// ``git pull --ff-only`` in the repo; ``(ok, message)``.
pub fn perform_source_update() -> (bool, String) {
    match run_git(
        &["pull", "--ff-only"],
        Duration::from_secs(GIT_TIMEOUT_SECS),
    ) {
        None => (
            false,
            "git unavailable, offline or local changes".to_string(),
        ),
        Some(_) => (true, current_version_label()),
    }
}

fn perform_exe_update_inner(
    info: &ReleaseAsset,
    tmp_dir: &Path,
    status_cb: &dyn Fn(&str),
    progress_cb: &dyn Fn(u64, u64),
) -> Result<(bool, String, bool), String> {
    let exe_path = env::current_exe().map_err(|error| error.to_string())?;
    let exe_path_text = exe_path.to_string_lossy().to_string();
    let exe_dir = exe_path
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "could not resolve executable directory".to_string())?;
    let exe_name = exe_path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "Mimic.exe".to_string());

    let zip_path = tmp_dir.join(&info.asset_name);
    status_cb("Downloading update\u{2026}");
    download_with_progress(&info.url, &zip_path, progress_cb)?;

    status_cb("Extracting update\u{2026}");
    let archive_file = File::open(&zip_path).map_err(|error| error.to_string())?;
    let mut archive = zip::ZipArchive::new(archive_file).map_err(|error| error.to_string())?;
    let mut best: Option<(usize, u64)> = None;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|error| error.to_string())?;
        let name = entry.name().to_lowercase();
        if !name.ends_with(".exe") {
            continue;
        }
        let size = entry.size();
        if best.is_none_or(|(_, best_size)| size > best_size) {
            best = Some((index, size));
        }
    }
    let Some((index, _)) = best else {
        return Ok((
            false,
            "no executable found in the update package".to_string(),
            true,
        ));
    };
    let new_exe = tmp_dir.join("Mimic-New.exe");
    {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        let mut out = File::create(&new_exe).map_err(|error| error.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|error| error.to_string())?;
    }
    drop(archive);

    status_cb("Installing update\u{2026}");
    let old_path = PathBuf::from(format!("{}.old", exe_path_text));
    if fs::rename(&exe_path, &old_path).is_err() {
        let fallback = exe_dir.join("Mimic-New.exe");
        if fs::rename(&new_exe, &fallback).is_err() {
            return Ok((false, "could not write the update file".to_string(), true));
        }
        return Ok((
            true,
            format!(
                "Saved as Mimic-New.exe. Replace {} with it and restart.",
                exe_name
            ),
            false,
        ));
    }
    if fs::rename(&new_exe, &exe_path).is_err() {
        let _ = fs::rename(&old_path, &exe_path);
        return Ok((false, "could not install the update".to_string(), true));
    }
    Ok((true, "Update downloaded. Restart Mimic.".to_string(), false))
}

/// Download and swap the frozen executable; ``(ok, message, start_app)``.
pub fn perform_exe_update(
    info: &ReleaseAsset,
    status_cb: &dyn Fn(&str),
    progress_cb: &dyn Fn(u64, u64),
) -> (bool, String, bool) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let tmp_dir = env::temp_dir().join(format!("mimic-update-{}-{}", std::process::id(), nanos));
    if let Err(error) = fs::create_dir_all(&tmp_dir) {
        return (false, error.to_string(), true);
    }
    let result = perform_exe_update_inner(info, &tmp_dir, status_cb, progress_cb);
    let _ = fs::remove_dir_all(&tmp_dir);
    match result {
        Ok(value) => value,
        Err(message) => {
            let text = if message.trim().is_empty() {
                "download failed".to_string()
            } else {
                message
            };
            (false, text, true)
        }
    }
}

fn publish(app: &AppHandle, state: &UpdaterState) {
    {
        let app_state = app.state::<AppState>();
        if let Ok(mut slot) = app_state.updater.lock() {
            *slot = state.clone();
        }
    }
    let _ = app.emit("updater-state", state);
}

fn read_state(app: &AppHandle) -> UpdaterState {
    let app_state = app.state::<AppState>();
    app_state
        .updater
        .lock()
        .map(|slot| slot.clone())
        .unwrap_or_default()
}

fn check_source(app: &AppHandle, state: &mut UpdaterState) {
    let local_sha = git_short_sha();
    if local_sha.is_empty() {
        state.phase = "done".to_string();
        state.status = "Git unavailable. Skipping update check.".to_string();
        publish(app, state);
        return;
    }
    let Some(commit) = fetch_json(&format!("{}/commits/main", REPO_API)) else {
        state.phase = "failed".to_string();
        state.status = "Couldn't check for updates. Starting Mimic.".to_string();
        publish(app, state);
        return;
    };
    if !source_update_available(&commit, &local_sha) {
        state.phase = "done".to_string();
        state.status = "Already up to date.".to_string();
        publish(app, state);
        return;
    }
    let remote_full = commit
        .get("sha")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let remote_sha: String = remote_full
        .chars()
        .take(local_sha.chars().count())
        .collect();
    state.status = format!("Update available: v{}-{}", APP_VERSION, remote_sha);
    state.current_label = format!("v{}-{}", APP_VERSION, local_sha);
    state.latest_label = Some(format!("v{}-{}", APP_VERSION, remote_sha));
    state.can_update = true;
    state.phase = "available".to_string();
    if let Ok(mut slot) = pending_slot().lock() {
        *slot = Some(PendingUpdate::Source);
    }
    publish(app, state);
}

fn check_exe(app: &AppHandle, state: &mut UpdaterState) {
    let Some(release) = fetch_json(&format!("{}/releases/latest", REPO_API)) else {
        state.phase = "failed".to_string();
        state.status = "Couldn't check for updates. Starting Mimic.".to_string();
        publish(app, state);
        return;
    };
    if !exe_update_available(&release, APP_VERSION) {
        state.phase = "done".to_string();
        state.status = "Already up to date.".to_string();
        publish(app, state);
        return;
    }
    let Some(info) = parse_release_assets(&release) else {
        state.phase = "failed".to_string();
        state.status = "No downloadable release found. Starting Mimic.".to_string();
        publish(app, state);
        return;
    };
    state.status = format!("Update available: v{}", info.version);
    state.current_label = format!("v{}", APP_VERSION);
    state.latest_label = Some(format!("v{}", info.version));
    state.can_update = true;
    state.phase = "available".to_string();
    if let Ok(mut slot) = pending_slot().lock() {
        *slot = Some(PendingUpdate::Exe(info));
    }
    publish(app, state);
}

fn run_source_update(app: AppHandle) {
    let mut state = read_state(&app);
    let (ok, message) = perform_source_update();
    state.can_update = false;
    state.progress = None;
    if ok {
        state.phase = "done".to_string();
        state.status = format!("Updated to {}.", message);
        state.current_label = message;
        state.error = None;
    } else {
        state.phase = "failed".to_string();
        state.status = format!("Update failed: {}. Starting Mimic.", message);
        state.error = Some(message);
    }
    publish(&app, &state);
}

fn run_exe_update(app: AppHandle, info: ReleaseAsset) {
    let shared = Arc::new(Mutex::new(read_state(&app)));
    let app_status = app.clone();
    let shared_status = shared.clone();
    let status_cb = move |text: &str| {
        let snapshot = {
            let Ok(mut state) = shared_status.lock() else {
                return;
            };
            state.status = text.to_string();
            state.clone()
        };
        publish(&app_status, &snapshot);
    };
    let app_progress = app.clone();
    let shared_progress = shared.clone();
    let progress_cb = move |done: u64, total: u64| {
        let snapshot = {
            let Ok(mut state) = shared_progress.lock() else {
                return;
            };
            if let Some(percent) = done.saturating_mul(100).checked_div(total) {
                state.status = format!("Downloading update\u{2026} {}%", percent);
                state.progress = Some(percent as f64);
            } else {
                state.status = "Downloading update\u{2026}".to_string();
                state.progress = None;
            }
            state.clone()
        };
        publish(&app_progress, &snapshot);
    };
    let (ok, message, _start_app) = perform_exe_update(&info, &status_cb, &progress_cb);
    let mut state = shared
        .lock()
        .map(|slot| slot.clone())
        .unwrap_or_else(|_| read_state(&app));
    state.can_update = false;
    state.progress = None;
    if ok {
        state.phase = "done".to_string();
        state.status = message;
        state.error = None;
    } else {
        state.phase = "failed".to_string();
        state.status = format!("Update failed: {}. Starting Mimic.", message);
        state.error = Some(message);
    }
    publish(&app, &state);
}

fn run_startup_check(app: &AppHandle) {
    if env::var(SKIP_ENV).ok().as_deref() == Some("1") {
        return;
    }
    if is_frozen() {
        if let Ok(exe) = env::current_exe() {
            let _ = cleanup_old_exe(&exe.to_string_lossy());
        }
    }
    let current_label = current_version_label();
    let mut state = UpdaterState {
        phase: "checking".to_string(),
        status: "Checking for updates\u{2026}".to_string(),
        current_label,
        latest_label: None,
        progress: None,
        can_update: false,
        error: None,
    };
    publish(app, &state);
    if is_frozen() {
        check_exe(app, &mut state);
    } else {
        check_source(app, &mut state);
    }
}

/// Kick off the startup update check on a background thread.
pub fn start_startup_update(app: AppHandle) {
    let _ = thread::Builder::new()
        .name("updater".to_string())
        .spawn(move || run_startup_check(&app));
}

/// Begin the update chosen by the startup check.
pub fn begin_update(app: &AppHandle) -> UpdaterState {
    let pending = pending_slot().lock().ok().and_then(|mut slot| slot.take());
    let Some(pending) = pending else {
        return read_state(app);
    };
    let mut state = read_state(app);
    state.can_update = false;
    state.error = None;
    match pending {
        PendingUpdate::Source => {
            state.phase = "applying".to_string();
            state.status = "Updating\u{2026}".to_string();
            state.progress = None;
            publish(app, &state);
            let app_clone = app.clone();
            let _ = thread::Builder::new()
                .name("updater-apply".to_string())
                .spawn(move || run_source_update(app_clone));
        }
        PendingUpdate::Exe(info) => {
            state.phase = "downloading".to_string();
            state.status = "Downloading update\u{2026}".to_string();
            state.progress = Some(0.0);
            publish(app, &state);
            let app_clone = app.clone();
            let _ = thread::Builder::new()
                .name("updater-apply".to_string())
                .spawn(move || run_exe_update(app_clone, info));
        }
    }
    state
}

/// Dismiss the pending update prompt.
pub fn skip_update(app: &AppHandle) -> UpdaterState {
    if let Ok(mut slot) = pending_slot().lock() {
        *slot = None;
    }
    let mut state = read_state(app);
    state.phase = "idle".to_string();
    state.status = String::new();
    state.can_update = false;
    state.progress = None;
    state.error = None;
    publish(app, &state);
    state
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_versions_and_compares_numerically() {
        assert_eq!(version_parts("v1.10.2rc1"), vec![1, 10, 2]);
        assert_eq!(version_parts("1.2"), vec![1, 2]);
        assert_eq!(version_parts(""), vec![0]);
        assert_eq!(compare_versions("v1.10.0", "v1.9.9"), 1);
        assert_eq!(compare_versions("1.2", "v1.2.0"), 0);
        assert_eq!(compare_versions("v1.2.0", "v1.2.1"), -1);
    }

    #[test]
    fn detects_source_updates_by_short_sha() {
        let commit = json!({"sha": "abcdef1234567890"});
        assert!(!source_update_available(&commit, "abcdef1"));
        assert!(source_update_available(&commit, "1234567"));
        assert!(!source_update_available(&json!({}), "abcdef1"));
        assert!(!source_update_available(&commit, ""));
    }

    #[test]
    fn git_candidates_include_standard_install_paths() {
        let mut candidates = Vec::new();
        push_git_candidates(&mut candidates, Path::new(r"C:\Program Files"));
        assert!(
            candidates
                .iter()
                .any(|path| path.ends_with(Path::new(r"Git\cmd\git.exe")))
        );
        assert!(
            candidates
                .iter()
                .any(|path| path.ends_with(Path::new(r"Git\bin\git.exe")))
        );
    }

    #[test]
    fn picks_windows_zip_asset() {
        let release = json!({
            "tag_name": "v1.10.0",
            "assets": [
                {"name": "Mimic-1.10.0-linux.zip", "browser_download_url": "https://x/linux.zip"},
                {"name": "Mimic-1.10.0-windows.zip", "browser_download_url": "https://x/win.zip"},
                {"name": "Mimic-1.10.0-windows.zip.sha256", "browser_download_url": "https://x/sha"}
            ]
        });
        let info = parse_release_assets(&release).expect("windows asset");
        assert_eq!(info.tag, "v1.10.0");
        assert_eq!(info.version, "1.10.0");
        assert_eq!(info.asset_name, "Mimic-1.10.0-windows.zip");
        assert_eq!(info.url, "https://x/win.zip");
        assert!(parse_release_assets(&json!({"tag_name": "v1", "assets": []})).is_none());
        assert!(parse_release_assets(&json!([])).is_none());
    }

    #[test]
    fn checks_exe_update_availability() {
        let release = json!({"tag_name": "v1.10.0"});
        assert!(exe_update_available(&release, "1.3.0"));
        assert!(!exe_update_available(&release, "1.10.0"));
        assert!(!exe_update_available(&json!({}), "1.3.0"));
    }
}
