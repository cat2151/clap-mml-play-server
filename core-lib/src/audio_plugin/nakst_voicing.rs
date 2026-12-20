//! nakst 製の音源（Apricot・Altitude）の音色の mono / poly。
//!
//! factory 音色は本体に内蔵され、読むには instance が要る。instance を作るのは音色の切替より
//! 2 桁遅いので、1 つの instance で全音色を読み、プロセスにつき 1 回で済ませる。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{Context, Result};
use plugin_presets::nakst::{nakst_synth_of, AltitudeState, ApricotState, NakstSynth, APRICOT};

use super::voicing::voicing_of;
use crate::render::save_plugin_state;
use crate::{
    load_entry, select_descriptor, CoreConfig, PatchVoicing, RealtimeRenderer,
    ALTITUDE_STATE_VERSION, APRICOT_STATE_VERSION,
};

enum Voicings {
    Read(HashMap<PathBuf, PatchVoicing>),
    /// 確かめていない版の state は読まない。判定手段の無い plugin と同じく poly とみなす。
    UnverifiedVersion,
}

pub(super) fn read(plugin_id: Option<&str>, plugin_path: &str, patch: &Path) -> PatchVoicing {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Voicings>>>> = OnceLock::new();
    let Some(synth) = nakst_synth_of(plugin_id, plugin_path) else {
        return PatchVoicing::Unknown;
    };
    let voicings = CACHE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .entry(plugin_path.to_owned())
        .or_insert_with(|| {
            Arc::new(read_all(synth, plugin_path).unwrap_or_else(|error| {
                crate::logging::emit_diagnostic(format!(
                    "{} の mono / poly を読めない: {error:#}",
                    synth.product
                ));
                Voicings::Read(HashMap::new())
            }))
        })
        .clone();
    match &*voicings {
        Voicings::Read(read) => read.get(patch).copied().unwrap_or(PatchVoicing::Unknown),
        Voicings::UnverifiedVersion => PatchVoicing::Poly,
    }
}

fn read_all(synth: &NakstSynth, plugin_path: &str) -> Result<Voicings> {
    let verified = if *synth == APRICOT {
        APRICOT_STATE_VERSION
    } else {
        ALTITUDE_STATE_VERSION
    };
    let entry = load_entry(plugin_path)?;
    if select_descriptor(&entry, Some(synth.plugin_id))?.version != verified {
        return Ok(Voicings::UnverifiedVersion);
    }
    let patches =
        cmrt_server_config::resolve_patch_catalog(Some(synth.plugin_id), plugin_path, None)
            .resolved_patches
            .with_context(|| format!("{} の音色を列挙できない", synth.product))?;
    let config = CoreConfig {
        plugin_id: Some(synth.plugin_id.into()),
        patch_path: None,
        sample_rate: 48_000.0,
        buffer_size: 256,
        ..Default::default()
    };
    let mut renderer = RealtimeRenderer::new(&config, &entry)?;
    Ok(Voicings::Read(
        patches
            .into_iter()
            .map(|patch| {
                let voicing =
                    is_mono(&mut renderer, synth, &patch).map_or(PatchVoicing::Unknown, voicing_of);
                (patch, voicing)
            })
            .collect(),
    ))
}

fn is_mono(renderer: &mut RealtimeRenderer, synth: &NakstSynth, patch: &Path) -> Result<bool> {
    let path = patch.to_str().context("音色の path が UTF-8 でない")?;
    renderer.set_patch(Some(&format!("{path}:{}", synth.patch_tag)))?;
    let state = save_plugin_state(renderer.plugin_instance_mut())?;
    if *synth == APRICOT {
        ApricotState::parse(&state).map(|state| state.is_mono())
    } else {
        AltitudeState::parse(&state).map(|state| state.is_mono())
    }
}
