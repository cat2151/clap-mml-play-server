//! パッチファイル（.fxp）とプラグイン state の入出力。
//!
//! レンダリングループ本体（`render.rs`）から、ファイル形式の知識と
//! CLAP state extension の扱いを切り離している。

use anyhow::Result;
use clack_extensions::state::PluginState;
use clack_host::prelude::*;

use crate::h2p::{TYRELLN6_PLUGIN_ID, ZEBRALETTE3_PLUGIN_ID};
use crate::host::MidiRenderHost;
use crate::six_sines::SIX_SINES_PLUGIN_ID;
use cmrt_server_config::JC303_PLUGIN_ID;

/// 自分の形式の音色しか読まないプラグインと、その音色の拡張子。
///
/// どれも固有形式以外の state を受け取る契約を持たない。生のバイト列が state load へ届いたときの
/// 挙動はプラグインごとに違う（Vaporizer2 はプロセスごと落ちた）ので、送る前に拒む。
const OWN_FORMAT_ONLY_PLUGINS: [(&str, &str); 7] = [
    (cmrt_server_config::APRICOT_PLUGIN_ID, ".synthpatch"),
    (cmrt_server_config::ALTITUDE_PLUGIN_ID, ".synthpatch"),
    (cmrt_server_config::NINER_PLUGIN_ID, ".niner"),
    (SIX_SINES_PLUGIN_ID, ".sxsnp"),
    (TYRELLN6_PLUGIN_ID, ".h2p"),
    (ZEBRALETTE3_PLUGIN_ID, ".h2p"),
    (JC303_PLUGIN_ID, ".json"),
];

/// `.fxp` のような汎用 state file を、そのプラグインへ流してよいか。
pub(super) fn ensure_accepts_generic_state_file(plugin_id: &str, patch_path: &str) -> Result<()> {
    match OWN_FORMAT_ONLY_PLUGINS
        .iter()
        .find(|(id, _)| *id == plugin_id)
    {
        None => Ok(()),
        Some((id, extension)) => {
            anyhow::bail!("plugin_id = '{id}' は '{extension}' の音色しか読めない: '{patch_path}'")
        }
    }
}

/// Surge FXP は公開の検査付き変換を共用し、他の既存 state 経路は維持する。
pub(super) fn load_patch(
    plugin_instance: &mut PluginInstance<MidiRenderHost>,
    plugin_id: &str,
    patch_path: &str,
) -> Result<()> {
    if plugin_id == cmrt_server_config::OBXF_PLUGIN_ID {
        return super::obxf_patch::load_obxf_preset(plugin_instance, patch_path);
    }
    let path = std::path::Path::new(patch_path);
    if plugin_id == crate::SURGE_XT_PLUGIN_ID && crate::patch_state_prepare::is_fxp(path) {
        let absolute = crate::lexical_absolute(path)?;
        let state = crate::prepare_clap_patch_state(plugin_id, &absolute)?;
        return load_plugin_state(plugin_instance, &state)
            .map_err(|e| anyhow::anyhow!("パッチのロードに失敗 ({}): {}", patch_path, e));
    }
    let raw = std::fs::read(patch_path)
        .map_err(|e| anyhow::anyhow!("パッチファイルを読めない '{}': {}", patch_path, e))?;

    // FXP ヘッダを検出して chunk data だけを切り出す
    //
    // Surge XT の .fxp は標準FXPと異なる独自レイアウト:
    //   offset  0- 3: 'CcnK'
    //   offset  4- 7: byteSize (big-endian, Surgeは0埋め)
    //   offset  8-11: 'FPCh'
    //   offset 12-27: version / fxID('cjs3') / fxVersion / numPrograms
    //   offset 28-55: プリセット名等 (28バイト, 独自フィールド)
    //   offset 56-59: chunkSize (big-endian)
    //   offset 60+  : chunk data ('sub3' + xml + wavetables)
    let chunk_data: &[u8] = if raw.len() >= 60 && &raw[0..4] == b"CcnK" && &raw[8..12] == b"FPCh" {
        // 'sub3' が offset 60 にあることを確認
        if &raw[60..64] == b"sub3" {
            let chunk_size = u32::from_be_bytes([raw[56], raw[57], raw[58], raw[59]]) as usize;
            let end = (60 + chunk_size).min(raw.len());
            &raw[60..end]
        } else {
            // 念のため 'sub3' をスキャンして見つける
            let pos = raw.windows(4).position(|w| w == b"sub3").unwrap_or(0);
            &raw[pos..]
        }
    } else {
        // FXP ヘッダなし: そのまま渡す（'sub3' 形式か XML か）
        &raw[..]
    };

    load_plugin_state(plugin_instance, chunk_data)
        .map_err(|e| anyhow::anyhow!("パッチのロードに失敗 ({}): {}", patch_path, e))
}

fn plugin_state_extension(
    plugin_instance: &mut PluginInstance<MidiRenderHost>,
) -> Result<PluginState> {
    plugin_instance
        .plugin_handle()
        .get_extension::<PluginState>()
        .ok_or_else(|| anyhow::anyhow!("プラグインが state extension をサポートしていない"))
}

/// 現在のプラグイン state をバイト列としてスナップショットする。
pub(crate) fn save_plugin_state(
    plugin_instance: &mut PluginInstance<MidiRenderHost>,
) -> Result<Vec<u8>> {
    let state_ext = plugin_state_extension(plugin_instance)?;
    let mut bytes = Vec::new();
    let handle = plugin_instance.plugin_handle();
    state_ext
        .save(&handle, &mut bytes)
        .map_err(|_| anyhow::anyhow!("プラグイン state の保存に失敗"))?;
    Ok(bytes)
}

/// バイト列の state をプラグインへ流し込む。
pub(crate) fn load_plugin_state(
    plugin_instance: &mut PluginInstance<MidiRenderHost>,
    state: &[u8],
) -> Result<()> {
    let state_ext = plugin_state_extension(plugin_instance)?;
    let mut cursor = std::io::Cursor::new(state);
    let handle = plugin_instance.plugin_handle();
    state_ext
        .load(&handle, &mut cursor)
        .map_err(|_| anyhow::anyhow!("プラグイン state のロードに失敗"))?;
    Ok(())
}

#[cfg(test)]
mod tests;
