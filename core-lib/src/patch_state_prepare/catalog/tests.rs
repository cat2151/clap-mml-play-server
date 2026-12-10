use super::*;
use crate::patch_state_prepare::tests::PatchFile;

#[test]
fn pure_formats_validate_identity_and_data() {
    let bundle = Path::new("X:/plugins/test.clap");
    let cases = [
        (
            SIX_SINES_PLUGIN_ID,
            "sxsnp",
            b"<patch id=\"org.baconpaul.six-sines\"><params/></patch>".as_slice(),
        ),
        (
            TYRELLN6_PLUGIN_ID,
            "h2p",
            b"#AM=TyrellN6\n#Vers=10010\n".as_slice(),
        ),
        (
            VAPORIZER2_PLUGIN_ID,
            "vvp",
            b"<VASTvaporizer2><PARAM id=\"m_uPolyMode\" text=\"Poly16\"/></VASTvaporizer2>"
                .as_slice(),
        ),
    ];
    for (id, ext, bytes) in cases {
        let file = PatchFile::new(ext, bytes);
        assert!(!prepare_catalog_clap_patch_state(id, bundle, &file.0)
            .unwrap()
            .is_empty());
        std::fs::write(&file.0, b"broken").unwrap();
        assert!(matches!(
            prepare_catalog_clap_patch_state(id, bundle, &file.0),
            Err(PatchStateError::InvalidData { .. })
        ));
    }
    let juce = b"<VASTvaporizer2><PARAM id=\"m_uPolyMode\" text=\"Poly16\"/><w v=\"a&#13;&#29;&#x1D;&amp;\"/></VASTvaporizer2>";
    let file = PatchFile::new("vvp", juce);
    let state = prepare_catalog_clap_patch_state(VAPORIZER2_PLUGIN_ID, bundle, &file.0).unwrap();
    assert!(
        state.windows(juce.len()).any(|w| w == juce),
        "plugin receives the original bytes"
    );
    let six = b"<patch id=\"org.baconpaul.six-sines\" v=\"&#29;\"><params/></patch>";
    let file = PatchFile::new("sxsnp", six);
    assert_eq!(
        prepare_catalog_clap_patch_state(SIX_SINES_PLUGIN_ID, bundle, &file.0).unwrap(),
        six
    );
    let other = PatchFile::new("sxsnp", b"<patch id=\"other\"><params/></patch>");
    assert!(prepare_catalog_clap_patch_state(SIX_SINES_PLUGIN_ID, bundle, &other.0).is_err());
    let other = PatchFile::new("h2p", b"#AM=Other\n");
    assert!(prepare_catalog_clap_patch_state(TYRELLN6_PLUGIN_ID, bundle, &other.0).is_err());
}

#[test]
fn niner_factory_references_are_prepared_from_their_own_bundle() {
    use plugin_presets::niner::{
        factory_reference, niner_state_blob, NinerFactoryPreset, NinerParamKind, NINER_PARAMS,
    };
    let params: serde_json::Map<String, serde_json::Value> = NINER_PARAMS
        .iter()
        .map(|param| {
            let value = match param.kind {
                NinerParamKind::Bool => serde_json::Value::Bool(true),
                NinerParamKind::Float { min, .. } => serde_json::Value::from(min),
            };
            (param.key.to_string(), value)
        })
        .collect();
    let preset = NinerFactoryPreset {
        name: "808".into(),
        params: params.clone(),
    };
    let dir = std::env::temp_dir().join(format!("cmrt-niner-prepare-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bundle = dir.join("niner.clap");
    let json = serde_json::json!({"name": "808", "version": 2, "params": params});
    std::fs::write(&bundle, serde_json::to_vec(&json).unwrap()).unwrap();
    let reference = factory_reference(&bundle, "808").unwrap();

    assert_eq!(
        prepare_catalog_clap_patch_state(NINER_PLUGIN_ID, &bundle, &reference).unwrap(),
        niner_state_blob(&preset).unwrap()
    );
    assert!(supports_catalog_clap_plugin(NINER_PLUGIN_ID));
    let other_bundle = dir.join("other").join("niner.clap");
    for (bundle, patch, expected) in [
        (other_bundle.as_path(), reference.clone(), "InvalidData"),
        (
            bundle.as_path(),
            factory_reference(&bundle, "909").unwrap(),
            "InvalidData",
        ),
        (bundle.as_path(), dir.join("808.json"), "UnsupportedFormat"),
        (
            bundle.as_path(),
            Path::new("niner.clap/808.niner").into(),
            "InvalidPath",
        ),
    ] {
        let error = prepare_catalog_clap_patch_state(NINER_PLUGIN_ID, bundle, &patch).unwrap_err();
        assert!(format!("{error:?}").starts_with(expected), "{error:?}");
    }
    std::fs::remove_file(&bundle).unwrap();
    std::fs::remove_dir(&dir).unwrap();
}
