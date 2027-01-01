pub use crate::paths::{
    abs_path, profile_asset_dir, rel_path, sanitize_filename, slugify, unique_path,
};

pub fn add_template_image(_profile_name: &str, _source_path: &str) -> anyhow::Result<String> {
    anyhow::bail!("add_template_image is implemented by the storage track")
}
