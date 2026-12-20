//! nakst 製の音源（Apricot・Altitude）の音色切替。持ち主を確かめ、[`crate::nakst`] に読ませる。
use std::path::Path;

use anyhow::{ensure, Context, Result};
use clack_host::prelude::PluginInstance;
use plugin_presets::nakst::{nakst_synth_of, NakstSynth};

use crate::host::MidiRenderHost;

/// `.synthpatch` のタグが plugin と合うか。Apricot と Altitude は互いの音色を区別せず読む。
fn ensure_synthpatch_owner(plugin_id: &str, tag: &str) -> Result<&'static NakstSynth> {
    let synth = nakst_synth_of(Some(plugin_id), "")
        .with_context(|| format!(".synthpatch は nakst 製の音源用（現在 {plugin_id}）"))?;
    ensure!(
        tag == synth.patch_tag,
        ".synthpatch のタグ ':{tag}' は plugin '{plugin_id}' 用ではない（期待値 ':{}'）",
        synth.patch_tag
    );
    Ok(synth)
}

pub(super) fn load_synthpatch(
    instance: &mut PluginInstance<MidiRenderHost>,
    plugin_id: &str,
    patch: &str,
    tag: &str,
) -> Result<()> {
    let product = ensure_synthpatch_owner(plugin_id, tag)?.product;
    // SAFETY: 生存中の instance の pointer で、clack の instance は main thread にだけ置ける。
    unsafe {
        crate::nakst::load_synthpatch(instance.plugin_handle().as_raw_ptr(), Path::new(patch))
    }
    .with_context(|| format!("{product} の音色を読めない"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugin_presets::nakst::{ALTITUDE_PATCH_TAG, ALTITUDE_PLUGIN_ID, APRICOT_PLUGIN_ID};

    #[test]
    fn apricot_and_altitude_cannot_receive_each_others_synthpatch() {
        assert!(ensure_synthpatch_owner(APRICOT_PLUGIN_ID, "").is_ok());
        assert!(ensure_synthpatch_owner(ALTITUDE_PLUGIN_ID, ALTITUDE_PATCH_TAG).is_ok());
        assert!(ensure_synthpatch_owner(APRICOT_PLUGIN_ID, ALTITUDE_PATCH_TAG).is_err());
        assert!(ensure_synthpatch_owner(ALTITUDE_PLUGIN_ID, "").is_err());
        assert!(ensure_synthpatch_owner("org.surge-synth-team.surge-xt", "").is_err());
    }
}
