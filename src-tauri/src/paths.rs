use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

fn env_data_dir() -> Option<PathBuf> {
    let raw = std::env::var_os("MIMIC_DATA_DIR")?;
    if raw.to_string_lossy().trim().is_empty() {
        return None;
    }
    Some(absolute_path(Path::new(&raw)))
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    let mut normal_depth = 0usize;
    let is_absolute = path.is_absolute();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if normal_depth > 0 {
                    out.pop();
                    normal_depth -= 1;
                } else if !is_absolute {
                    out.push("..");
                }
            }
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir => out.push(Component::RootDir.as_os_str()),
            Component::Normal(part) => {
                out.push(part);
                normal_depth += 1;
            }
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

fn absolute_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return normalize_path(path);
    }
    match std::env::current_dir() {
        Ok(cwd) => normalize_path(&cwd.join(path)),
        Err(_) => normalize_path(path),
    }
}

fn strip_prefix_case_insensitive(path: &Path, base: &Path) -> Option<PathBuf> {
    let path_components: Vec<Component<'_>> = path.components().collect();
    let base_components: Vec<Component<'_>> = base.components().collect();
    if path_components.len() < base_components.len() {
        return None;
    }
    for (left, right) in path_components.iter().zip(base_components.iter()) {
        let left_text = left.as_os_str().to_string_lossy().to_lowercase();
        let right_text = right.as_os_str().to_string_lossy().to_lowercase();
        if left_text != right_text {
            return None;
        }
    }
    let mut remainder = PathBuf::new();
    for component in &path_components[base_components.len()..] {
        remainder.push(component.as_os_str());
    }
    Some(remainder)
}

