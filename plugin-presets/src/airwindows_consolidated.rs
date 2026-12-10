//! Airwindows Consolidated（1 つの CLAP に Airwindows の effect を数百収録した物）の
//! 収録 effect を 1 件ずつの preset として扱い、plugin state に組み立てる。
//!
//! plugin は preset-discovery も program も持たないので、選べる effect の一覧と
//! param の既定値を上流 airwin2rack の source から作った表（`airwindows_consolidated/effects.tsv`、
//! 1 行 = `名前 TAB 上流 category TAB 既定値を , で連結`）で持つ。表は上流 revision
//! `d5f0b93be0fce2b075de80cb7c8d04082336b581`（descriptor version `1.2026.341`）から
//! `scripts/airwindows_consolidated_registry.py expected … --table` で作る。
//!
//! state は JUCE XML（[`juce_xml`]）の `<awconsolidated …/>` 1 要素で、plugin は
//! `currentProcessorName` で effect を切り替えたあと `awp_0`〜`awp_9` をそのまま全 slot の値にする
//! （属性が無ければ 0）。そこで雛形の値は使わず、選んだ effect の既定値・未使用 slot の 0・
//! 入出力 level の既定値をすべて書く（[`consolidated_state_blob`]）。plugin は未知の名前を
//! 黙って無視して直前の effect のまま残るので、選べたかは保存し直した state の
//! [`selected_effect_name`] で確かめる。

use std::io::Cursor;
use std::sync::OnceLock;

use anyhow::{bail, Context, Result};
use xmltree::{Element, EmitterConfig};

use crate::effect_preset::PresetValue;
use crate::surge_fx::juce_xml;

pub const AIRWINDOWS_CONSOLIDATED_PLUGIN_ID: &str = "com.airwindows.consolidated";

/// 1 つの effect が持てる param の数（上流 `nAWParams`）。state の `awp_*` の数でもある。
pub const AW_PARAM_SLOTS: usize = 10;

const ROOT_TAG: &str = "awconsolidated";
const STREAMING_VERSION: &str = "8524";
const NAME_ATTRIBUTE: &str = "currentProcessorName";
/// `inlev` / `outlev` の既定値（0 dB。上流 `CubicDBParam::defaultVal`）。
const LEVEL_DEFAULT: &str = "0.5011872336272724";
/// `monoBehaviour` の既定値（上流 `MonoBehaviourParameter::LeftOnly`）。
const MONO_BEHAVIOUR_DEFAULT: &str = "0";

const EFFECTS_TABLE: &str = include_str!("airwindows_consolidated/effects.tsv");

/// 上流 category → 一覧の大分類。kind には上流 category をそのまま使う。
const CATEGORY_GROUPS: &[(&str, &str)] = &[
    ("Filter", "Filter / EQ"),
    ("XYZ Filters", "Filter / EQ"),
    ("Biquads", "Filter / EQ"),
    ("Brightness", "Filter / EQ"),
    ("Bass", "Filter / EQ"),
    ("Distortion", "Distortion / Saturation"),
    ("Saturation", "Distortion / Saturation"),
    ("Amp Sims", "Distortion / Saturation"),
    ("Lo-Fi", "Distortion / Saturation"),
    ("Noise", "Distortion / Saturation"),
    ("Tape", "Distortion / Saturation"),
    ("Tone Color", "Distortion / Saturation"),
    ("Subtlety", "Distortion / Saturation"),
    ("Dynamics", "Dynamics"),
    ("Clipping", "Dynamics"),
    ("Reverb", "Space / Imaging"),
    ("Ambience", "Space / Imaging"),
    ("Stereo", "Space / Imaging"),
    ("Effects", "Modulation"),
    ("Consoles", "Console / Utility"),
    ("Utility", "Console / Utility"),
    ("Dithers", "Console / Utility"),
];

/// 収録 effect 1 件。
#[derive(Clone, Debug, PartialEq)]
pub struct ConsolidatedEffect {
    /// plugin の登録名。state の `currentProcessorName` と catalog の値に使う。
    pub name: String,
    /// 上流の category。
    pub category: String,
    /// param の既定値（正規化値）。長さが param 数。
    pub defaults: Vec<f64>,
}

/// 表の全件（表の順）。
pub fn consolidated_effects() -> &'static [ConsolidatedEffect] {
    static EFFECTS: OnceLock<Vec<ConsolidatedEffect>> = OnceLock::new();
    EFFECTS.get_or_init(|| {
        EFFECTS_TABLE
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| {
                parse_row(line).unwrap_or_else(|error| panic!("effects.tsv の行 '{line}': {error}"))
            })
            .collect()
    })
}

