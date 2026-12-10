use std::collections::HashSet;

use super::*;

const CONSOLE8: [&str; 6] = [
    "Console8ChannelIn",
    "Console8ChannelOut",
    "Console8SubIn",
    "Console8SubOut",
    "Console8BussIn",
    "Console8BussOut",
];

/// plugin が init で保存する形。値は選んだ effect と関係ない物にしてある。
fn template() -> Vec<u8> {
    juce_xml::encode(
        r#"<awconsolidated streamingVersion="8524" currentProcessorName="Galactic" awp_0="0.9" awp_1="0.9" awp_2="0.9" awp_3="0.9" awp_4="0.9" awp_5="0.9" awp_6="0.9" awp_7="0.9" awp_8="0.9" awp_9="0.9" inlev="0.1" outlev="0.2" monoBehaviour="2"/>"#,
    )
}

fn attributes(state: &[u8]) -> Vec<(String, String)> {
    let mut attributes: Vec<(String, String)> =
        parse_state(state).unwrap().attributes.into_iter().collect();
    attributes.sort();
    attributes
}

#[test]
fn table_has_every_selectable_effect_once() {
    let effects = consolidated_effects();
    assert_eq!(effects.len(), 514);
    let names: HashSet<&str> = effects.iter().map(|effect| effect.name.as_str()).collect();
    assert_eq!(names.len(), effects.len(), "名前が重複している");
    for name in CONSOLE8 {
        assert!(names.contains(name), "{name} が無い");
    }
    let categories: HashSet<&str> = effects
        .iter()
        .map(|effect| effect.category.as_str())
        .collect();
    assert_eq!(categories.len(), 22);
    for category in categories {
        assert!(
            category_group(category).is_some(),
            "上流 category '{category}' の大分類が無い"
        );
    }
}

#[test]
fn console8_defaults_follow_upstream() {
    for name in CONSOLE8 {
        let effect = consolidated_effect(name).unwrap();
        assert_eq!(effect.category, "Consoles");
        let expected: &[f64] = if name.ends_with("Out") { &[0.5] } else { &[] };
        assert_eq!(effect.defaults, expected, "{name}");
    }
    assert_eq!(
        consolidated_effect("ADClip8").unwrap().defaults,
        [0.0, 0.883, 0.0]
    );
}

#[test]
fn consoles_are_not_reverb_candidates() {
    let values = consolidated_preset_values();
    let console = values
        .iter()
        .find(|value| value.value == "Console8BussOut")
        .unwrap();
    assert_eq!(
        (console.category.as_str(), console.kind.as_str()),
        ("Console / Utility", "Consoles")
    );
    let reverbs: Vec<&str> = values
        .iter()
        .filter(|value| value.kind == "Reverb")
        .map(|value| value.value.as_str())
        .collect();
    assert!(reverbs.contains(&"Galactic"));
    assert!(reverbs.iter().all(|name| !name.contains("Console")));
}

#[test]
fn unknown_names_are_errors() {
    for name in ["cmrt-no-such-effect", "", "console8channelin", "CStrip"] {
        assert!(consolidated_effect(name).is_err(), "{name:?}");
    }
}

#[test]
fn state_writes_defaults_and_drops_template_values() {
    let effect = consolidated_effect("Console8ChannelOut").unwrap();
    let state = consolidated_state_blob(&template(), effect).unwrap();
    let mut expected: Vec<(String, String)> = vec![
        ("streamingVersion".into(), "8524".into()),
        ("currentProcessorName".into(), "Console8ChannelOut".into()),
        ("awp_0".into(), "0.5".into()),
        ("inlev".into(), "0.5011872336272724".into()),
        ("outlev".into(), "0.5011872336272724".into()),
        ("monoBehaviour".into(), "0".into()),
    ];
    expected.extend((1..AW_PARAM_SLOTS).map(|slot| (format!("awp_{slot}"), "0".to_string())));
    expected.sort();
    assert_eq!(attributes(&state), expected);
    assert_eq!(selected_effect_name(&state).unwrap(), "Console8ChannelOut");
}

#[test]
fn state_rejects_other_formats() {
    let effect = consolidated_effect("Galactic").unwrap();
    let other_root = juce_xml::encode(r#"<VoyageVoyage streamingVersion="8524"/>"#);
    assert!(consolidated_state_blob(&other_root, effect).is_err());
    let other_version = juce_xml::encode(
        r#"<awconsolidated streamingVersion="9999" currentProcessorName="Galactic"/>"#,
    );
    assert!(consolidated_state_blob(&other_version, effect).is_err());
    assert!(consolidated_state_blob(b"not a state", effect).is_err());
    let too_many = ConsolidatedEffect {
        name: "Galactic".into(),
        category: "Reverb".into(),
        defaults: vec![0.5; AW_PARAM_SLOTS + 1],
    };
    assert!(consolidated_state_blob(&template(), &too_many).is_err());
}
