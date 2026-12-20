use super::*;

#[test]
fn virtual_factory_reference_retains_the_exact_load_key() {
    let path =
        Path::new("X:/plugins/Apricot.clap/patches/Factory Pads/PD Elder's Wisdom.synthpatch");
    let (bundle, key) = factory_patch(path).unwrap();
    assert_eq!(bundle, Path::new("X:/plugins/Apricot.clap"));
    assert_eq!(key, "patches/Factory Pads/PD Elder's Wisdom.synthpatch");
    assert!(factory_patch(Path::new("X:/user/Pads/Voice.synthpatch")).is_none());
    for key in [
        "patches/../escape.synthpatch",
        "patches//empty.synthpatch",
        "patches/X:/bad.synthpatch",
        "other/Voice.synthpatch",
        "patches/Voice.fxp",
    ] {
        assert!(!valid_factory_key(key), "{key}");
    }
}

#[test]
fn explicit_plugin_identity_takes_precedence_over_filename() {
    assert!(is_apricot(Some(APRICOT_PLUGIN_ID), "X:/renamed.clap"));
    assert!(is_apricot(None, "X:/Apricot.clap"));
    assert!(!is_apricot(Some("other"), "X:/Apricot.clap"));
    assert_eq!(
        nakst_synth_of(Some(ALTITUDE_PLUGIN_ID), "X:/Apricot.clap"),
        Some(&ALTITUDE)
    );
    assert_eq!(nakst_synth_of(None, "X:/Altitude.clap"), Some(&ALTITUDE));
    assert_eq!(nakst_synth_of(Some("other"), "X:/Altitude.clap"), None);
}

#[test]
fn each_product_keeps_its_own_user_folder() {
    for synth in NAKST_SYNTHS {
        for dir in synth.preset_dirs() {
            assert!(
                Path::new(&dir).ends_with(Path::new(synth.documents_folder).join("Patches")),
                "{dir}"
            );
        }
    }
}
