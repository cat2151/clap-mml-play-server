//! mono / poly を、plugin ごとにどこから決めるか。

use std::path::Path;

use anyhow::{Context, Result};
use cmrt_server_config::{patch_form_of, u_he_product_of, PatchForm};

use super::{is_surge, nakst_voicing, AudioPluginInfo, PatchVoicingHint, PluginVoicingSource};
use crate::{read_vvp_header, six_sines::read_six_sines_voicing, H2pPatch, PatchVoicing};

pub fn plugin_voicing_source(plugin_id: Option<&str>, plugin_path: &str) -> PluginVoicingSource {
    if is_surge(plugin_id, plugin_path) {
        PluginVoicingSource::ExternalLookup
    } else if Reader::of(plugin_id, plugin_path).is_some() {
        PluginVoicingSource::CatalogMetadata
    } else {
        PluginVoicingSource::AssumePoly
    }
}

/// 音色から mono / poly を読む処理。
enum Reader {
    Vvp,
    SixSines,
    H2p(&'static str),
    Nakst,
    Obxf,
    /// 音色に設定が無く、いつも 1 音しか鳴らない。
    AlwaysMono,
}

impl Reader {
    fn of(plugin_id: Option<&str>, plugin_path: &str) -> Option<Self> {
        if plugin_presets::obxf::is_obxf(plugin_id, plugin_path) {
            return Some(Self::Obxf);
        }
        match patch_form_of(plugin_id, plugin_path) {
            PatchForm::Vvp => Some(Self::Vvp),
            PatchForm::SixSines => Some(Self::SixSines),
            PatchForm::H2p => {
                u_he_product_of(plugin_id, plugin_path).map(|known| Self::H2p(known.product))
            }
            PatchForm::SynthPatch => Some(Self::Nakst),
            PatchForm::Jc303Preset => Some(Self::AlwaysMono),
            _ => None,
        }
    }

    fn read(&self, plugin: &AudioPluginInfo, path: &Path) -> PatchVoicing {
        let is_mono = match self {
            Self::AlwaysMono => return PatchVoicing::Mono,
            Self::SixSines => return read_six_sines_voicing(path),
            Self::Nakst => {
                return nakst_voicing::read(plugin.plugin_id.as_deref(), &plugin.plugin_path, path)
            }
            Self::Vvp => read_vvp_header(path).map(|header| !header.poly),
            Self::H2p(product) => {
                file(path).and_then(|bytes| H2pPatch::parse(product, &bytes)?.is_mono())
            }
            Self::Obxf => file(path).and_then(|bytes| plugin_presets::obxf::obxf_is_mono(&bytes)),
        };
        is_mono.map_or(PatchVoicing::Unknown, voicing_of)
    }
}

pub(super) fn voicing_of(is_mono: bool) -> PatchVoicing {
    if is_mono {
        PatchVoicing::Mono
    } else {
        PatchVoicing::Poly
    }
}

pub(super) fn describe(
    plugin: &AudioPluginInfo,
    display: &str,
    path: Option<&Path>,
) -> PatchVoicingHint {
    if plugin.voicing_source() == PluginVoicingSource::ExternalLookup {
        return PatchVoicingHint::ExternalLookup {
            key: display.to_string(),
        };
    }
    let voicing = match Reader::of(plugin.plugin_id.as_deref(), &plugin.plugin_path) {
        Some(reader) => path.map_or(PatchVoicing::Unknown, |path| reader.read(plugin, path)),
        None => PatchVoicing::Poly,
    };
    PatchVoicingHint::Known { voicing }
}

fn file(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).with_context(|| format!("{} が読めない", path.display()))
}

#[cfg(test)]
mod tests;
