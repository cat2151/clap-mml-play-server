//! nakst 製の音源（Apricot・Altitude）の内蔵 factory 音色と user の `.synthpatch`。
//!
//! どちらも同じ作りで、factory は本体に内蔵され `patches/Factory <カテゴリ>/<名前>.synthpatch` の
//! load key で preset-discovery / preset-load に出る。user 音色は Documents の下の製品別 folder に置かれる。
use std::path::{Component, Path};

mod altitude_state;
mod apricot_state;
mod clap_state;
pub use altitude_state::{AltitudeMacro, AltitudeState, ALTITUDE_STATE_VERSION};
pub use apricot_state::{ApricotState, APRICOT_STATE_VERSION};

pub const APRICOT_PLUGIN_ID: &str = "nakst.Apricot";
pub const ALTITUDE_PLUGIN_ID: &str = "nakst.Altitude";
/// `.synthpatch` の既定所有者は Apricot。Altitude はこのタグで指す（ADR 0026）。
pub const ALTITUDE_PATCH_TAG: &str = "a";

/// `.synthpatch` を読む nakst 製の音源 1 つ。
#[derive(Debug, Eq, PartialEq)]
pub struct NakstSynth {
    /// 表示とエラー文に使う製品名。plugin の file 名の stem でもある。
    pub product: &'static str,
    pub plugin_id: &'static str,
    /// preset-discovery の provider ID。
    pub provider_id: &'static std::ffi::CStr,
    /// Documents の下の、本体が user 音色を保存する folder。
    pub documents_folder: &'static str,
    pub patch_tag: &'static str,
}

pub const APRICOT: NakstSynth = NakstSynth {
    product: "Apricot",
    plugin_id: APRICOT_PLUGIN_ID,
    provider_id: c"nakst.Apricot.preset_discovery_provider",
    documents_folder: "Apricot Synthesizer",
    patch_tag: "",
};

pub const ALTITUDE: NakstSynth = NakstSynth {
    product: "Altitude",
    plugin_id: ALTITUDE_PLUGIN_ID,
    provider_id: c"nakst.Altitude.preset_discovery_provider",
    documents_folder: "Altitude Synthesizer",
    patch_tag: ALTITUDE_PATCH_TAG,
};

pub const NAKST_SYNTHS: [&NakstSynth; 2] = [&APRICOT, &ALTITUDE];

/// plugin ID があれば ID で、無ければ file 名で引く。
pub fn nakst_synth_of(id: Option<&str>, path: &str) -> Option<&'static NakstSynth> {
    NAKST_SYNTHS.into_iter().find(|synth| {
        id.map_or_else(
            || {
                Path::new(path)
                    .file_stem()
                    .is_some_and(|s| s.eq_ignore_ascii_case(synth.product))
            },
            |id| id == synth.plugin_id,
        )
    })
}

pub fn is_apricot(id: Option<&str>, path: &str) -> bool {
    nakst_synth_of(id, path) == Some(&APRICOT)
}

impl NakstSynth {
    pub fn preset_dirs(&self) -> Vec<String> {
        dirs::document_dir()
            .map(|p| {
                p.join(self.documents_folder)
                    .join("Patches")
                    .to_string_lossy()
                    .into_owned()
            })
            .into_iter()
            .collect()
    }
}

/// bundle 以下の仮想パスを、実 bundle と CLAP の load key へ戻す。
pub fn factory_patch(path: &Path) -> Option<(&Path, String)> {
    let bundle = path.ancestors().skip(1).find(|p| {
        p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("clap"))
    })?;
    let relative = path.strip_prefix(bundle).ok()?;
    if !relative
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return None;
    }
    let key = relative.to_str()?.replace('\\', "/");
    valid_factory_key(&key).then_some((bundle, key))
}

pub fn valid_factory_key(key: &str) -> bool {
    key.starts_with("patches/")
        && key.ends_with(".synthpatch")
        && !key.contains([':', '\\'])
        && key
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

#[cfg(test)]
mod tests;
