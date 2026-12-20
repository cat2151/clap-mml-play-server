use super::*;
use plugin_presets::nakst::{ALTITUDE, APRICOT};

#[test]
fn apricot_uses_its_native_user_folder_and_a_distinct_patch_form() {
    let profile = resolve(
        "Apricot",
        r#"
[plugins.apricot]
plugin_path = "X:/plugins/Apricot.clap"
patches_dirs = ["X:/unrelated"]
"#,
    )
    .unwrap();
    assert_eq!(profile.plugin_id.as_deref(), Some(crate::APRICOT_PLUGIN_ID));
    assert_eq!(profile.patches_dirs.unwrap(), APRICOT.preset_dirs());
    assert_eq!(
        patch_form_of(Some(crate::APRICOT_PLUGIN_ID), "X:/renamed.clap"),
        PatchForm::SynthPatch
    );
    assert_eq!(
        crate::patch_tag_of(Some(crate::APRICOT_PLUGIN_ID), "x.clap"),
        ""
    );
}

#[test]
fn altitude_reads_synthpatch_from_its_own_folder_under_its_own_tag() {
    let profile = resolve("Altitude", "").unwrap();
    assert_eq!(
        profile.plugin_path,
        if cfg!(windows) {
            r"C:\Program Files\Common Files\CLAP\Altitude.clap"
        } else {
            ""
        }
    );
    assert_eq!(
        profile.plugin_id.as_deref(),
        Some(crate::ALTITUDE_PLUGIN_ID)
    );
    assert_eq!(profile.patches_dirs.unwrap(), ALTITUDE.preset_dirs());
    assert_eq!(
        patch_form_of(Some(crate::ALTITUDE_PLUGIN_ID), "X:/renamed.clap"),
        PatchForm::SynthPatch
    );
    assert_eq!(
        crate::patch_tag_of(None, "X:/plugins/Altitude.clap"),
        crate::ALTITUDE_PATCH_TAG
    );
}
