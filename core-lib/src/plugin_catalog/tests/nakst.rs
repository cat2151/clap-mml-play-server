use super::*;

#[test]
fn apricot_factory_and_user_references_resolve_to_the_same_kind() {
    let mut apricot = fake_kind("Apricot", PatchForm::SynthPatch, None);
    apricot.core_cfg.patch_base = PatchBase::per_root(vec![
        cmrt_server_config::PatchRoot::named_by_folder("X:/plugins/Apricot.clap"),
        cmrt_server_config::PatchRoot::named_by_folder("X:/Documents/Apricot Synthesizer/Patches"),
    ]);
    let kinds = vec![fake_kind("Surge XT", PatchForm::StateFile, None), apricot];
    let bases = PatchBases::from_kinds(&kinds);
    for (wire, expected) in [
        (
            "Apricot.clap/patches/Factory Pads/Pad.synthpatch:",
            "X:/plugins/Apricot.clap/patches/Factory Pads/Pad.synthpatch",
        ),
        (
            "Patches/User/Pad.synthpatch:",
            "X:/Documents/Apricot Synthesizer/Patches/User/Pad.synthpatch",
        ),
    ] {
        assert_eq!(kind_for_patch(&kinds, 0, Some(wire)), Ok(1));
        let resolved = bases.resolve(wire).unwrap();
        assert_eq!(
            Path::new(parse_patch_wire(&resolved).unwrap().path),
            Path::new(expected)
        );
    }
    assert!(kind_for_patch(&kinds[..1], 0, Some("Patches/Pad.synthpatch:")).is_err());
}

/// Apricot と Altitude は同じ `.synthpatch` を読む。タグで所有者と基点が分かれる。
#[test]
fn the_tag_splits_synthpatch_between_apricot_and_altitude() {
    let mut apricot = fake_kind("Apricot", PatchForm::SynthPatch, None);
    apricot.core_cfg.patch_base = PatchBase::per_root(vec![
        cmrt_server_config::PatchRoot::named_by_folder("X:/plugins/Apricot.clap"),
        cmrt_server_config::PatchRoot::named_by_folder("X:/Documents/Apricot Synthesizer/Patches"),
    ]);
    let mut altitude = fake_kind("Altitude", PatchForm::SynthPatch, None);
    altitude.patch_tag = cmrt_server_config::ALTITUDE_PATCH_TAG;
    altitude.core_cfg.patch_base = PatchBase::per_root(vec![
        cmrt_server_config::PatchRoot::named_by_folder("X:/plugins/Altitude.clap"),
        cmrt_server_config::PatchRoot::named_by_folder("X:/Documents/Altitude Synthesizer/Patches"),
    ]);
    let kinds = vec![
        fake_kind("Surge XT", PatchForm::StateFile, None),
        apricot,
        altitude,
    ];
    let bases = PatchBases::from_kinds(&kinds);
    for (wire, kind, expected) in [
        (
            "Altitude.clap/patches/Factory Basses/BA Edge.synthpatch:a",
            2,
            "X:/plugins/Altitude.clap/patches/Factory Basses/BA Edge.synthpatch",
        ),
        (
            "Patches/User/Pad.synthpatch:a",
            2,
            "X:/Documents/Altitude Synthesizer/Patches/User/Pad.synthpatch",
        ),
        (
            "Patches/User/Pad.synthpatch:",
            1,
            "X:/Documents/Apricot Synthesizer/Patches/User/Pad.synthpatch",
        ),
    ] {
        assert_eq!(kind_for_patch(&kinds, 0, Some(wire)), Ok(kind), "{wire}");
        let resolved = bases.resolve(wire).unwrap();
        let parsed = parse_patch_wire(&resolved).unwrap();
        assert_eq!(parsed.tag, kinds[kind].patch_tag);
        assert_eq!(Path::new(parsed.path), Path::new(expected));
    }
}
