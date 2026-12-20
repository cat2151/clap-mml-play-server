//! catalog に載せる mono / poly と、実 plugin の factory 音色の照合。
use crate::{AudioPluginInfo, PatchVoicing, PatchVoicingHint};

/// TUI の catalog 構築と同じく、表示名だけを渡して全音色を読む。
fn factory_voicings(name: &str) -> std::collections::BTreeMap<String, PatchVoicing> {
    let profile = cmrt_server_config::builtin_plugin_profiles()
        .remove(name)
        .unwrap();
    let configured = cmrt_server_config::ServerConfig::load()
        .expect("config.toml が読めること")
        .patch_dirs_of(name);
    let source = cmrt_server_config::resolve_patch_catalog(
        profile.plugin_id.as_deref(),
        &profile.plugin_path,
        Some(&configured),
    );
    let patches = source.resolved_patches.unwrap_or_else(|| {
        source
            .dirs
            .iter()
            .flat_map(|dir| crate::collect_patches(dir).unwrap())
            .collect()
    });
    let info = AudioPluginInfo::new(name, profile.plugin_path, profile.plugin_id, source.base);
    patches
        .iter()
        .map(|patch| {
            let display = info.patch_base.display(patch);
            let PatchVoicingHint::Known { voicing } = info.describe_patch(&display, None).voicing
            else {
                panic!("{name}: catalog に載らない");
            };
            (display, voicing)
        })
        .collect()
}

#[test]
#[ignore = "実 plugin 6 つと音色置き場が要る"]
fn every_factory_patch_has_the_expected_voicing() {
    for (name, total, mono) in [
        ("TyrellN6", 669, 248),
        ("Zebralette3", 382, 85),
        ("OB-Xf", 488, 105),
        ("Altitude", 449, 103),
        ("Apricot", 90, 17),
        ("JC303", 18, 18),
    ] {
        let started = std::time::Instant::now();
        let voicings = factory_voicings(name);
        eprintln!(
            "{name}: {} patches in {:?}",
            voicings.len(),
            started.elapsed()
        );
        let count = |wanted| voicings.values().filter(|v| **v == wanted).count();
        assert_eq!(voicings.len(), total, "{name}");
        assert_eq!(count(PatchVoicing::Mono), mono, "{name}");
        assert_eq!(count(PatchVoicing::Unknown), 0, "{name}");
    }
}
