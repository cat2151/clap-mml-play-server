//! 実 Altitude の state から読んだ接続・Macro と、本体が名乗る parameter の照合。
use super::*;
use crate::{AltitudeState, Cc1Reach, ALTITUDE_STATE_VERSION};
use std::collections::BTreeMap;

fn prepared(info: &crate::AudioPluginInfo, patch: &std::path::Path) -> Vec<u8> {
    crate::patch_state_prepare::prepare_catalog_clap_patch_state(
        ALTITUDE_PLUGIN_ID,
        std::path::Path::new(&info.plugin_path),
        patch,
    )
    .unwrap()
}

#[test]
#[ignore = "実 Altitude CLAP が必要"]
fn every_factory_patch_has_the_expected_routing() {
    let (info, patches) = catalog();
    let descriptor = select_descriptor(
        &load_entry(&info.plugin_path).unwrap(),
        Some(ALTITUDE_PLUGIN_ID),
    )
    .unwrap();
    assert_eq!(descriptor.version, ALTITUDE_STATE_VERSION);

    let states: BTreeMap<String, AltitudeState> = patches
        .iter()
        .filter(|patch| patch.to_string_lossy().contains("Factory "))
        .map(|patch| {
            let name = patch.file_stem().unwrap().to_str().unwrap().to_owned();
            let state = AltitudeState::parse(&prepared(&info, patch))
                .unwrap_or_else(|error| panic!("{name}: {error:#}"));
            (name, state)
        })
        .collect();
    assert_eq!(states.len(), 449);

    let count = |class| states.values().filter(|s| s.cc1() == class).count();
    assert_eq!(
        [
            Cc1Reach::Unconnected,
            Cc1Reach::NonPitch,
            Cc1Reach::Vibrato,
            Cc1Reach::FixedPitch,
        ]
        .map(count),
        [117, 327, 5, 0]
    );
    let connected = states
        .values()
        .filter(|s| !s.cc1_destinations().is_empty())
        .count();
    assert_eq!(connected, 332);
    let mut vibrato: Vec<_> = states
        .iter()
        .filter(|(_, s)| s.cc1() == Cc1Reach::Vibrato)
        .map(|(name, _)| name.as_str())
        .collect();
    vibrato.sort_unstable();
    assert_eq!(
        vibrato,
        [
            "CH Over Again",
            "FX Emergency Boot (MW)",
            "LD Constant",
            "PD Look Across",
            "WW Ceiling",
        ]
    );

    for (patch, state) in &states {
        for found in state.macros() {
            let printable = found.name.bytes().all(|b| (b' '..=b'~').contains(&b));
            assert!(printable && !found.name.is_empty(), "{patch}: {found:?}");
        }
    }

    let routed = |s: &AltitudeState| -> Vec<bool> {
        s.macros()
            .iter()
            .map(|m| !m.destinations.is_empty())
            .collect()
    };
    let per_macro = [0, 1, 2, 3].map(|i| states.values().filter(|s| routed(s)[i]).count());
    assert_eq!(per_macro, [94, 60, 30, 18]);
    let without_macro = states
        .values()
        .filter(|s| !routed(s).contains(&true))
        .count();
    assert_eq!(without_macro, 355);

    let names = parameter_names(&mut renderer(&info, None));
    let named = |ids: &std::collections::BTreeSet<u32>| -> Vec<&str> {
        ids.iter().map(|&id| names[id as usize].as_str()).collect()
    };
    for (patch, cc1, macros) in [
        (
            "LD Hands Up Inc",
            vec!["Filter F1 Cutoff"],
            [
                ("Phaser", 0.0, vec!["Phaser Mix"]),
                ("HP", 0.0, vec!["Filter Effect Cutoff"]),
                ("Macro 3", 0.5, vec![]),
                ("Macro 4", 0.5, vec![]),
            ],
        ),
        (
            "BA Bass Kit",
            vec!["Filter F1 Cutoff"],
            [
                ("Sqr", 0.17, vec!["Analog Osc 2 Volume"]),
                ("PW", 0.465, vec!["Analog Osc 2 Phase"]),
                ("Macro 3", 0.5, vec![]),
                ("Macro 4", 0.5, vec![]),
            ],
        ),
        (
            "PD Abduction",
            vec![],
            ["Macro 1", "Macro 2", "Macro 3", "Macro 4"].map(|name| (name, 0.5, vec![])),
        ),
    ] {
        let state = &states[patch];
        assert_eq!(named(&state.cc1_destinations()), cc1, "{patch}");
        for (found, (name, value, destinations)) in state.macros().iter().zip(macros) {
            assert_eq!(found.name, name, "{patch}");
            assert!((found.value - value).abs() < 5e-4, "{patch}: {found:?}");
            assert_eq!(named(&found.destinations), destinations, "{patch}");
        }
    }
}

/// CC1 を 1260 個の parameter へ 1 つずつつなぎ、分類が本体の parameter 名と合うかを見る。
#[test]
#[ignore = "実 Altitude CLAP が必要"]
fn the_classification_of_every_parameter_matches_its_name() {
    const PARAMETERS_AT: usize = 124;
    const MOD_WHEEL: f32 = 12.0;
    let (info, patches) = catalog();
    let names = parameter_names(&mut renderer(&info, None));
    assert_eq!(names.len(), 1260);
    let id_of = |name: &str| names.iter().position(|n| n == name).unwrap();
    let pitch = id_of("Analog Osc 1 Fine Pitch");
    let mut state = prepared(&info, find(&patches, "PD Abduction"));
    let mut set = |name: &str, value: f32| {
        let at = PARAMETERS_AT + 4 * id_of(name);
        state[at..at + 4].copy_from_slice(&value.to_le_bytes());
    };
    set("Matrix Source 1", MOD_WHEEL);
    set("Matrix Amount 1", 1.0);
    set("Matrix Amount 2", 0.5);
    set("Matrix Amount 3", 0.5);
    // 音色が持つ Math への配線を外し、CC1 の行き先を Matrix の 1 つだけにする。
    for unit in 1..=4 {
        set(&format!("Math {unit} Source A"), 0.0);
        set(&format!("Math {unit} Source B"), 0.0);
    }
    let modulators: Vec<String> = ["LFO", "Envelope", "Math", "Step"]
        .iter()
        .flat_map(|kind| (1..=4).map(move |unit| format!("{kind} {unit} ")))
        .collect();
    for modulator in &modulators {
        for slot in 1..=4 {
            let destination = format!("{modulator}Assignment {slot} Destination");
            if names.contains(&destination) {
                let target = if slot == 1 { pitch + 1 } else { 0 };
                set(&destination, target as f32);
                set(&format!("{modulator}Assignment {slot} Amount"), 1.0);
            }
        }
    }
    for (id, name) in names.iter().enumerate() {
        let at = PARAMETERS_AT + 4 * id_of("Matrix Destination 1");
        state[at..at + 4].copy_from_slice(&((id + 1) as f32).to_le_bytes());
        let expected = if name.contains("Pitch") {
            Cc1Reach::FixedPitch
        } else if modulators.iter().any(|m| name.starts_with(m))
            && (!name.ends_with(" Amount") || name.ends_with("Assignment 1 Amount"))
        {
            Cc1Reach::Vibrato
        } else if (1..=4).any(|i| *name == format!("Macro {i}")) {
            Cc1Reach::Unconnected
        } else {
            Cc1Reach::NonPitch
        };
        let found = AltitudeState::parse(&state).unwrap().cc1();
        assert_eq!(found, expected, "{id} {name}");
    }
}