fn parse_row(line: &str) -> Result<ConsolidatedEffect> {
    let [name, category, defaults] = line.split('\t').collect::<Vec<_>>()[..] else {
        bail!("列が 3 つでない");
    };
    let defaults = defaults
        .split(',')
        .filter(|value| !value.is_empty())
        .map(|value| value.parse::<f64>().context("既定値が数でない"))
        .collect::<Result<Vec<_>>>()?;
    if defaults.len() > AW_PARAM_SLOTS {
        bail!("param が {} 個（{AW_PARAM_SLOTS} 個まで）", defaults.len());
    }
    Ok(ConsolidatedEffect {
        name: name.to_string(),
        category: category.to_string(),
        defaults,
    })
}

/// 登録名で引く。大文字小文字も含めて完全一致。
pub fn consolidated_effect(name: &str) -> Result<&'static ConsolidatedEffect> {
    match consolidated_effects()
        .iter()
        .find(|effect| effect.name == name)
    {
        Some(effect) => Ok(effect),
        None => bail!("Airwindows Consolidated に effect '{name}' は無い"),
    }
}

/// 上流 category の大分類。表に無い category は `None`。
pub fn category_group(category: &str) -> Option<&'static str> {
    CATEGORY_GROUPS
        .iter()
        .find(|(upstream, _)| *upstream == category)
        .map(|(_, group)| *group)
}

/// 全件を一覧の値にする。登録名がそのまま値と表示名になる。
pub fn consolidated_preset_values() -> Vec<PresetValue> {
    consolidated_effects()
        .iter()
        .map(|effect| PresetValue {
            value: effect.name.clone(),
            shown: effect.name.clone(),
            category: category_group(&effect.category)
                .unwrap_or(&effect.category)
                .to_string(),
            kind: effect.category.clone(),
        })
        .collect()
}

/// 雛形の形式（root tag と `streamingVersion`）を確かめ、`effect` を既定値で選んだ state を組む。
/// 雛形の値は引き継がない。
pub fn consolidated_state_blob(template: &[u8], effect: &ConsolidatedEffect) -> Result<Vec<u8>> {
    let template = parse_state(template).context("Airwindows Consolidated の雛形 state")?;
    let version = template.attributes.get("streamingVersion");
    if version.map(String::as_str) != Some(STREAMING_VERSION) {
        bail!(
            "Airwindows Consolidated の state の streamingVersion が {version:?}（{STREAMING_VERSION} のはず）"
        );
    }
    if effect.defaults.len() > AW_PARAM_SLOTS {
        bail!(
            "'{}' の param が {} 個（{AW_PARAM_SLOTS} 個まで）",
            effect.name,
            effect.defaults.len()
        );
    }
    let mut state = Element::new(ROOT_TAG);
    let mut set = |name: String, value: String| {
        state.attributes.insert(name, value);
    };
    set("streamingVersion".into(), STREAMING_VERSION.into());
    set(NAME_ATTRIBUTE.into(), effect.name.clone());
    for slot in 0..AW_PARAM_SLOTS {
        let value = effect.defaults.get(slot).copied().unwrap_or(0.0);
        set(format!("awp_{slot}"), value.to_string());
    }
    set("inlev".into(), LEVEL_DEFAULT.into());
    set("outlev".into(), LEVEL_DEFAULT.into());
    set("monoBehaviour".into(), MONO_BEHAVIOUR_DEFAULT.into());
    let mut xml = Vec::new();
    state.write_with_config(
        &mut xml,
        EmitterConfig::new()
            .write_document_declaration(false)
            .perform_indent(false),
    )?;
    Ok(juce_xml::encode(&String::from_utf8(xml)?))
}

/// plugin が保存した state で選ばれている effect の登録名。
pub fn selected_effect_name(state: &[u8]) -> Result<String> {
    let root = parse_state(state)?;
    root.attributes.get(NAME_ATTRIBUTE).cloned().ok_or_else(|| {
        anyhow::anyhow!("Airwindows Consolidated の state に {NAME_ATTRIBUTE} が無い")
    })
}

fn parse_state(state: &[u8]) -> Result<Element> {
    let xml = juce_xml::decode(state)?;
    let root = Element::parse(Cursor::new(xml.as_bytes()))
        .context("Airwindows Consolidated の state の XML が不正")?;
    if root.name != ROOT_TAG {
        bail!(
            "Airwindows Consolidated の state の root が {ROOT_TAG} ではない: '{}'",
            root.name
        );
    }
    Ok(root)
}

#[cfg(test)]
mod tests;
