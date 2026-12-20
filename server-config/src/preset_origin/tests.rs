use super::*;
use plugin_presets::dragonfly::DRAGONFLY_PLUGINS;

fn sfz(name: &str) -> PresetOrigin {
    PresetOrigin::SfzLibrary(name.to_string())
}

#[test]
fn surge_xt_bundles_factory_and_the_shipped_third_party_authors_only() {
    let cases = [
        ("patches_factory/Basses/Attacky.fxp", PresetOrigin::Bundled),
        ("patches_3rdparty/A.Liv/Leads/x.fxp", PresetOrigin::Bundled),
        (
            "patches_3rdparty\\Zoozither\\Pads\\x.fxp",
            PresetOrigin::Bundled,
        ),
        (
            "patches_3rdparty/ironcross32/Leads/x.fxp",
            PresetOrigin::ManuallyInstalled,
        ),
        (
            "patches_3rdparty/Someone New/x.fxp",
            PresetOrigin::ManuallyInstalled,
        ),
        ("my_patches/x.fxp", PresetOrigin::ManuallyInstalled),
        // 作者 dir 名だけで file が無い形は preset ではない。
        ("patches_3rdparty/A.Liv", PresetOrigin::ManuallyInstalled),
    ];
    for (display, expected) in cases {
        assert_eq!(
            preset_origin(SURGE_XT_PLUGIN_ID, display),
            expected,
            "{display}"
        );
    }
    assert_eq!(SURGE_BUNDLED_THIRD_PARTY_AUTHORS.len(), 32);
}

#[test]
fn dexed_bundles_the_builtin_cartridges_only() {
    let cases = [
        ("Dexed_01.syx/00 Say Again", PresetOrigin::Bundled),
        ("SynprezFM/SynprezFM_01.syx/00 Piano", PresetOrigin::Bundled),
        (
            "SynprezFM\\SynprezFM_01.syx\\00 Piano",
            PresetOrigin::Bundled,
        ),
        (
            "Dexed_cart_1.0/Foo.syx/00 X",
            PresetOrigin::ManuallyInstalled,
        ),
        ("Finetales/Fine.syx/00 X", PresetOrigin::ManuallyInstalled),
        ("Other.syx/00 X", PresetOrigin::ManuallyInstalled),
    ];
    for (display, expected) in cases {
        assert_eq!(
            preset_origin(DEXED_PLUGIN_ID, display),
            expected,
            "{display}"
        );
    }
}

#[test]
fn vaporizer2_bundles_only_the_official_files_directly_under_presets() {
    let cases = [
        ("AR Accent Arp.vvp", PresetOrigin::Bundled),
        (
            "Trupiano/AR Accent Arp.vvp",
            PresetOrigin::ManuallyInstalled,
        ),
        ("Trupiano\\Some Lead.vvp", PresetOrigin::ManuallyInstalled),
        ("Not Official.vvp", PresetOrigin::ManuallyInstalled),
    ];
    for (display, expected) in cases {
        assert_eq!(
            preset_origin(VAPORIZER2_PLUGIN_ID, display),
            expected,
            "{display}"
        );
    }
}

#[test]
fn vaporizer2_official_list_has_460_distinct_file_names() {
    let names = vaporizer2_bundled();
    assert_eq!(names.len(), 460);
    let mut sorted = names.to_vec();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), 460);
    assert!(names
        .iter()
        .all(|name| name.ends_with(".vvp") && !name.contains(['/', '\\'])));
}

#[test]
fn plugins_shipped_whole_are_bundled() {
    let cases = [
        (
            APRICOT_PLUGIN_ID,
            "Apricot.clap/patches/Factory Arps/AR Dirty Square FD.synthpatch",
        ),
        (
            ALTITUDE_PLUGIN_ID,
            "Altitude.clap/patches/Factory Basses/BA Edge.synthpatch:a",
        ),
        (JC303_PLUGIN_ID, "factory/dice_acid.json"),
        (NINER_PLUGIN_ID, "niner.clap/808.niner"),
        (
            OBXF_PLUGIN_ID,
            "ProgramData/Surge Synth Team/OB-Xf/Patches/Atmospheres/Bouncing Phaser.fxp:o",
        ),
        (SIX_SINES_PLUGIN_ID, "Bass/Bass 1.sxsnp"),
        (TYRELLN6_PLUGIN_ID, "01 Basses/Abgrund.h2p"),
        (ZEBRALETTE3_PLUGIN_ID, "1 Poly Keys/Arcturus Morph.h2p:z"),
        (
            FLOE_PLUGIN_ID,
            "Celtic Harp Factory Presets/Harp Trio.floe-preset",
        ),
    ];
    for (plugin_id, display) in cases {
        assert_eq!(
            preset_origin(plugin_id, display),
            PresetOrigin::Bundled,
            "{plugin_id}"
        );
    }
}

#[test]
fn sforzando_rows_are_grouped_by_sfz_library() {
    let cases = [
        (
            "Free Sounds/Programs/Analog Industries/CR-909/main.sfz",
            sfz("Free Sounds"),
        ),
        ("TableWarp2/Programs/x.sfz", sfz("TableWarp2")),
        (
            "sfz/Virtual-Playing-Orchestra3/Strings/violin.sfz",
            sfz("Virtual-Playing-Orchestra3"),
        ),
        ("sfz\\MelloSFZotron\\Cello.sfz", sfz("MelloSFZotron")),
        // sfz/ 直下の file は library dir を持たないので、置き場の dir 名に寄せる。
        ("sfz/loose.sfz", sfz("sfz")),
    ];
    for (display, expected) in cases {
        assert_eq!(
            preset_origin(SFORZANDO_PLUGIN_ID, display),
            expected,
            "{display}"
        );
    }
}

#[test]
fn effects_follow_the_bundled_table() {
    let cases = [
        (
            SURGE_FX_PLUGIN_ID,
            "Reverb 1/Cathedral 2.srgfx",
            PresetOrigin::Bundled,
        ),
        (
            VOYAGE_VOYAGE_PLUGIN_ID,
            "Delay/Echo.pst",
            PresetOrigin::Bundled,
        ),
        (SHU_PLUGIN_ID, "Shu.clap", PresetOrigin::Bundled),
        (
            AIRWINDOWS_CONSOLIDATED_PLUGIN_ID,
            "Airwindows Consolidated.clap",
            PresetOrigin::Bundled,
        ),
        (
            TONE3000_PLUGIN_ID,
            "Factory/0f1e.t3kpreset",
            PresetOrigin::Bundled,
        ),
        (
            TONE3000_PLUGIN_ID,
            "Factory\\0f1e.t3kpreset",
            PresetOrigin::Bundled,
        ),
        (
            TONE3000_PLUGIN_ID,
            "User/mine.t3kpreset",
            PresetOrigin::ManuallyInstalled,
        ),
        (
            TONE3000_PLUGIN_ID,
            "loose.t3kpreset",
            PresetOrigin::ManuallyInstalled,
        ),
    ];
    for (plugin_id, display, expected) in cases {
        assert_eq!(
            preset_origin(plugin_id, display),
            expected,
            "{plugin_id} {display}"
        );
    }
    for plugin in &DRAGONFLY_PLUGINS {
        assert_eq!(
            preset_origin(plugin.plugin_id, "Dragonfly Hall Reverb.clap"),
            PresetOrigin::Bundled,
            "{}",
            plugin.plugin_id
        );
    }
}

#[test]
fn unknown_plugin_is_manually_installed() {
    assert_eq!(
        preset_origin("com.example.unknown", "Factory/x.preset"),
        PresetOrigin::ManuallyInstalled
    );
}
