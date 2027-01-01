use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

pub fn base_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("MIMIC_DATA_DIR") {
        if !override_dir.trim().is_empty() {
            let data = PathBuf::from(override_dir);
            return data.parent().map(Path::to_path_buf).unwrap_or(data);
        }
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
    if let Ok(override_dir) = std::env::var("MIMIC_DATA_DIR") {
        if !override_dir.trim().is_empty() {
            return PathBuf::from(override_dir);
        }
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
    match path.strip_prefix(&base) {
        Ok(relative) => relative.to_string_lossy().replace('\\', "/"),
        Err(_) => path.to_string_lossy().replace('\\', "/"),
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
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(filename);
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("image");
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    for index in 1..10_000 {
        let name = if ext.is_empty() {
            format!("{}_{}", stem, index)
        } else {
            format!("{}_{}.{}", stem, index, ext)
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(filename)
}

pub fn profile_asset_dir(profile_name: &str) -> PathBuf {
    assets_dir().join(slugify(profile_name))
}
