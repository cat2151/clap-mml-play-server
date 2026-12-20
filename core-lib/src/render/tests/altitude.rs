//! 実 Altitude。GUI・音声デバイスを開かず catalog → 選択 → state 復元を通す。
//! Apricot と同じ `.synthpatch` を読むので、wire は Altitude のタグ付きで書く。
use super::*;
use cmrt_server_config::{ALTITUDE_PATCH_TAG, ALTITUDE_PLUGIN_ID};

fn altitude_wire(path: &std::path::Path) -> String {
    format!("{}:{ALTITUDE_PATCH_TAG}", path.to_str().unwrap())
}

fn catalog() -> (crate::AudioPluginInfo, Vec<std::path::PathBuf>) {
    let path = plugin_path("CMRT_TEST_ALTITUDE_CLAP");
    let source = cmrt_server_config::resolve_patch_catalog(Some(ALTITUDE_PLUGIN_ID), &path, None);
    assert!(source.source_error.is_none(), "{source:?}");
    let info = crate::AudioPluginInfo::new(
        "Altitude",
        path,
        Some(ALTITUDE_PLUGIN_ID.into()),
        source.base,
    );
    (info, source.resolved_patches.unwrap())
}

fn renderer(info: &crate::AudioPluginInfo, patch: Option<&std::path::Path>) -> RealtimeRenderer {
    let entry = load_entry(&info.plugin_path).unwrap();
    RealtimeRenderer::new(
        &CoreConfig {
            patch_path: patch.map(altitude_wire),
            ..test_config_with_plugin_id(ALTITUDE_PLUGIN_ID)
        },
        &entry,
    )
    .unwrap()
}

fn find<'a>(patches: &'a [std::path::PathBuf], name: &str) -> &'a std::path::Path {
    patches
        .iter()
        .find(|p| p.to_string_lossy().contains(name))
        .unwrap_or_else(|| panic!("{name} が catalog に無い"))
}

#[test]
#[ignore = "実 Altitude CLAP が必要"]
fn factory_load_switch_render_and_catalog_state_restore() {
    let (info, patches) = catalog();
    eprintln!("Altitude factory+user: {}", patches.len());
    let a = find(&patches, "BA Edge");
    let b = find(&patches, "/LD ");
    let started = std::time::Instant::now();
    let mut instance = renderer(&info, Some(a));
    eprintln!("instance + factory load: {:?}", started.elapsed());
    let state_a = save_plugin_state(instance.plugin_instance_mut()).unwrap();
    let started = std::time::Instant::now();
    instance.set_patch(Some(&altitude_wire(b))).unwrap();
    eprintln!("switch: {:?}", started.elapsed());
    let state_b = save_plugin_state(instance.plugin_instance_mut()).unwrap();
    assert_ne!(state_a, state_b, "音色が切り替わっていない");
    let samples = render_live_note(&mut instance);
    eprintln!("peak: {}", peak(&samples));
    assert!(peak(&samples) > 0.001, "無音");
    assert!(samples.iter().all(|s| s.is_finite()));

    let prepared = crate::patch_state_prepare::prepare_catalog_clap_patch_state(
        ALTITUDE_PLUGIN_ID,
        std::path::Path::new(&info.plugin_path),
        a,
    )
    .unwrap();
    let mut restored = renderer(&info, None);
    load_plugin_state(restored.plugin_instance_mut(), &prepared).unwrap();
    assert_eq!(
        save_plugin_state(restored.plugin_instance_mut()).unwrap(),
        state_a
    );
    restored.set_patch(Some(&altitude_wire(b))).unwrap();
    assert_eq!(
        save_plugin_state(restored.plugin_instance_mut()).unwrap(),
        state_b
    );
    // 空タグの `.synthpatch` は Apricot 宛て。Altitude の instance は受け取らない。
    assert!(restored
        .set_patch(Some(&wire(a.to_str().unwrap())))
        .is_err());
    let missing =
        std::path::Path::new(&info.plugin_path).join("patches/Factory Basses/Missing.synthpatch");
    assert!(restored.set_patch(Some(&altitude_wire(&missing))).is_err());
}

#[test]
#[ignore = "実 Altitude CLAP が必要"]
fn every_factory_patch_routes_and_changes_state() {
    let (info, patches) = catalog();
    let mut instance = renderer(&info, None);
    let apricot = crate::AudioPluginInfo::new(
        "Apricot",
        "X:/plugins/Apricot.clap",
        Some(cmrt_server_config::APRICOT_PLUGIN_ID.into()),
        crate::PatchBase::per_root(vec![cmrt_server_config::PatchRoot::named_by_folder(
            "X:/plugins/Apricot.clap",
        )]),
    );
    let catalog = crate::AudioPluginCatalog::new(vec![apricot, info.clone()]);
    let mut states = std::collections::HashSet::new();
    let started = std::time::Instant::now();
    for patch in &patches {
        // catalog の表示名は非空タグを残す（TUI の一覧と同じ形）。
        let path_display = info.patch_base.display(patch);
        let display = format!("{path_display}:{ALTITUDE_PATCH_TAG}");
        assert_eq!(
            catalog.route_patch(&display).unwrap().name,
            "Altitude",
            "{display}"
        );
        assert_eq!(
            std::path::Path::new(&info.patch_base.resolve(&path_display)),
            patch
        );
        assert!(info
            .describe_patch(&display, Some(patch))
            .selector_category
            .is_some());
        instance.set_patch(Some(&altitude_wire(patch))).unwrap();
        let state = save_plugin_state(instance.plugin_instance_mut()).unwrap();
        let expected_name = patch.file_stem().unwrap().to_str().unwrap().as_bytes();
        assert!(
            state
                .windows(expected_name.len())
                .any(|part| part == expected_name),
            "{} の名前が state に反映されていない",
            patch.display()
        );
        states.insert(state);
    }
    eprintln!(
        "{} patches switched in {:?}",
        patches.len(),
        started.elapsed()
    );
    assert_eq!(states.len(), patches.len(), "選択が反映されない音色がある");
}

mod routing;
