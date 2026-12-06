use super::*;
use std::path::Path;

fn test_bases() -> PatchBases {
    PatchBases::from_all_bases(
        Some("/patches"),
        Some("/cartridges"),
        Some("/vvp"),
        Some("/floe"),
        Some("/sfz"),
    )
}

#[test]
fn resolve_live_patch_uses_root_only_for_relative_paths() {
    let relative = resolve_live_patch(Some("Keys/Piano.fxp:".into()), &test_bases())
        .unwrap()
        .unwrap();
    assert_eq!(
        relative,
        Path::new("/patches")
            .join("Keys/Piano.fxp")
            .to_string_lossy()
            + ":"
    );
    assert_eq!(
        resolve_live_patch(Some("  ".into()), &test_bases()).unwrap(),
        None
    );
}

/// 音色置き場はプラグインごとに別の場所なので、cartridge の相対パスを Surge の
/// 音色置き場へ join してしまうと存在しないファイルを指す。
#[test]
fn resolve_live_patch_picks_the_base_that_matches_the_patch_form() {
    let cartridge = resolve_live_patch(Some("Dexed_01.syx/00 Say Again.:".into()), &test_bases())
        .unwrap()
        .unwrap();

    assert_eq!(
        cartridge,
        Path::new("/cartridges")
            .join("Dexed_01.syx/00 Say Again.")
            .to_string_lossy()
            + ":"
    );
    let floe = resolve_live_patch(Some("Taiko/Taiko Beat.floe-preset:".into()), &test_bases())
        .unwrap()
        .unwrap();
    assert_eq!(
        floe,
        Path::new("/floe")
            .join("Taiko/Taiko Beat.floe-preset")
            .to_string_lossy()
            + ":"
    );
}

#[test]
fn configured_live_instance_count_rejects_higher_ids() {
    assert!(validate_live_instance_id(3, 4).is_ok());
    let error = validate_live_instance_id(4, 4).unwrap_err();
    assert!(error.to_string().contains("configured live range 0..4"));
}

#[test]
fn live_instance_state_matches_configured_count() {
    assert_eq!(runtime::new_live_instances(4).len(), 4);
}

/// Sforzando の音色置き場は別ドライブにまたがりうるので、置き場ごとの基点で解決する。
#[test]
fn resolve_live_patch_resolves_sforzando_patch_under_its_own_root() {
    let (table_warp, sfz) = if cfg!(windows) {
        (r"C:\Plogue\TableWarp2", r"D:\libs\sfz")
    } else {
        ("/c/Plogue/TableWarp2", "/d/libs/sfz")
    };
    let sforzando = cmrt_core::PluginKind {
        key: cmrt_core::PluginKey::from_identity(None, "sforzando.clap"),
        name: "Sforzando".to_string(),
        plugin_path: "sforzando.clap".to_string(),
        patch_form: cmrt_server_config::PatchForm::Sfz,
        patch_tag: "",
        core_cfg: cmrt_core::CoreConfig {
            patch_base: cmrt_core::PatchBase::per_root(vec![
                cmrt_server_config::PatchRoot::named_by_folder(table_warp),
                cmrt_server_config::PatchRoot::named_by_folder(sfz),
            ]),
            ..Default::default()
        },
    };
    let bases = PatchBases::from_kinds(&[sforzando]);

    let resolved = resolve_live_patch(Some("TableWarp2/Programs/TableWarp2.sfz:".into()), &bases)
        .unwrap()
        .unwrap();
    let user_bank = resolve_live_patch(Some("sfz/VSCO/Harp.sfz:".into()), &bases)
        .unwrap()
        .unwrap();

    assert_eq!(
        resolved,
        Path::new(table_warp)
            .join("Programs")
            .join("TableWarp2.sfz")
            .to_string_lossy()
            + ":"
    );
    assert_eq!(
        user_bank,
        Path::new(sfz)
            .join("VSCO")
            .join("Harp.sfz")
            .to_string_lossy()
            + ":"
    );
}

#[test]
fn resolve_live_patch_rejects_an_untagged_patch() {
    let error = resolve_live_patch(Some("Keys/Piano.fxp".into()), &test_bases()).unwrap_err();

    assert!(error.to_string().contains("旧形式"), "{error}");
}
