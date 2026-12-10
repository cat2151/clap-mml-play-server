//! Airwindows Consolidated（`com.airwindows.consolidated`）を `EffectRenderer` で host する実測。

use super::*;
use crate::airwindows_consolidated_preset::{
    consolidated_effects, ConsolidatedEffect, AIRWINDOWS_CONSOLIDATED_PLUGIN_ID, AW_PARAM_SLOTS,
};
use crate::audio_effect::{AudioEffectCatalog, AudioEffectPluginInfo, PresetLocation};

const CONSOLIDATED_CLAP_ENV: &str = "CMRT_TEST_AIRWINDOWS_CONSOLIDATED_CLAP";
const PLUGIN_NAME: &str = "Airwindows Consolidated";
/// plugin の値は float、表は上流の double の literal なので、float の丸めぶんを許す。
const TOLERANCE: f64 = 1e-6;
const LEVEL_DEFAULT: f64 = 0.501_187_233_627_272_4;

fn renderer() -> EffectRenderer {
    let entry = load_entry(&plugin_path(CONSOLIDATED_CLAP_ENV)).unwrap();
    EffectRenderer::new(
        &entry,
        AIRWINDOWS_CONSOLIDATED_PLUGIN_ID,
        SAMPLE_RATE,
        BUFFER_SIZE,
    )
    .unwrap()
}

fn catalog() -> AudioEffectCatalog {
    let path = plugin_path(CONSOLIDATED_CLAP_ENV);
    AudioEffectCatalog::scan(vec![AudioEffectPluginInfo::new(
        PLUGIN_NAME,
        path.clone(),
        AIRWINDOWS_CONSOLIDATED_PLUGIN_ID,
        path,
    )])
}

fn location(catalog: &AudioEffectCatalog, name: &str) -> PresetLocation {
    let preset = catalog
        .find(&format!("{PLUGIN_NAME} preset"), name)
        .unwrap_or_else(|error| panic!("{name}: {error:#}"));
    PresetLocation {
        path: preset.path.clone(),
        value: preset.value.clone(),
        display: preset.display.clone(),
    }
}

/// 読み込んだ直後の param が、選んだ effect の既定値・未使用 slot の 0・入出力 level の
/// 既定値になっているか。食い違いを文にして返す。
fn mismatches(renderer: &mut EffectRenderer, effect: &ConsolidatedEffect) -> Vec<String> {
    let values = renderer.param_values();
    let defaults = renderer.param_defaults();
    let mut problems = Vec::new();
    for slot in 0..AW_PARAM_SLOTS {
        let (name, value) = &values[slot];
        let expected = effect.defaults.get(slot).copied().unwrap_or(0.0);
        if (value - expected).abs() > TOLERANCE {
            problems.push(format!(
                "{} {slot} '{name}' = {value}（{expected} のはず）",
                effect.name
            ));
        }
        if slot < effect.defaults.len() && (defaults[slot].1 - expected).abs() > TOLERANCE {
            problems.push(format!(
                "{} {slot} '{name}' の CLAP 既定値 {}（表は {expected}）",
                effect.name, defaults[slot].1
            ));
        }
        if (slot >= effect.defaults.len()) != (name == "-") {
            problems.push(format!("{} {slot} の名前 '{name}'", effect.name));
        }
    }
    // effect 自身の param にも同名（Air の "Output Level" など）があるので、slot の後ろだけを見る。
    for level in ["Input Level", "Output Level"] {
        let value = values[AW_PARAM_SLOTS..]
            .iter()
            .find(|(name, _)| name == level)
            .map(|(_, value)| *value);
        if value.is_none_or(|value| (value - LEVEL_DEFAULT).abs() > TOLERANCE) {
            problems.push(format!("{} {level} = {value:?}", effect.name));
        }
    }
    problems
}

/// 1 つの instance で全件を順に選ぶ。直前の effect の param を引き継いだら、既定値との比較で見える。
#[test]
#[ignore = "実 Airwindows Consolidated CLAP が要る"]
fn consolidated_every_effect_loads_with_its_defaults() {
    let catalog = catalog();
    let mut renderer = renderer();
    let mut problems = Vec::new();
    for effect in consolidated_effects() {
        match renderer.load_preset(&location(&catalog, &effect.name)) {
            Ok(()) => problems.extend(mismatches(&mut renderer, effect)),
            Err(error) => problems.push(format!("{}: {error:#}", effect.name)),
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
#[ignore = "実 Airwindows Consolidated CLAP が要る"]
fn consolidated_console8_out_fader_starts_at_half() {
    let catalog = catalog();
    let mut renderer = renderer();
    for name in ["Console8ChannelOut", "Console8SubOut", "Console8BussOut"] {
        renderer.load_preset(&location(&catalog, name)).unwrap();
        let values = renderer.param_values();
        assert_eq!(values[0].0, "Fader", "{name}");
        assert!((values[0].1 - 0.5).abs() < TOLERANCE, "{name}: {values:?}");
    }
    for name in ["Console8ChannelIn", "Console8SubIn", "Console8BussIn"] {
        renderer.load_preset(&location(&catalog, name)).unwrap();
        let names = renderer.param_names();
        assert!(
            names[..AW_PARAM_SLOTS].iter().all(|name| name == "-"),
            "{name}: {names:?}"
        );
    }
}

/// plugin が黙って直前の effect に留まる名前は、読み戻しの照合でエラーになる。
#[test]
#[ignore = "実 Airwindows Consolidated CLAP が要る"]
fn consolidated_unselectable_name_is_an_error() {
    let mut renderer = renderer();
    renderer
        .load_consolidated_effect(consolidated_effects().first().unwrap())
        .unwrap();
    // 上流の登録にはあるが param が 10 個を超え、CLAP 版が落とす effect。
    let dropped = ConsolidatedEffect {
        name: "CStrip".into(),
        category: "Dynamics".into(),
        defaults: Vec::new(),
    };
    let error = renderer.load_consolidated_effect(&dropped).unwrap_err();
    assert!(format!("{error:#}").contains("選べなかった"), "{error:#}");
    let unknown = PresetLocation {
        path: plugin_path(CONSOLIDATED_CLAP_ENV).into(),
        value: "console8channelin".into(),
        display: format!("{PLUGIN_NAME}: console8channelin"),
    };
    assert!(renderer.load_preset(&unknown).is_err());
}
