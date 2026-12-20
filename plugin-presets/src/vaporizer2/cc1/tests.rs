use super::*;
use Cc1Reach::{FixedPitch, NonPitch, Unconnected, Vibrato};

/// `slots` は（変調元・行き先・深さ）。osc A だけが鳴り、残りの行は空。
fn patch(slots: &[(&str, &str, &str)], extra: &[(&str, &str)]) -> String {
    let param = |id: &str, text: &str| format!("  <PARAM id=\"{id}\" text=\"{text}\"/>\n");
    let mut settings: String = [
        ("m_bOscOnOff_OscA", "On"),
        ("m_bOscOnOff_OscB", "Off"),
        ("m_bSamplerOnOff", "Off"),
    ]
    .iter()
    .chain(extra)
    .map(|(id, text)| param(id, text))
    .collect();
    for number in 1..=SLOTS {
        let (source, destination, depth) =
            slots.get(number - 1).copied().unwrap_or((NONE, NONE, "0"));
        settings += &param(&format!("m_uModMatSrce{number}"), source);
        settings += &param(&format!("m_uModMatDest{number}"), destination);
        settings += &param(&format!("m_fModMatVal{number}"), depth);
    }
    format!(
        "<?xml version=\"1.0\"?>\n<VASTvaporizer2 PatchName=\"a &amp; b\">\n{settings}\
         <chunkData>\n<PARAM id=\"m_uModMatSrce1\" text=\"ModWheel\"/>\n</VASTvaporizer2>\n"
    )
}

fn reach(slots: &[(&str, &str, &str)], extra: &[(&str, &str)]) -> Cc1Reach {
    VvpPatch::parse(&patch(slots, extra))
        .unwrap()
        .cc1()
        .unwrap()
}

#[test]
fn the_mod_wheel_and_the_linked_custom_modulator_are_both_cc1() {
    for source in ["ModWheel", "CustomModulator1"] {
        for (destination, expected) in [
            ("Pitch", FixedPitch),
            ("OscACents", FixedPitch),
            ("Filter1Cutoff", NonPitch),
            ("OscADetune", NonPitch),
        ] {
            assert_eq!(
                reach(&[(source, destination, "50")], &[]),
                expected,
                "{source} -> {destination}"
            );
        }
    }
    assert_eq!(
        reach(&[("CustomModulator2", "Pitch", "50")], &[]),
        Unconnected
    );
    assert_eq!(reach(&[], &[]), Unconnected);
}

#[test]
fn a_row_without_depth_is_not_a_connection() {
    assert_eq!(reach(&[("ModWheel", "Pitch", "0")], &[]), Unconnected);
    let moved_depth = [
        ("ModWheel", "ModMatrixValue2", "50"),
        ("LFO1", "Pitch", "0"),
    ];
    assert_eq!(reach(&moved_depth, &[]), NonPitch);
}

#[test]
fn a_silent_oscillator_or_sampler_has_no_pitch() {
    for (destination, switch) in [
        ("OscBCents", "m_bOscOnOff_OscB"),
        ("SamplerPitch", "m_bSamplerOnOff"),
    ] {
        let slots = [("ModWheel", destination, "50")];
        assert_eq!(reach(&slots, &[]), NonPitch, "{destination}");
        assert_eq!(
            reach(&slots, &[(switch, "On")]),
            FixedPitch,
            "{destination}"
        );
    }
}

#[test]
fn shaping_a_modulation_that_reaches_the_pitch_is_vibrato() {
    for (destination, modulator, extra) in [
        ("LFO2Frequency", "LFO2", None),
        ("MSEG3Attack", "MSEG3Env", None),
        ("MSEG3DecaySteps", "MSEG3Env", None),
        ("ModMatrixValue2", "Velocity", None),
        ("MSEG3Sustain", "LFO4", Some(("m_uLFOMSEG_LFO4", "MSEG3"))),
    ] {
        let extra: Vec<_> = extra.into_iter().collect();
        let to = |target| [("ModWheel", destination, "50"), (modulator, target, "-5")];
        assert_eq!(reach(&to("Pitch"), &extra), Vibrato, "{destination}");
        assert_eq!(reach(&to("Filter1Cutoff"), &extra), NonPitch);
    }
    let unrelated = [("ModWheel", "LFO1Frequency", "50"), ("LFO2", "Pitch", "50")];
    assert_eq!(reach(&unrelated, &[]), NonPitch);
}

#[test]
fn a_loop_of_modulations_ends() {
    let slots = [
        ("ModWheel", "LFO1Frequency", "50"),
        ("LFO1", "LFO2Frequency", "50"),
        ("LFO2", "LFO1Frequency", "50"),
    ];
    assert_eq!(reach(&slots, &[]), NonPitch);
}

#[test]
fn an_unknown_shape_is_an_error() {
    let known = patch(&[], &[]);
    VvpPatch::parse(&known).unwrap();
    for broken in [
        known.replace("VASTvaporizer2", "Other"),
        known.replace("<chunkData>", ""),
        known.replace("m_uModMatDest16", "m_uModMatDest17"),
        known.replace("text=\"0\"", "text=\"none\""),
        known.replace("id=\"m_bSamplerOnOff\"", "key=\"m_bSamplerOnOff\""),
    ] {
        assert!(VvpPatch::parse(&broken).is_err());
    }
}

#[test]
fn only_the_factory_mod_wheel_settings_are_accepted() {
    let settings = |link: &str, mapped: &str| {
        format!("<Settings ModWheelPermaLink=\"{link}\"/><ControllerCC CC0=\"---\" CC1=\"{mapped}\" CC11=\"m_fMasterVolumedB\"/>")
    };
    ensure_default_mod_wheel(&settings("1", "---")).unwrap();
    ensure_default_mod_wheel("<Settings/>").unwrap();
    assert!(ensure_default_mod_wheel(&settings("0", "---")).is_err());
    assert!(ensure_default_mod_wheel(&settings("2", "---")).is_err());
    assert!(ensure_default_mod_wheel(&settings("1", "m_fPitchMod")).is_err());
}
