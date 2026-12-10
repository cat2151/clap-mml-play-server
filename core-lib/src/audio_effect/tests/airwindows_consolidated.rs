//! Airwindows Consolidated の収録 effect が catalog と chain に載ること。

use std::collections::HashSet;

use super::*;
use crate::airwindows_consolidated_preset::{
    consolidated_effects, AIRWINDOWS_CONSOLIDATED_PLUGIN_ID,
};

const JSON_KEY: &str = "Airwindows Consolidated preset";
const CONSOLE8: [&str; 6] = [
    "Console8ChannelIn",
    "Console8ChannelOut",
    "Console8SubIn",
    "Console8SubOut",
    "Console8BussIn",
    "Console8BussOut",
];

fn info(plugin_path: &Path) -> AudioEffectPluginInfo {
    AudioEffectPluginInfo::new(
        "Airwindows Consolidated",
        plugin_path.to_string_lossy().into_owned(),
        AIRWINDOWS_CONSOLIDATED_PLUGIN_ID,
        plugin_path,
    )
}

/// plugin 本体（中身は空）を temp に置いて走査する。
fn scanned() -> AudioEffectCatalog {
    let root = std::env::temp_dir().join(format!(
        "cmrt_consolidated_catalog_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let plugin_path = root.join("Airwindows Consolidated.clap");
    std::fs::write(&plugin_path, b"").unwrap();
    let catalog = AudioEffectCatalog::scan(vec![info(&plugin_path)]);
    std::fs::remove_dir_all(&root).unwrap();
    catalog
}

#[test]
fn every_effect_is_listed_once_under_its_registered_name() {
    let catalog = scanned();
    assert!(catalog.skipped().is_empty(), "{:?}", catalog.skipped());
    assert_eq!(catalog.presets().len(), consolidated_effects().len());
    let values: HashSet<&str> = catalog
        .presets()
        .iter()
        .map(|preset| preset.value.as_str())
        .collect();
    assert_eq!(values.len(), catalog.presets().len());
    for effect in consolidated_effects() {
        catalog
            .find(JSON_KEY, &effect.name)
            .unwrap_or_else(|error| panic!("{error:#}"));
    }
    for name in CONSOLE8 {
        let preset = catalog.find(JSON_KEY, name).unwrap();
        assert_eq!(preset.display, format!("Airwindows Consolidated: {name}"));
        assert_eq!(preset.kind, "Consoles");
        assert!(preset.path.ends_with("Airwindows Consolidated.clap"));
    }
    assert!(catalog.find(JSON_KEY, "console8channelin").is_err());
    assert!(catalog.find(JSON_KEY, "CStrip").is_err());
}

#[test]
fn consoles_stay_out_of_the_reverb_kind() {
    let catalog = scanned();
    let reverbs: Vec<&str> = catalog
        .presets()
        .iter()
        .filter(|preset| preset.kind == "Reverb")
        .map(|preset| preset.value.as_str())
        .collect();
    assert!(!reverbs.is_empty());
    assert!(reverbs.iter().all(|name| !name.contains("Console")));
}

#[test]
fn missing_binary_lists_nothing() {
    let catalog =
        AudioEffectCatalog::scan(vec![info(Path::new("X:/no/Airwindows Consolidated.clap"))]);
    assert!(catalog.plugins().is_empty());
    assert!(catalog.presets().is_empty());
}

#[test]
fn builtin_plugins_include_consolidated_at_the_default_path() {
    let plugins = builtin_effect_plugins();
    let consolidated = plugins
        .iter()
        .find(|plugin| plugin.plugin_id == AIRWINDOWS_CONSOLIDATED_PLUGIN_ID)
        .unwrap();
    assert_eq!(consolidated.json_key, JSON_KEY);
    assert_eq!(
        PathBuf::from(&consolidated.plugin_path),
        cmrt_server_config::default_airwindows_consolidated_plugin_path()
    );
}

#[test]
fn chain_stage_carries_the_effect_name_to_the_loader() {
    let catalog = scanned();
    let chain = effect_chain_spec_from_embedded_json(
        &serde_json::json!({ EFFECT_CHAIN_JSON_KEY: [
            { JSON_KEY: "Console8ChannelIn" },
            { JSON_KEY: "Console8ChannelOut" },
        ] }),
        &catalog,
    )
    .unwrap();
    let values: Vec<&str> = chain
        .stages()
        .iter()
        .map(|stage| stage.preset.value.as_str())
        .collect();
    assert_eq!(values, ["Console8ChannelIn", "Console8ChannelOut"]);
}