pub fn base_dir() -> PathBuf {
    if let Some(data) = env_data_dir() {
        return data
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
    }
    if cfg!(debug_assertions) {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        return manifest_dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or(manifest_dir);
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn data_dir() -> PathBuf {
    if let Some(data) = env_data_dir() {
        return data;
    }
    base_dir().join("data")
}

pub fn profiles_file() -> PathBuf {
    data_dir().join("profiles.json")
}

pub fn recovery_file() -> PathBuf {
    data_dir().join("recovery.json")
}

pub fn settings_file() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn stats_file() -> PathBuf {
    data_dir().join("stats.json")
}

pub fn assets_dir() -> PathBuf {
    data_dir().join("assets")
}

pub fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

pub fn legacy_macros_file() -> PathBuf {
    base_dir().join("macros.json")
}

pub fn ensure_data_dirs() -> Result<()> {
    std::fs::create_dir_all(data_dir()).with_context(|| "create data directory")?;
    std::fs::create_dir_all(assets_dir()).with_context(|| "create assets directory")?;
    std::fs::create_dir_all(logs_dir()).with_context(|| "create logs directory")?;
    Ok(())
}

pub fn atomic_write_json<T: Serialize + ?Sized>(path: &Path, data: &T) -> Result<()> {
    let directory = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(directory)
        .with_context(|| format!("create directory {}", directory.display()))?;
    let json = serde_json::to_string_pretty(data).context("serialize JSON")?;
    let mut tmp_name = path.as_os_str().to_os_string();
    tmp_name.push(".tmp");
    let tmp_path = PathBuf::from(tmp_name);
    std::fs::write(&tmp_path, json.as_bytes())
        .with_context(|| format!("write {}", tmp_path.display()))?;
    if let Err(error) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(error).with_context(|| format!("replace {}", path.display()));
    }
    Ok(())
}

pub fn abs_path(path: &str) -> PathBuf {
    if path.is_empty() {
        return PathBuf::new();
    }
    let candidate = PathBuf::from(path);
    if candidate.is_absolute() {
        candidate
    } else {
        base_dir().join(candidate)
    }
}

pub fn rel_path(path: &Path) -> String {
    let base = base_dir();
    let absolute = absolute_path(path);
    let base_absolute = absolute_path(&base);
    match strip_prefix_case_insensitive(&absolute, &base_absolute) {
        Some(relative) => relative.to_string_lossy().replace('\\', "/"),
        None => absolute.to_string_lossy().replace('\\', "/"),
    }
}

pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut last_underscore = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' || ch == '-' {
            out.push(ch);
            last_underscore = false;
        } else if !last_underscore {
            out.push('_');
            last_underscore = true;
        }
    }
    let trimmed = out.trim_matches(|c| c == '.' || c == '_');
    if trimmed.is_empty() {
        "profile".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn sanitize_filename(name: &str) -> String {
    if name.is_empty() || name.ends_with('/') || name.ends_with('\\') {
        return "image.png".to_string();
    }
    let base = Path::new(name)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("image.png");
    let mut out = String::new();
    let mut last_underscore = false;
    for ch in base.chars() {
        if ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' || ch == '-' {
            out.push(ch);
            last_underscore = false;
        } else if !last_underscore {
            out.push('_');
            last_underscore = true;
        }
    }
    let trimmed = out.trim_matches(|c| c == '.' || c == '_');
    if trimmed.is_empty() {
        "image.png".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn unique_path(dir: &Path, filename: &str) -> PathBuf {
    let filename = sanitize_filename(filename);
    let candidate = dir.join(&filename);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(&filename);
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("image");
    let ext = path.extension().and_then(|value| value.to_str());
    let mut index: u64 = 1;
    loop {
        let name = match ext {
            Some(ext) if !ext.is_empty() => format!("{}_{}.{}", stem, index, ext),
            _ => format!("{}_{}", stem, index),
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
        index = index.saturating_add(1);
    }
}

pub fn profile_asset_dir(profile_name: &str) -> PathBuf {
    assets_dir().join(slugify(profile_name))
}

#[cfg(test)]
pub(crate) static TEST_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
pub(crate) struct TestDataDir {
    _lock: std::sync::MutexGuard<'static, ()>,
    previous: Option<std::ffi::OsString>,
    root: PathBuf,
}

#[cfg(test)]
impl Drop for TestDataDir {
    fn drop(&mut self) {
        // SAFETY: tests serialize environment access through TEST_ENV_LOCK.
        unsafe {
            match &self.previous {
                Some(value) => std::env::set_var("MIMIC_DATA_DIR", value),
                None => std::env::remove_var("MIMIC_DATA_DIR"),
            }
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[cfg(test)]
pub(crate) fn test_data_dir() -> TestDataDir {
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let lock = TEST_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let previous = std::env::var_os("MIMIC_DATA_DIR");
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "mimic-storage-test-{}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst),
        nanos
    ));
    let data = root.join("data");
    let _ = std::fs::create_dir_all(&data);
    // SAFETY: tests serialize environment access through TEST_ENV_LOCK.
    unsafe {
        std::env::set_var("MIMIC_DATA_DIR", &data);
    }
    TestDataDir {
        _lock: lock,
        previous,
        root,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abs_rel_round_trip() {
        let _env = test_data_dir();
        let target = data_dir().join("assets").join("img.png");
        std::fs::create_dir_all(target.parent().expect("parent")).expect("mkdir");
        std::fs::write(&target, b"x").expect("write");

        let relative = rel_path(&target);
        assert!(!Path::new(&relative).is_absolute());
        assert!(relative.starts_with("data/"));
        assert_eq!(abs_path(&relative), target);
    }

    #[test]
    fn abs_path_passes_through_absolute_and_empty() {
        let _env = test_data_dir();
        let absolute = base_dir().join("elsewhere.png");
        assert_eq!(abs_path(&absolute.to_string_lossy()), absolute);
        assert_eq!(abs_path(""), PathBuf::new());
    }

    #[test]
    fn slugify_matches_expected_output() {
        let _env = test_data_dir();
        assert_eq!(slugify("My Game!"), "My_Game");
        assert_eq!(slugify("  "), "profile");
        assert_eq!(slugify("clean-name_1"), "clean-name_1");
    }

    #[test]
    fn sanitize_filename_strips_directories() {
        let _env = test_data_dir();
        assert_eq!(sanitize_filename("..\\evil/img.png"), "img.png");
        assert_eq!(sanitize_filename(""), "image.png");
        assert_eq!(sanitize_filename("dir/"), "image.png");
    }

    #[test]
    fn unique_path_avoids_collisions() {
        let _env = test_data_dir();
        let dir = data_dir().join("unique-test");
        std::fs::create_dir_all(&dir).expect("mkdir");
        let first = unique_path(&dir, "shot.png");
        assert_eq!(first, dir.join("shot.png"));
        std::fs::write(&first, b"x").expect("write");
        let second = unique_path(&dir, "shot.png");
        assert_eq!(second, dir.join("shot_1.png"));
        std::fs::write(&second, b"x").expect("write");
        let third = unique_path(&dir, "shot.png");
        assert_eq!(third, dir.join("shot_2.png"));
    }

    #[test]
    fn unique_path_sanitizes_filename() {
        let _env = test_data_dir();
        let dir = data_dir().join("unique-sanitize");
        std::fs::create_dir_all(&dir).expect("mkdir");
        let first = unique_path(&dir, "..\\evil/My Shot!.png");
        assert_eq!(first, dir.join("My_Shot_.png"));
    }

    #[test]
    fn atomic_write_json_round_trip() {
        let _env = test_data_dir();
        let target = data_dir().join("out.json");
        let payload = serde_json::json!({"a": 1, "b": ["x", "y"]});
        atomic_write_json(&target, &payload).expect("write");
        let expected = serde_json::to_string_pretty(&payload).expect("pretty");
        assert_eq!(std::fs::read_to_string(&target).expect("read"), expected);
        assert!(!target.with_extension("json.tmp").exists());
        let mut tmp_name = target.as_os_str().to_os_string();
        tmp_name.push(".tmp");
        assert!(!PathBuf::from(tmp_name).exists());
    }
}
