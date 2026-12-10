//! Niner の factory 音色を、本体から組んだ state として載せる（[`plugin_presets::niner`]）。
//!
//! state の load だけで次の Note-On から新しい音色で鳴るので、反映のための空回しは要らない。
use std::path::Path;

use anyhow::{ensure, Context, Result};
use clack_host::prelude::PluginInstance;
use cmrt_server_config::NINER_PLUGIN_ID;

use super::patch_state::load_plugin_state;
use crate::host::MidiRenderHost;

pub(super) fn load_niner_preset(
    instance: &mut PluginInstance<MidiRenderHost>,
    plugin_id: &str,
    patch: &str,
) -> Result<()> {
    ensure!(
        plugin_id == NINER_PLUGIN_ID,
        "'.{}' の音色は plugin_id = '{NINER_PLUGIN_ID}' でしか読めない（いま載っているのは '{plugin_id}'）",
        plugin_presets::niner::NINER_PRESET_EXTENSION
    );
    let state = plugin_presets::niner::factory_state_blob(Path::new(patch))?;
    load_plugin_state(instance, &state)
        .with_context(|| format!("Niner の音色のロードに失敗 '{patch}'"))
}
