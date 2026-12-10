use super::*;

fn niner_kind(bundle: &str) -> PluginKind {
    let mut niner = fake_kind("Niner", PatchForm::NinerPreset, None);
    niner.core_cfg.patch_base =
        PatchBase::per_root(vec![cmrt_server_config::PatchRoot::named_by_folder(bundle)]);
    niner
}

#[test]
fn niner_factory_references_route_to_niner_and_resolve_under_its_bundle() {
    let kinds = vec![
        fake_kind("Surge XT", PatchForm::StateFile, None),
        niner_kind("X:/plugins/niner.clap"),
    ];
    let wire = "niner.clap/Clean Sub.niner:";
    assert_eq!(kind_for_patch(&kinds, 0, Some(wire)), Ok(1));
    let resolved = PatchBases::from_kinds(&kinds).resolve(wire).unwrap();
    assert_eq!(
        Path::new(parse_patch_wire(&resolved).unwrap().path),
        Path::new("X:/plugins/niner.clap/Clean Sub.niner")
    );
    // 既定所有者は空タグだけで書く。
    assert!(kind_for_patch(&kinds, 0, Some("niner.clap/808.niner:n")).is_err());
}

/// 本体が無いと種別一覧に載らず、保存済みの参照は「インストールされていない」で止まる。
#[test]
fn without_the_bundle_niner_references_are_reported_as_not_installed() {
    let cfg = ServerConfig::from_toml_str(
        r#"
output_midi = "output.mid"
output_wav = "output.wav"
sample_rate = 48000
buffer_size = 512

[plugins.Niner]
plugin_path = "X:/nowhere/niner.clap"
"#,
    )
    .unwrap();
    let kinds = plugin_kinds(&cfg, &CoreConfig::default());
    assert!(kinds
        .iter()
        .all(|kind| kind.patch_form != PatchForm::NinerPreset));
    let error = kind_for_patch(&kinds, 0, Some("niner.clap/808.niner:")).unwrap_err();
    assert!(error.contains("インストールされていない"), "{error}");
}
