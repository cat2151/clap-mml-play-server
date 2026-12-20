//! 音色から読んだ CC1 の接続と、実 Vaporizer2・Six Sines の音の照合。

use std::path::{Path, PathBuf};

use super::*;
use crate::six_sines::SIX_SINES_PLUGIN_ID;
use crate::vvp::{vvp_state_blob, VAPORIZER2_PLUGIN_ID};
use crate::{
    ensure_default_vaporizer2_mod_wheel, Cc1Reach, SixSinesPatch, VvpPatch,
    SIX_SINES_VERIFIED_VERSION, VAPORIZER2_VERIFIED_VERSION,
};

struct Synth {
    id: &'static str,
    version: &'static str,
    entry: PluginEntry,
    root: PathBuf,
    reach: fn(&Path) -> anyhow::Result<Cc1Reach>,
    state: fn(Vec<u8>) -> Vec<u8>,
}

fn entry_of(profile: &str) -> PluginEntry {
    let profile = cmrt_server_config::builtin_plugin_profiles()
        .remove(profile)
        .unwrap();
    load_entry(&profile.plugin_path).unwrap()
}

fn vaporizer2() -> Synth {
    ensure_default_vaporizer2_mod_wheel().unwrap();
    let cfg = cmrt_server_config::ServerConfig::load().expect("config.toml が読めること");
    let root = cfg.patch_dirs_of("Vaporizer2").into_iter().next();
    Synth {
        id: VAPORIZER2_PLUGIN_ID,
        version: VAPORIZER2_VERIFIED_VERSION,
        entry: entry_of("Vaporizer2"),
        root: root.expect("registry の InstallPath が読めない").into(),
        reach: |path| VvpPatch::read(path)?.cc1(),
        state: |xml| vvp_state_blob(&xml),
    }
}

fn six_sines() -> Synth {
    Synth {
        id: SIX_SINES_PLUGIN_ID,
        version: SIX_SINES_VERIFIED_VERSION,
        entry: entry_of("Six Sines"),
        root: cmrt_server_config::six_sines_factory_dir().expect("音色置き場が決まらない"),
        reach: |path| SixSinesPatch::parse(&std::fs::read(path)?)?.cc1(),
        state: |xml| xml,
    }
}

impl Synth {
    fn assert_counts(&self, expected: [usize; 4]) {
        let descriptor = select_descriptor(&self.entry, Some(self.id)).unwrap();
        assert_eq!(descriptor.version, self.version);
        let mut counts = [0; 4];
        for path in crate::collect_patches(&self.root.to_string_lossy()).unwrap() {
            let reach =
                (self.reach)(&path).unwrap_or_else(|error| panic!("{}: {error:#}", path.display()));
            counts[match reach {
                Cc1Reach::Unconnected => 0,
                Cc1Reach::NonPitch => 1,
                Cc1Reach::Vibrato => 2,
                Cc1Reach::FixedPitch => 3,
            }] += 1;
        }
        assert_eq!(counts, expected);
    }

    fn assert_pitch_follows(&self, patches: &[(&str, Cc1Reach)]) {
        for &(patch, expected) in patches {
            let path = self.root.join(patch);
            assert_eq!((self.reach)(&path).unwrap(), expected, "{patch}");
            let state = (self.state)(std::fs::read(&path).unwrap());
            cc1_pitch::assert_pitch_follows(patch, self.id, &self.entry, &state, expected);
        }
    }
}

#[test]
#[ignore = "実 Vaporizer2 CLAP と音色置き場が要る"]
fn every_vaporizer2_patch_has_the_expected_cc1_reach() {
    vaporizer2().assert_counts([622, 263, 0, 15]);
}

#[test]
#[ignore = "実 Six Sines CLAP と取得済みの factory 音色が要る"]
fn every_six_sines_patch_has_the_expected_cc1_reach() {
    six_sines().assert_counts([184, 13, 17, 2]);
}

#[test]
#[ignore = "実 Vaporizer2 CLAP と音色置き場が要る"]
fn cc1_moves_the_vaporizer2_pitch_only_where_the_connection_says_so() {
    vaporizer2().assert_pitch_follows(&[
        ("RI Simple Sweep.vvp", Cc1Reach::FixedPitch),
        ("SY Scary Synth 001.vvp", Cc1Reach::FixedPitch),
        ("SY Smoothed Form 01.vvp", Cc1Reach::NonPitch),
        ("LD 303 Vaporizer BQF LPF.vvp", Cc1Reach::NonPitch),
        ("BA 5th Bass 2.vvp", Cc1Reach::Unconnected),
    ]);
}

