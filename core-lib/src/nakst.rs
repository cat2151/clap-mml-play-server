//! nakst 製の音源（Apricot・Altitude）の `.synthpatch` を、生存中の instance へ直接読ませる。
//! 内蔵 factory は PLUGIN location、user file は FILE location で指す。
use std::ffi::CString;
use std::path::Path;

use anyhow::{ensure, Context, Result};
use clap_sys::ext::preset_load::{
    clap_plugin_preset_load, CLAP_EXT_PRESET_LOAD, CLAP_EXT_PRESET_LOAD_COMPAT,
};
use clap_sys::factory::preset_discovery::{
    CLAP_PRESET_DISCOVERY_LOCATION_FILE, CLAP_PRESET_DISCOVERY_LOCATION_PLUGIN,
};
use clap_sys::plugin::clap_plugin;
use plugin_presets::nakst::factory_patch;

/// `patch` の在りか。factory は bundle 以下の仮想パスで渡される。
enum Location {
    Factory { key: CString },
    File { path: CString },
}

fn locate(patch: &Path) -> Result<Location> {
    ensure!(
        patch
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("synthpatch")),
        ".synthpatch ではない: {}",
        patch.display()
    );
    if let Some((bundle, key)) = factory_patch(patch) {
        ensure!(bundle.is_file(), "bundle が無い: {}", bundle.display());
        return Ok(Location::Factory {
            key: CString::new(key)?,
        });
    }
    ensure!(patch.is_file(), "user 音色が無い: {}", patch.display());
    let path = patch
        .to_str()
        .with_context(|| format!("path を UTF-8 に変換できない: {}", patch.display()))?;
    Ok(Location::File {
        path: CString::new(path)?,
    })
}

/// [`load_synthpatch`] が見つけられない `patch` を、instance なしで断る。
pub fn check_synthpatch(patch: &Path) -> Result<()> {
    locate(patch).map(|_| ())
}

/// `patch` を instance `plugin` へ読ませる。返った時点で音色は替わっている。
///
/// Apricot と Altitude は互いの音色を区別せず読むので、持ち主の確認は呼び出し側が行う。
///
/// # Safety
/// `plugin` は生存中の CLAP plugin instance で、呼び出しは CLAP の main thread から行う。
pub unsafe fn load_synthpatch(plugin: *const clap_plugin, patch: &Path) -> Result<()> {
    let location = locate(patch)?;
    let (kind, path, key) = match &location {
        Location::Factory { key } => (
            CLAP_PRESET_DISCOVERY_LOCATION_PLUGIN,
            std::ptr::null(),
            key.as_ptr(),
        ),
        Location::File { path } => (
            CLAP_PRESET_DISCOVERY_LOCATION_FILE,
            path.as_ptr(),
            std::ptr::null(),
        ),
    };
    let get_extension = unsafe { (*plugin).get_extension }.context("get_extension が無い")?;
    let loader = [CLAP_EXT_PRESET_LOAD, CLAP_EXT_PRESET_LOAD_COMPAT]
        .into_iter()
        .find_map(|id| unsafe {
            get_extension(plugin, id.as_ptr())
                .cast::<clap_plugin_preset_load>()
                .as_ref()
        })
        .context("preset-load が無い")?;
    let from_location = loader.from_location.context("from_location が無い")?;
    ensure!(
        unsafe { from_location(plugin, kind, path, key) },
        "音色を読めない: {}",
        patch.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests;
