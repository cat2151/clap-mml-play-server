use super::*;

fn test_path(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "cmrt_server_catalog_sources_{label}_{}.json",
        std::process::id()
    ))
}

fn write_cache(path: &Path, dirs: &[&str]) {
    let dirs = dirs
        .iter()
        .map(|dir| format!(r#""{dir}""#))
        .collect::<Vec<_>>()
        .join(",");
    std::fs::write(
        path,
        format!(
            r#"{{
  "format_version": 1,
  "plugins": [{{
    "name": "Sforzando",
    "plugin_path": "C:/CLAP/sforzando.clap",
    "plugin_id": "com.Plogue Art et Technologie, Inc.sforzando",
    "base": "C:/SFZ",
    "dirs": [{dirs}],
    "source_notices": ["12 files excluded"]
  }}]
}}"#
        ),
    )
    .unwrap();
}

/// レジストリから引いた現在の root。user bank はフォルダ名と違うラベルを持つ。
fn current(dirs: &[(&str, &str)]) -> PatchCatalogResolution {
    let roots = dirs
        .iter()
        .map(|(label, dir)| cmrt_server_config::PatchRoot {
            label: label.to_string(),
            dir: dir.to_string(),
        })
        .collect::<Vec<_>>();
    PatchCatalogResolution {
        dirs: roots.iter().map(|root| root.dir.clone()).collect(),
        base: cmrt_server_config::PatchBase::per_root(roots),
        ..PatchCatalogResolution::default()
    }
}

#[test]
fn loads_the_matching_sforzando_roots_and_notices_with_the_current_labels() {
    let path = test_path("ready");
    write_cache(&path, &["C:/SFZ/User", "C:/SFZ/Banks"]);
    let current = current(&[("Banks", "C:/SFZ/Banks"), ("sfz", "C:/SFZ/User")]);

    let loaded = load_sforzando_from(&path, "C:/CLAP/sforzando.clap", &current).unwrap();
    let _ = std::fs::remove_file(&path);

    assert_eq!(loaded.dirs.len(), 2);
    assert_eq!(loaded.base, current.base);
    assert_eq!(loaded.notices, ["12 files excluded"]);
    assert!(loaded.resolved_patches.is_none());
}

#[test]
fn rejects_stale_roots_without_scanning() {
    let path = test_path("stale");
    write_cache(&path, &["C:/SFZ/Old"]);

    let error = load_sforzando_from(
        &path,
        "C:/CLAP/sforzando.clap",
        &current(&[("sfz", "C:/SFZ/New")]),
    )
    .unwrap_err();
    let _ = std::fs::remove_file(&path);

    assert!(error.to_string().contains("rootと一致しません"));
}
