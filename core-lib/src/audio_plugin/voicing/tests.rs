use super::*;
use crate::PatchBase;
use cmrt_server_config::{
    ALTITUDE_PLUGIN_ID, APRICOT_PLUGIN_ID, OBXF_PLUGIN_ID, TYRELLN6_PLUGIN_ID,
    ZEBRALETTE3_PLUGIN_ID,
};

fn plugin(id: &str) -> AudioPluginInfo {
    AudioPluginInfo::new("p", "missing.clap", Some(id.into()), PatchBase::None)
}

fn voicing(id: &str, path: Option<&Path>) -> PatchVoicing {
    match plugin(id).describe_patch("patch", path).voicing {
        PatchVoicingHint::Known { voicing } => voicing,
        other => panic!("{id}: {other:?}"),
    }
}

#[test]
fn an_h2p_is_read_as_the_product_of_its_plugin() {
    let path = std::env::temp_dir().join(format!("cmrt_voicing_{}.h2p", std::process::id()));
    let mut found = Vec::new();
    for (product, mode) in [("TyrellN6", 1), ("TyrellN6", 0), ("Zebralette3", 2)] {
        std::fs::write(
            &path,
            format!("#AM={product}\n#ms=none\n#cm=VCC\nMode={mode}\n// Section for ugly\n"),
        )
        .unwrap();
        found.push([TYRELLN6_PLUGIN_ID, ZEBRALETTE3_PLUGIN_ID].map(|id| voicing(id, Some(&path))));
    }
    std::fs::remove_file(&path).unwrap();
    use PatchVoicing::{Mono, Poly, Unknown};
    assert_eq!(found, [[Mono, Unknown], [Poly, Unknown], [Unknown, Mono]]);
}

#[test]
fn a_patch_that_cannot_be_read_is_unknown_not_poly() {
    for id in [
        TYRELLN6_PLUGIN_ID,
        ZEBRALETTE3_PLUGIN_ID,
        OBXF_PLUGIN_ID,
        ALTITUDE_PLUGIN_ID,
        APRICOT_PLUGIN_ID,
    ] {
        assert_eq!(
            plugin(id).voicing_source(),
            PluginVoicingSource::CatalogMetadata,
            "{id}"
        );
        for path in [None, Some(Path::new("missing"))] {
            assert_eq!(voicing(id, path), PatchVoicing::Unknown, "{id}");
        }
    }
}
