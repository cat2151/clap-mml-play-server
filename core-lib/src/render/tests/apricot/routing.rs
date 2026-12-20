//! 実 Apricot の state から読んだ CC1 の接続と、本体が名乗る parameter・実際の音の照合。
use super::*;
use crate::{ApricotState, Cc1Reach, APRICOT_STATE_VERSION};
use std::collections::BTreeMap;

const PARAMETERS_AT: usize = 124;
const NUMBER_SCALE: f32 = 65536.0;

fn factory_states() -> (crate::AudioPluginInfo, BTreeMap<String, Vec<u8>>) {
    let (info, patches) = catalog();
    let states = patches
        .iter()
        .filter(|patch| patch.to_string_lossy().contains("Factory "))
        .map(|patch| {
            let state = crate::patch_state_prepare::prepare_catalog_clap_patch_state(
                APRICOT_PLUGIN_ID,
                std::path::Path::new(&info.plugin_path),
                patch,
            )
            .unwrap();
            (
                patch.file_stem().unwrap().to_str().unwrap().to_owned(),
                state,
            )
        })
        .collect();
    (info, states)
}

fn reach(name: &str, state: &[u8]) -> Cc1Reach {
    ApricotState::parse(state)
        .unwrap_or_else(|error| panic!("{name}: {error:#}"))
        .cc1()
}

#[test]
#[ignore = "実 Apricot CLAP が必要"]
fn every_factory_patch_has_the_expected_routing() {
    let (info, states) = factory_states();
    let descriptor = select_descriptor(
        &load_entry(&info.plugin_path).unwrap(),
        Some(APRICOT_PLUGIN_ID),
    )
    .unwrap();
    assert_eq!(descriptor.version, APRICOT_STATE_VERSION);
    assert_eq!(states.len(), 90);

    let names_of = |wanted: Cc1Reach| -> Vec<&str> {
        states
            .iter()
            .filter(|(name, state)| reach(name, state) == wanted)
            .map(|(name, _)| name.as_str())
            .collect()
    };
    assert_eq!(names_of(Cc1Reach::Unconnected).len(), 83);
    assert_eq!(
        names_of(Cc1Reach::NonPitch),
        [
            "AR My Promise",
            "BA Quicksand",
            "BA Super Square",
            "BA Tell The Truth",
            "FX Devious",
            "LD Bit of Brass",
        ]
    );
    assert_eq!(names_of(Cc1Reach::Vibrato), ["LD Constant"]);
    assert!(names_of(Cc1Reach::FixedPitch).is_empty());
}

#[test]
#[ignore = "実 Apricot CLAP が必要"]
fn cc1_moves_the_pitch_only_where_the_connection_says_so() {
    let (info, states) = factory_states();
    let entry = load_entry(&info.plugin_path).unwrap();
    for name in ["BA Quicksand", "BA Super Square", "BA Tell The Truth"] {
        let state = &states[name];
        cc1_pitch::assert_pitch_follows(name, APRICOT_PLUGIN_ID, &entry, state, reach(name, state));
    }
    let [control, moved] =
        cc1_pitch::control_and_moved_at_onset(APRICOT_PLUGIN_ID, &entry, &states["LD Constant"]);
    eprintln!("LD Constant: control {control:.1} / CC1 {moved:.1} cent");
    assert!(control < 1.0);
    assert!((1150.0..1250.0).contains(&moved));
}

/// CC1 を全部の parameter へ 1 つずつつなぎ、分類が本体の parameter 名と合うかを見る。
#[test]
#[ignore = "実 Apricot CLAP が必要"]
fn the_classification_of_every_parameter_matches_its_name() {
    const MOD_WHEEL: f32 = 6.0;
    let (info, states) = factory_states();
    let names = parameter_names(&mut renderer(&info, None));
    assert_eq!(names.len(), 185);
    let id_of = |name: &str| names.iter().position(|n| n == name).unwrap();
    let pitch = id_of("Oscillator 1 Fine Pitch");
    let mut state = states["LD Typical Pulse"].clone();
    let mut set = |name: &str, value: f32| {
        let at = PARAMETERS_AT + 4 * id_of(name);
        state[at..at + 4].copy_from_slice(&value.to_le_bytes());
    };
    for row in 1..=4 {
        set(&format!("Matrix Source {row}"), 0.0);
    }
    set("Matrix Source 1", MOD_WHEEL / NUMBER_SCALE);
    set("Matrix Amount 1", 1.0);
    set("Matrix Amount 2", 0.5);
    let modulators = ["Mod Env 1 ", "Mod Env 2 ", "LFO 1 ", "LFO 2 "];
    for modulator in modulators {
        for (slot, target) in [(1, pitch + 1), (2, 0)] {
            set(
                &format!("{modulator}Assignment {slot} Destination"),
                target as f32 / NUMBER_SCALE,
            );
            set(&format!("{modulator}Assignment {slot} Amount"), 1.0);
        }
    }
    for (id, name) in names.iter().enumerate() {
        let at = PARAMETERS_AT + 4 * id_of("Matrix Destination 1");
        state[at..at + 4].copy_from_slice(&((id + 1) as f32 / NUMBER_SCALE).to_le_bytes());
        let expected = if name.contains("Pitch") || name == "Master Octave" {
            Cc1Reach::FixedPitch
        } else if modulators.iter().any(|m| name.starts_with(m))
            && !name.ends_with("Assignment 2 Amount")
        {
            Cc1Reach::Vibrato
        } else {
            Cc1Reach::NonPitch
        };
        assert_eq!(reach(name, &state), expected, "{id} {name}");
    }
}
