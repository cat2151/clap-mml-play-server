use std::path::PathBuf;

use super::*;

/// 部位が決まっている factory 音色（本体の一覧の順）。
const FACTORY: [(&str, &str); 14] = [
    ("Clean Sub", "kick"),
    ("Punchy Techno", "kick"),
    ("909-ish", "kick"),
    ("808", "kick"),
    ("909", "kick"),
    ("hh", "hi-hat"),
    ("Init", "kick"),
    ("overdose", "kick"),
    ("psy", "kick"),
    ("sd1", "snare"),
    ("sd2", "snare"),
    ("tight", "kick"),
    ("clap", "percussion"),
    ("niner", "kick"),
];

fn fixture_bundle(names: &[&str]) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "server-config-niner-{}-{}",
        std::process::id(),
        names.len()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut binary = b"\x00MZ".to_vec();
    for name in names {
        binary.extend_from_slice(
            format!(r#"{{"name":"{name}","version":2,"params":{{"decay_ms":100.0}}}}"#).as_bytes(),
        );
    }
    let bundle = dir.join("niner.clap");
    std::fs::write(&bundle, binary).unwrap();
    (dir, bundle)
}

fn assert_resolves_back(resolution: &crate::PatchCatalogResolution, bundle: &str) {
    let startup = roots(bundle);
    assert_eq!(resolution.base, startup.base);
    for patch in resolution.resolved_patches.as_ref().unwrap() {
        let display = resolution.base.display(patch);
        assert!(display.starts_with("niner.clap/"), "{display}");
        assert_eq!(Path::new(&startup.base.resolve(&display)), patch);
    }
}

#[test]
fn every_factory_preset_becomes_a_reference_under_the_bundle() {
    let (dir, bundle) = fixture_bundle(&["808", "hh"]);
    let bundle_text = bundle.to_str().unwrap();
    let resolution = resolve(bundle_text);
    assert_eq!(resolution.source_error, None);
    assert_eq!(resolution.dirs, [bundle_text]);
    let displays: Vec<String> = resolution
        .resolved_patches
        .iter()
        .flatten()
        .map(|patch| resolution.base.display(patch))
        .collect();
    assert_eq!(displays, ["niner.clap/808.niner", "niner.clap/hh.niner"]);
    assert_resolves_back(&resolution, bundle_text);
    std::fs::remove_file(&bundle).unwrap();
    std::fs::remove_dir(&dir).unwrap();
}

#[test]
fn a_missing_bundle_lists_nothing_but_keeps_the_base() {
    let missing = "X:/nowhere/niner.clap";
    let resolution = resolve(missing);
    assert!(resolution.source_error.is_some());
    assert!(resolution.dirs.is_empty());
    assert_eq!(resolution.resolved_patches, Some(Vec::new()));
    assert_eq!(resolution.base, roots(missing).base);
    assert_eq!(
        resolution.base.resolve("niner.clap/808.niner"),
        Path::new(missing).join("808.niner").to_string_lossy()
    );
}

#[test]
#[ignore = "実 Niner CLAP が要る"]
fn the_installed_bundle_lists_every_factory_preset_with_its_part() {
    let bundle = std::env::var("CMRT_TEST_NINER_CLAP").unwrap();
    let resolution = crate::resolve_patch_catalog(Some(crate::NINER_PLUGIN_ID), &bundle, None);
    assert_eq!(resolution.source_error, None);
    assert!(resolution.notices.is_empty(), "{:?}", resolution.notices);
    let found: Vec<(String, Option<&str>)> = resolution
        .resolved_patches
        .iter()
        .flatten()
        .map(|patch| {
            let (_, name) = niner::factory_preset_of(patch).unwrap();
            (name.to_string(), niner::factory_part(name))
        })
        .collect();
    let expected: Vec<(String, Option<&str>)> = FACTORY
        .iter()
        .map(|(name, part)| (name.to_string(), Some(*part)))
        .collect();
    assert_eq!(found, expected);
    assert_resolves_back(&resolution, &bundle);
    let roots = crate::resolve_patch_catalog_roots(Some(crate::NINER_PLUGIN_ID), &bundle, None);
    assert_eq!(roots.resolved_patches, None);
    assert_eq!(roots.base, resolution.base);
}
