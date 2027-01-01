use std::path::PathBuf;

use anyhow::{Context, Result};

use crate::models::ipc::{CleanPreview, CleanResult};
use crate::models::profile::{Macro, iter_image_paths};

pub use crate::paths::{
    abs_path, profile_asset_dir, rel_path, sanitize_filename, slugify, unique_path,
};

fn path_key(path: &std::path::Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

pub fn add_template_image(profile_name: &str, source_path: &str) -> Result<String> {
    let dest_dir = profile_asset_dir(profile_name);
    std::fs::create_dir_all(&dest_dir)
        .with_context(|| format!("create profile asset dir {}", dest_dir.display()))?;
    let bytes = std::fs::read(source_path)
        .with_context(|| format!("read template image {}", source_path))?;
    let target = unique_path(&dest_dir, source_path);
    std::fs::write(&target, bytes)
        .with_context(|| format!("write template image {}", target.display()))?;
    Ok(rel_path(&target))
}

fn unused_image_files(profile_name: &str, macros: &[Macro]) -> Vec<PathBuf> {
    let folder = profile_asset_dir(profile_name);
    if !folder.is_dir() {
        return Vec::new();
    }
    let used: std::collections::HashSet<String> = iter_image_paths(macros)
        .into_iter()
        .map(|path| path_key(&abs_path(&path)))
        .collect();
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return Vec::new();
    };
    let mut unused = Vec::new();
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_file() {
            continue;
        }
        let full = entry.path();
        if !used.contains(&path_key(&full)) {
            unused.push(full);
        }
    }
    unused.sort();
    unused
}

pub fn preview_unused_images(profile_name: &str, macros: &[Macro]) -> Result<CleanPreview> {
    let unused = unused_image_files(profile_name, macros);
    let paths: Vec<String> = unused.iter().map(|path| rel_path(path)).collect();
    Ok(CleanPreview {
        unused_count: paths.len(),
        paths,
    })
}

pub fn clean_unused_images(profile_name: &str, macros: &[Macro]) -> Result<CleanResult> {
    let unused = unused_image_files(profile_name, macros);
    let mut removed = 0usize;
    for path in unused {
        if std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    Ok(CleanResult { removed })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths;

    fn macro_with_template(template: &str) -> Macro {
        let mut macro_def = Macro::default_enabled("m");
        macro_def.trigger.template_path = template.to_string();
        macro_def
    }

    #[test]
    fn add_template_image_copies_with_unique_name() {
        let _env = paths::test_data_dir();
        let source_dir = paths::data_dir().join("incoming");
        std::fs::create_dir_all(&source_dir).expect("mkdir");
        let source = source_dir.join("My Shot!.png");
        std::fs::write(&source, b"IMG").expect("write");
        let source_text = source.to_string_lossy().to_string();

        let first = add_template_image("Game", &source_text).expect("first");
        assert_eq!(first, "data/assets/Game/My_Shot_.png");
        assert_eq!(
            std::fs::read(paths::abs_path(&first)).expect("read"),
            b"IMG"
        );
        let second = add_template_image("Game", &source_text).expect("second");
        assert_eq!(second, "data/assets/Game/My_Shot__1.png");
    }

    #[test]
    fn add_template_image_errors_on_missing_source() {
        let _env = paths::test_data_dir();
        let result = add_template_image("Game", "does-not-exist.png");
        assert!(result.is_err());
    }

    #[test]
    fn preview_and_clean_only_top_level_unused_files() {
        let _env = paths::test_data_dir();
        let dir = paths::profile_asset_dir("Game");
        std::fs::create_dir_all(dir.join("nested")).expect("nested");
        std::fs::write(dir.join("used.png"), b"u").expect("used");
        std::fs::write(dir.join("unused.png"), b"x").expect("unused");
        std::fs::write(dir.join("nested").join("inner.png"), b"i").expect("inner");
        let macros = vec![macro_with_template("data/assets/Game/used.png")];

        let preview = preview_unused_images("Game", &macros).expect("preview");
        assert_eq!(preview.unused_count, 1);
        assert_eq!(
            preview.paths,
            vec!["data/assets/Game/unused.png".to_string()]
        );

        let result = clean_unused_images("Game", &macros).expect("clean");
        assert_eq!(result.removed, 1);
        assert!(dir.join("used.png").exists());
        assert!(!dir.join("unused.png").exists());
        assert!(dir.join("nested").join("inner.png").exists());
    }

    #[test]
    fn absolute_and_case_insensitive_paths_count_as_used() {
        let _env = paths::test_data_dir();
        let dir = paths::profile_asset_dir("Game");
        std::fs::create_dir_all(&dir).expect("dir");
        let full = dir.join("Used.PNG");
        std::fs::write(&full, b"u").expect("write");
        let absolute = full.to_string_lossy().to_string();
        let macros = vec![macro_with_template(&absolute)];
        let preview = preview_unused_images("Game", &macros).expect("preview");
        assert_eq!(preview.unused_count, 0);
    }

    #[test]
    fn missing_asset_folder_returns_empty() {
        let _env = paths::test_data_dir();
        let preview = preview_unused_images("Missing", &[]).expect("preview");
        assert_eq!(preview.unused_count, 0);
        let result = clean_unused_images("Missing", &[]).expect("clean");
        assert_eq!(result.removed, 0);
    }
}
