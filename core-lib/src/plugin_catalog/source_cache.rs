//! `cmrt build-patch-catalog-cache` が保存した、server起動用catalog source cacheのreader。

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

use cmrt_server_config::PatchCatalogResolution;

use crate::path_identity::{path_key, same_path};

const FORMAT_VERSION: u32 = 1;
const CACHE_RELATIVE_PATH: &str = "patch-catalog/cache/sources.json";

#[derive(Deserialize)]
struct SourceCache {
    format_version: u32,
    plugins: Vec<CachedSource>,
}

#[derive(Deserialize)]
struct CachedSource {
    plugin_path: String,
    plugin_id: Option<String>,
    dirs: Vec<String>,
    #[serde(default)]
    source_notices: Vec<String>,
}

/// cache の notices と、`current`（レジストリから引いた現在の root）の root・基点を合わせて返す。
/// cache の root が `current` と違えば使わない。
pub(super) fn load_sforzando(
    plugin_path: &str,
    current: &PatchCatalogResolution,
) -> Result<PatchCatalogResolution> {
    let path = cache_file_path().context("catalog source cacheの保存先を取得できません")?;
    load_sforzando_from(&path, plugin_path, current).with_context(|| {
        "catalog source cacheを利用できません（`cmrt build-patch-catalog-cache` を実行してください）"
    })
}

fn cache_file_path() -> Option<PathBuf> {
    cmrt_server_config::config_app_dir().map(|dir| dir.join(CACHE_RELATIVE_PATH))
}

fn load_sforzando_from(
    path: &Path,
    plugin_path: &str,
    current: &PatchCatalogResolution,
) -> Result<PatchCatalogResolution> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("catalog source cacheを読めません: {}", path.display()))?;
    let cache: SourceCache = serde_json::from_slice(&bytes)
        .with_context(|| format!("catalog source cacheが不正です: {}", path.display()))?;
    if cache.format_version != FORMAT_VERSION {
        anyhow::bail!(
            "catalog source cacheのformat versionが非対応です: expected={}, actual={}",
            FORMAT_VERSION,
            cache.format_version
        );
    }
    let source = cache
        .plugins
        .into_iter()
        .find(|source| {
            source.plugin_id.as_deref() == Some(cmrt_server_config::SFORZANDO_PLUGIN_ID)
                && same_path(&source.plugin_path, plugin_path)
        })
        .context("catalog source cacheに現在のSforzandoがありません")?;
    if !same_dirs(&source.dirs, &current.dirs) {
        anyhow::bail!(
            "catalog source cacheが現在のSforzando rootと一致しません（`cmrt build-patch-catalog-cache` を実行してください）"
        );
    }
    let source_error = source
        .dirs
        .is_empty()
        .then(|| "ARIA program sourceのrootを1件も解決できない".to_string());
    Ok(PatchCatalogResolution {
        base: current.base.clone(),
        dirs: source.dirs,
        source_error,
        notices: source.source_notices,
        ..PatchCatalogResolution::default()
    })
}

fn same_dirs(left: &[String], right: &[String]) -> bool {
    let mut left = left.iter().map(|path| path_key(path)).collect::<Vec<_>>();
    let mut right = right.iter().map(|path| path_key(path)).collect::<Vec<_>>();
    left.sort();
    right.sort();
    left == right
}

#[cfg(test)]
mod tests;
