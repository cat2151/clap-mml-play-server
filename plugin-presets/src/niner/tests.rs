use super::*;

/// 全 param を持つ音色（数は 0.5、bool は false）。`overrides` で一部の値を差し替える。
fn full_preset(overrides: Value) -> NinerFactoryPreset {
    let mut params: Map<String, Value> = NINER_PARAMS
        .iter()
        .map(|param| {
            let value = match param.kind {
                NinerParamKind::Bool => Value::Bool(false),
                NinerParamKind::Float { .. } => Value::from(0.5),
            };
            (param.key.to_string(), value)
        })
        .collect();
    for (key, value) in overrides.as_object().unwrap() {
        params.insert(key.clone(), value.clone());
    }
    NinerFactoryPreset {
        name: "808".to_string(),
        params,
    }
}

fn decode(state: &[u8]) -> Value {
    let length = u64::from_le_bytes(state[..8].try_into().unwrap());
    assert_eq!(length as usize, state.len() - 8);
    serde_json::from_slice(&state[8..]).unwrap()
}

#[test]
fn presets_embedded_in_a_binary_are_found_in_order() {
    let mut binary = b"\x00\x01garbage \"name\": \"not a preset\" ".to_vec();
    binary.extend_from_slice(
        b"{\r\n  \"name\": \"Clean Sub\",\r\n  \"version\": 2,\r\n  \"params\": {\r\n    \"decay_ms\": 987.0,\r\n    \"clap_on\": false\r\n  }\r\n}\xff\xfe",
    );
    binary.extend_from_slice(br#"{"name":"808","version":2,"params":{"decay_ms":1967.5017}}"#);
    // 未知の key を持つ JSON は Niner の音色ではない。
    binary.extend_from_slice(br#"{"name":"other","version":1,"params":{"cutoff":1.0}}"#);
    // 同名は最初の 1 件だけ。
    binary.extend_from_slice(br#"{"name":"808","version":2,"params":{"decay_ms":1.0}}"#);

    let presets = factory_presets_in_binary(&binary);

    let names: Vec<&str> = presets.iter().map(|preset| preset.name.as_str()).collect();
    assert_eq!(names, ["Clean Sub", "808"]);
    assert_eq!(presets[0].params["decay_ms"], 987.0);
    assert_eq!(presets[0].params["clap_on"], false);
    assert_eq!(presets[1].params["decay_ms"], 1967.5017);
}

#[test]
fn the_state_carries_every_value_and_an_empty_sequencer_pattern() {
    let blob = niner_state_blob(&full_preset(
        serde_json::json!({"decay_ms": 1967.5017, "clap_on": true}),
    ))
    .unwrap();

    let state = decode(&blob);
    let params = state["params"].as_object().unwrap();
    assert_eq!(params.len(), NINER_PARAMS.len());
    assert_eq!(params["decay"]["f32"].as_f64().unwrap() as f32, 1967.5017);
    assert_eq!(params["clap_on"], serde_json::json!({"bool": true}));
    assert_eq!(params["master_vol"], serde_json::json!({"f32": 0.5}));
    assert_eq!(state["fields"], serde_json::json!({"seq_steps": "0"}));
}

#[test]
fn values_outside_the_range_are_clamped_like_the_editor_does() {
    let blob = niner_state_blob(&full_preset(
        serde_json::json!({"mid_noise_decay_ms": 0.0, "decay_ms": 5000.0}),
    ))
    .unwrap();

    let params = &decode(&blob)["params"];
    assert_eq!(params["mid_noise_dec"], serde_json::json!({"f32": 1.0}));
    assert_eq!(params["decay"], serde_json::json!({"f32": 3000.0}));
}

#[test]
fn a_preset_missing_a_param_or_with_a_mistyped_value_is_rejected() {
    let mut missing = full_preset(serde_json::json!({}));
    missing.params.remove("sub_gain");
    assert!(niner_state_blob(&missing).is_err());
    for overrides in [
        serde_json::json!({"decay_ms": "long"}),
        serde_json::json!({"decay_ms": true}),
        serde_json::json!({"clap_on": 1.0}),
    ] {
        assert!(
            niner_state_blob(&full_preset(overrides.clone())).is_err(),
            "{overrides}"
        );
    }
}

#[test]
fn every_param_has_a_distinct_key_and_id_and_an_ordered_range() {
    let mut keys: Vec<&str> = NINER_PARAMS.iter().map(|param| param.key).collect();
    let mut ids: Vec<&str> = NINER_PARAMS.iter().map(|param| param.id).collect();
    keys.sort_unstable();
    keys.dedup();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(keys.len(), NINER_PARAMS.len());
    assert_eq!(ids.len(), NINER_PARAMS.len());
    for param in &NINER_PARAMS {
        if let NinerParamKind::Float { min, max } = param.kind {
            assert!(min < max, "{}", param.key);
        }
    }
}

#[test]
fn a_factory_reference_round_trips_the_bundle_and_the_name() {
    let bundle = Path::new("X:/plugins/niner.clap");
    for name in ["Clean Sub", "909-ish", "v1.2"] {
        let reference = factory_reference(bundle, name).unwrap();
        assert!(is_niner_preset_path(reference.to_str().unwrap()));
        assert_eq!(factory_preset_of(&reference), Some((bundle, name)));
    }
    for name in ["", ".", "..", "a/b", "a\\b", "C:x"] {
        assert_eq!(factory_reference(bundle, name), None, "{name}");
    }
    for path in [
        "X:/plugins/niner.clap/.niner",
        "X:/plugins/other/808.niner",
        "X:/plugins/niner.clap/808.json",
    ] {
        assert_eq!(factory_preset_of(Path::new(path)), None, "{path}");
    }
}

#[test]
fn every_factory_part_is_one_of_the_four_drum_rows() {
    for (name, part) in FACTORY_PARTS {
        assert_eq!(factory_part(name), Some(part));
        assert!(["kick", "snare", "hi-hat", "percussion"].contains(&part));
    }
    assert_eq!(factory_part("unknown"), None);
}

#[test]
fn the_state_of_a_reference_comes_from_the_bundle_and_unknown_names_are_errors() {
    let dir = std::env::temp_dir().join(format!("plugin-presets-niner-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bundle = dir.join("niner.clap");
    let preset = full_preset(serde_json::json!({"decay_ms": 1234.0}));
    let mut binary = b"\x00MZ".to_vec();
    binary.extend_from_slice(
        &serde_json::to_vec(&serde_json::json!({
            "name": "808", "version": 2, "params": preset.params,
        }))
        .unwrap(),
    );
    std::fs::write(&bundle, binary).unwrap();

    let blob = factory_state_blob(&factory_reference(&bundle, "808").unwrap()).unwrap();
    assert_eq!(
        decode(&blob)["params"]["decay"],
        serde_json::json!({"f32": 1234.0})
    );
    let unknown = factory_state_blob(&factory_reference(&bundle, "909").unwrap());
    assert!(format!("{:#}", unknown.unwrap_err()).contains("'909'"));
    assert!(factory_state_blob(&dir.join("missing.clap").join("808.niner")).is_err());

    std::fs::remove_file(&bundle).unwrap();
    std::fs::remove_dir(&dir).unwrap();
}
