//! JC303 の音色切替（`.json` の値を init state へ書き込んで CLAP state として流し込む）。
//!
//! 組み立ては [`crate::jc303_preset::jc303_state_blob`]。ここは choice の名前を番号へ直す問い合わせと、
//! 組んだ state のロードだけを持つ。

use anyhow::{Context, Result};
use clack_extensions::params::PluginParams;
use clack_host::prelude::{ClapId, PluginInstance};

use super::patch_state::load_plugin_state;
use super::RealtimeRenderer;
use crate::host::MidiRenderHost;
use crate::jc303_preset::{self, jc303_state_blob};
use cmrt_server_config::JC303_PLUGIN_ID;

impl RealtimeRenderer {
    /// `.json` の音色を選ぶ。載っているプラグインが JC303 でなければ送らずにエラーにする。
    pub(super) fn load_jc303_patch(&mut self, patch_path: &str) -> Result<()> {
        let init_state = self
            .init_state
            .take()
            .context("初期 state が未取得のため JC303 の音色を組めない")?;
        let plugin_id = self.plugin_id.clone();
        let result = load_jc303_state(
            self.plugin_instance_mut(),
            &plugin_id,
            &init_state,
            patch_path,
        );
        self.init_state = Some(init_state);
        result
    }
}

/// `.json` を読み、`init_state` を雛形に組んだ state を流し込む。`activate()` 前にも呼べるよう
/// 自由関数にしてある。
pub(super) fn load_jc303_state(
    plugin_instance: &mut PluginInstance<MidiRenderHost>,
    plugin_id: &str,
    init_state: &[u8],
    patch_path: &str,
) -> Result<()> {
    ensure_jc303_capable(plugin_id)?;
    let json = std::fs::read_to_string(patch_path)
        .with_context(|| format!("JC303 の音色ファイルを読めない '{patch_path}'"))?;
    let state = jc303_state_blob(init_state, &json, |id, name| {
        choice_index(plugin_instance, id, name)
    })
    .with_context(|| format!("JC303 の音色を組めない '{patch_path}'"))?;
    load_plugin_state(plugin_instance, &state)
        .with_context(|| format!("JC303 の音色のロードに失敗 '{patch_path}'"))
}

/// parameter `id` の選択肢のうち、`name` が何番目か。
fn choice_index(
    plugin_instance: &mut PluginInstance<MidiRenderHost>,
    id: &str,
    name: &str,
) -> Result<usize> {
    let handle = plugin_instance.plugin_handle();
    let params = handle
        .get_extension::<PluginParams>()
        .context("JC303 が clap.params を持たない")?;
    jc303_preset::choice_index(id, name, |param_id, value| {
        let mut buffer = [0u8; 256];
        let text = params
            .value_to_text(&handle, ClapId::new(param_id), value, &mut buffer)
            .map_err(|_| anyhow::anyhow!("value_to_text に失敗"))?;
        Ok(String::from_utf8_lossy(text).into_owned())
    })
}

/// `.json` を受け付けられるプラグインが載っているか。
pub(super) fn ensure_jc303_capable(plugin_id: &str) -> Result<()> {
    if plugin_id == JC303_PLUGIN_ID {
        return Ok(());
    }
    anyhow::bail!(
        "'.json' の音色は plugin_id = '{JC303_PLUGIN_ID}' でしか読めない（いま載っているのは '{plugin_id}'）"
    )
}
