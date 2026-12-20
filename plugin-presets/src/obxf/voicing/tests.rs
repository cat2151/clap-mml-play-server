use super::*;
use crate::obxf::state_tests::fxp;

const OLD: &str = "2025-11-14";
const NEW: &str = "2025-12-13";

fn is_mono(version: &str, polyphony: &str, unison: &str, unison_voices: &str) -> bool {
    obxf_is_mono(&fxp(&format!(
        r#"<OB-Xf ob-xf_version="{version}" Polyphony="{polyphony}" Unison="{unison}" UnisonVoices="{unison_voices}"/>"#
    )))
    .unwrap()
}

/// 値は factory 音色のまま。
#[test]
fn one_voice_or_a_unison_that_takes_every_voice_is_mono() {
    for (name, version, polyphony, unison, unison_voices, mono) in [
        ("Sim Kick", NEW, "0.0", "0.0", "0.0", true),
        (
            "Rapider",
            NEW,
            "0.03225806355476379",
            "1.0",
            "0.03225806355476379",
            true,
        ),
        (
            "Hit It",
            NEW,
            "0.2258064448833466",
            "1.0",
            "0.2258064448833466",
            true,
        ),
        (
            "unison が off",
            NEW,
            "0.2258064448833466",
            "0.004999999888241291",
            "1.0",
            false,
        ),
        (
            "voice が余る",
            NEW,
            "0.2258064448833466",
            "1.0",
            "0.1935483813285828",
            false,
        ),
    ] {
        let found = is_mono(version, polyphony, unison, unison_voices);
        assert_eq!(found, mono, "{name}");
    }
}

#[test]
fn old_patches_count_unison_voices_up_to_eight() {
    for (name, polyphony, unison_voices, mono) in [
        ("Below", "0.2258064448833466", "0.9950000047683716", true),
        (
            "Stealth Bass",
            "0.03225806355476379",
            "0.1428571492433548",
            true,
        ),
        ("Ephur", "0.3548386991024017", "0.4285714328289032", false),
        ("Early Piano", "1.0", "0.9949999451637268", false),
    ] {
        assert_eq!(
            is_mono(OLD, polyphony, "1.0", unison_voices),
            mono,
            "{name}"
        );
    }
    assert!(is_mono(NEW, "1.0", "1.0", "0.9949999451637268"));
}

#[test]
fn a_program_without_the_voice_settings_is_an_error() {
    assert!(obxf_is_mono(&fxp(r#"<OB-Xf ob-xf_version="2025-12-13"/>"#)).is_err());
    assert!(obxf_is_mono(b"not an fxp").is_err());
}
