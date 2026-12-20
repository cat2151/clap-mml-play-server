//! `.h2p` から読んだ CC1 の接続と、実 TyrellN6・Zebralette3 の音の照合。
//!
//! plugin と音色置き場は、[`super::tyrelln6`]・[`super::zebralette3`] と同じ経路で取る。

use std::path::PathBuf;

use super::*;
use crate::{Cc1Reach, H2pPatch, H2P_VERIFIED_VERSION};
use cmrt_server_config::U_HE_PRODUCTS;

fn installed(product: &str) -> (PluginEntry, PathBuf) {
    let cfg = cmrt_server_config::ServerConfig::load().expect("config.toml が読めること");
    let root = cfg.patch_dirs_of(product).into_iter().next();
    let path = cmrt_server_config::builtin_plugin_profiles()
        .remove(product)
        .unwrap()
        .plugin_path;
    (
        load_entry(&path).unwrap(),
        PathBuf::from(root.expect("registry の DataPath が読めない")),
    )
}

fn read(product: &str, path: &std::path::Path) -> H2pPatch {
    H2pPatch::parse(product, &std::fs::read(path).unwrap())
        .unwrap_or_else(|error| panic!("{}: {error:#}", path.display()))
}

#[test]
#[ignore = "実 TyrellN6・Zebralette3 CLAP と音色置き場が要る"]
fn every_factory_patch_has_the_expected_cc1_reach() {
    for (product, expected) in [
        ("TyrellN6", [29, 453, 97, 90]),
        ("Zebralette3", [21, 256, 85, 20]),
    ] {
        let (entry, root) = installed(product);
        let descriptor = select_descriptor(&entry, None).unwrap();
        assert_eq!(descriptor.version, H2P_VERIFIED_VERSION, "{product}");
        let reaches: Vec<_> = crate::collect_patches(&root.to_string_lossy())
            .unwrap()
            .iter()
            .map(|path| {
                read(product, path)
                    .cc1()
                    .unwrap_or_else(|error| panic!("{}: {error:#}", path.display()))
            })
            .collect();
        let counts = [
            Cc1Reach::Unconnected,
            Cc1Reach::NonPitch,
            Cc1Reach::Vibrato,
            Cc1Reach::FixedPitch,
        ]
        .map(|reach| reaches.iter().filter(|found| **found == reach).count());
        assert_eq!(counts, expected, "{product}");
    }
}

#[test]
#[ignore = "実 TyrellN6・Zebralette3 CLAP と音色置き場が要る"]
fn cc1_moves_the_pitch_only_where_the_connection_says_so() {
    for (product, patches) in [
        (
            "TyrellN6",
            [
                ("02 Leads/Sucker.h2p", Cc1Reach::FixedPitch),
                ("06 Pads/Midair Pad.h2p", Cc1Reach::FixedPitch),
                ("03 Polysynths/Syrens.h2p", Cc1Reach::FixedPitch),
                ("01 Basses/FuNkY dUcK.h2p", Cc1Reach::Vibrato),
                ("06 Pads/Airy Pad.h2p", Cc1Reach::NonPitch),
                ("01 Basses/Juno Skritch.h2p", Cc1Reach::NonPitch),
            ]
            .as_slice(),
        ),
        (
            "Zebralette3",
            &[
                ("5 Basses/Kevs Currywurst.h2p", Cc1Reach::Vibrato),
                ("5 Basses/Double Bend Wasp.h2p", Cc1Reach::FixedPitch),
                ("3 Leads/CS01 Purity.h2p", Cc1Reach::NonPitch),
                ("3 Leads/Flute Breath.h2p", Cc1Reach::NonPitch),
            ],
        ),
    ] {
        let (entry, root) = installed(product);
        let id = U_HE_PRODUCTS
            .iter()
            .find(|known| known.product == product)
            .unwrap()
            .plugin_id;
        for &(patch, expected) in patches {
            let path = root.join(patch);
            assert_eq!(read(product, &path).cc1().unwrap(), expected, "{patch}");
            let state = std::fs::read(&path).unwrap();
            cc1_pitch::assert_pitch_follows(patch, id, &entry, &state, expected);
        }
    }
}