#[test]
#[ignore = "実 Six Sines CLAP と取得済みの factory 音色が要る"]
fn cc1_moves_the_six_sines_pitch_only_where_the_connection_says_so() {
    six_sines().assert_pitch_follows(&[
        ("Bass/Classic 4op Bass.sxsnp", Cc1Reach::Vibrato),
        ("Leads/Rounded Sync.sxsnp", Cc1Reach::Vibrato),
        ("Keys/Dodge This.sxsnp", Cc1Reach::NonPitch),
        ("Bass/Rikos 5 Remix CS 15 Bass.sxsnp", Cc1Reach::Unconnected),
    ]);
}

/// factory で CC1 が周波数に直結する音色は、CC1 を動かさなくても音程が揃わない。
/// 揃う音色の接続を 1 行だけ差し替えて測る。
#[test]
#[ignore = "実 Six Sines CLAP と取得済みの factory 音色が要る"]
fn cc1_on_a_six_sines_frequency_moves_the_pitch() {
    let synth = six_sines();
    let patch = "Bass/Classic 4op Bass.sxsnp";
    let xml = std::fs::read_to_string(synth.root.join(patch)).unwrap();
    let with = |changes: &[(u32, f64)]| {
        let mut xml = xml.replace("v=\"201.000000\"", "v=\"0.000000\"");
        for (id, value) in changes {
            let key = format!("<p id=\"{id}\" v=\"");
            let (before, after) = xml.split_once(&key).unwrap();
            let (_, after) = after.split_once('"').unwrap();
            xml = format!("{before}{key}{value:.6}\"{after}");
        }
        xml
    };
    let modulator = (0..6)
        .find(|op| {
            let is_on = |id: u32| xml.contains(&format!("<p id=\"{id}\" v=\"1.000000\""));
            is_on(1501 + 250 * op) && !is_on(20001 + 100 * op)
        })
        .map(|op| 1500 + 250 * op)
        .expect("変調だけの Op がある");
    for (name, changes, expected) in [
        ("なし", vec![], Cc1Reach::Unconnected),
        (
            "Main Tune",
            vec![(50100, 201.0), (50101, 0.5), (50200, 10.0)],
            Cc1Reach::FixedPitch,
        ),
        (
            "変調だけの Op の比率",
            vec![
                (modulator + 150, 201.0),
                (modulator + 151, 0.1),
                (modulator + 160, 10.0),
            ],
            Cc1Reach::FixedPitch,
        ),
    ] {
        let state = with(&changes).into_bytes();
        let reach = SixSinesPatch::parse(&state).unwrap().cc1().unwrap();
        assert_eq!(reach, expected, "{name}");
        cc1_pitch::assert_pitch_follows(name, synth.id, &synth.entry, &state, expected);
    }
}

/// CC1 が matrix の外から音に届かないこと。どれも、matrix につながったままなら CC1 で音が変わる。
#[test]
#[ignore = "実 Vaporizer2 CLAP と音色置き場が要る"]
fn cc1_reaches_the_vaporizer2_sound_only_through_the_matrix() {
    let synth = vaporizer2();
    for patch in [
        "BA Melodic Techno Bass.vvp",
        "LD Phazed Saw.vvp",
        "LD Phazed Square.vvp",
        "PD Descent To Gaia.vvp",
        "SY Brassy Synth Lead.vvp",
        "SY Pad Formants.vvp",
    ] {
        let mut xml = String::from_utf8(std::fs::read(synth.root.join(patch)).unwrap()).unwrap();
        let moved = |xml: &str| {
            let state = vvp_state_blob(xml.as_bytes());
            let [control, moved] = cc1_pitch::control_and_moved(synth.id, &synth.entry, &state);
            assert!(control < 0.1, "{patch}: 対照が揃わない");
            moved
        };
        assert!(moved(&xml) > 10.0, "{patch}");
        for source in ["ModWheel", "CustomModulator1"] {
            xml = xml.replace(&format!("text=\"{source}\""), "text=\"---\"");
        }
        assert!(moved(&xml) < 0.1, "{patch}");
    }
}
