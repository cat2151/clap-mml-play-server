use super::*;
use crate::Cc1Reach;
use Cc1Reach::{FixedPitch, NonPitch, Unconnected, Vibrato};

const LFO: &str = "DMS1=0\nDMD1=0.00\nRate=0.00\nFMS1=0\nFMD1=0.00\n";
/// 変調元の番号（`#ms=` の並びの位置）。
const CC1: usize = 1;
const CONTROL_A: usize = 3;
const VELOCITY: usize = 6;
const CONSTANT: usize = 12;
const ENVELOPE_2: usize = 14;
const LFO_1: usize = 15;
const LFO_2: usize = 16;
const MSEG: usize = 17;

/// 接続が 1 つも無い音色。
fn blank(product: &str) -> String {
    let (last_sources, settings) = match product {
        "TyrellN6" => (
            "StackVoice ADSR1 ADSR2 LFO1 LFO2",
            format!(
                "#cm=PCore\n{}#cm=ENV1\nDec=0.00\n#cm=ENV2\nDec=0.00\n#cm=LFO1\n{LFO}#cm=LFO2\n{LFO}\
                 #cm=Tyrell\nTMSrc1=0\nTMDpt1=0.00\nTMSrc2=0\nTMDpt2=0.00\nPWSrc=0\nPWDpt=0.00\n\
                 FMSrc1=0\nFMDpt1=0.00\nFMSrc2=0\nFMDpt2=0.00\nVtoD=0.00\n\
                 ARDest=2\nARDpt=0.00\nARMod=0\n",
                (1..=2)
                    .map(|i| format!(
                        "MMT{i}=none:assigned\nMMS{i}=0\nMMD{i}=0.00\nMMVS{i}=0\nMMVD{i}=0.00\n"
                    ))
                    .collect::<String>()
            ),
        ),
        _ => (
            "Constant Envelope_1 ModNoise LFO_1 LFO_2 MSEG_1",
            format!(
                "{}#cm=Env1\nDecay=0.00\n#cm=LFO1\n{LFO}#cm=LFO2\n{LFO}\
                 #cm=MSEG1\nAttack=0.00\nMrphSrc=0\nMrphDpt=0.00\n#cm=OSC1\n{}\
                 #cm=Osc1FX1\nSource=0\nDepth=0.00\n#cm=Osc1FX2\nSource=0\nDepth=0.00\n#cm=Reverb\n",
                (1..=6)
                    .map(|i| format!(
                        "#cm=MM{i}\nActive=1\nSource=0\nVia=0\nViaDpt=0.00\n\
                         Dest1=none:assigned\nDepth1=0.00\nDest2=none:assigned\nDepth2=0.00\n"
                    ))
                    .collect::<String>(),
                ["PiM", "Pos", "Vol", "Pan", "Wid", "Spec"]
                    .map(|name| format!("{name}Src=0\n{name}Dpt=0.00\n"))
                    .concat()
            ),
        ),
    };
    let sources: String = "none ModWhl PitchW CtrlA CtrlB Gate Velocity Pressure KeyFollow \
                           KeyFollow2 Alternate Random"
        .split_whitespace()
        .chain(last_sources.split_whitespace())
        .map(|name| format!("#ms={}\n", name.replace('_', " ")))
        .collect();
    format!(
        "/*@Meta\nUsage:\n'MW = vibrato'\n*/\n#AM={product}\n{sources}{settings}\
         \n\n// Section for ugly compressed binary Data\nOSC1:PiMSrc=1\n"
    )
}

/// `節:項目=値` を空白区切りで書き換えた音色。
pub(super) fn patch(product: &str, edits: &str) -> String {
    let mut text = blank(product);
    for edit in edits.split_whitespace() {
        let (key, value) = edit.split_once('=').unwrap();
        let (section, item) = key.split_once(':').unwrap();
        let start = text.find(&format!("#cm={section}\n")).unwrap();
        let at = start + text[start..].find(&format!("\n{item}=")).unwrap() + 1;
        let end = at + text[at..].find('\n').unwrap();
        text.replace_range(at..end, &format!("{item}={value}"));
    }
    text
}

fn read(product: &str, edits: &str) -> H2pPatch {
    H2pPatch::parse(product, patch(product, edits).as_bytes()).unwrap()
}

#[track_caller]
fn check(product: &str, cases: &[(String, Cc1Reach)]) {
    for (edits, expected) in cases {
        assert_eq!(read(product, edits).cc1().unwrap(), *expected, "{edits}");
    }
}

#[track_caller]
fn tyrell(cases: &[(String, Cc1Reach)]) {
    check("TyrellN6", cases);
}

#[track_caller]
fn zebralette(cases: &[(String, Cc1Reach)]) {
    check("Zebralette3", cases);
}

#[test]
fn a_direct_connection_counts_only_with_a_depth() {
    tyrell(&[
        (String::new(), Unconnected),
        (
            format!("Tyrell:TMSrc1={CC1} Tyrell:TMDpt1=12.00"),
            FixedPitch,
        ),
        (
            format!("Tyrell:TMSrc2={CC1} Tyrell:TMDpt2=-0.10"),
            FixedPitch,
        ),
        (format!("Tyrell:TMSrc1={CC1}"), Unconnected),
        (
            format!("Tyrell:TMSrc1={VELOCITY} Tyrell:TMDpt1=12.00"),
            Unconnected,
        ),
        (format!("Tyrell:FMSrc1={CC1} Tyrell:FMDpt1=40.00"), NonPitch),
    ]);
    zebralette(&[
        (String::new(), Unconnected),
        (format!("OSC1:PiMSrc={CC1} OSC1:PiMDpt=12.00"), FixedPitch),
        (format!("OSC1:PiMSrc={CC1}"), Unconnected),
        (format!("OSC1:PosSrc={CC1} OSC1:PosDpt=40.00"), NonPitch),
        (
            format!("Osc1FX2:Source={CC1} Osc1FX2:Depth=40.00"),
            NonPitch,
        ),
    ]);
}

#[test]
fn a_matrix_connection_follows_its_target() {
    let tyrell_slot = |target: &str, depth: &str| {
        format!("PCore:MMS2={CC1} PCore:MMD2={depth} PCore:MMT2={target}")
    };
    tyrell(&[
        (tyrell_slot("Tyrell:Tune2", "50.00"), FixedPitch),
        (tyrell_slot("Tyrell:Detune", "50.00"), FixedPitch),
        (tyrell_slot("Tyrell:Tune2", "0.00"), Unconnected),
        (tyrell_slot("none:assigned", "50.00"), Unconnected),
        (tyrell_slot("Tyrell:Cutoff", "50.00"), NonPitch),
    ]);
    let slot = |target: &str| format!("MM6:Source={CC1} MM6:Depth2=50.00 MM6:Dest2={target}");
    zebralette(&[
        (slot("OSC1:Pitch"), FixedPitch),
        (slot("OSC1:Detune"), FixedPitch),
        (slot("Reverb:Mix"), NonPitch),
        (slot("OSC1:Pitch") + " MM6:Active=0", Unconnected),
    ]);
}

#[test]
fn a_via_moves_the_depth_of_its_slot() {
    let tyrell_via = |depth: &str, via_depth: &str, target: &str| {
        format!(
            "PCore:MMS1={VELOCITY} PCore:MMD1={depth} PCore:MMT1={target} \
             PCore:MMVS1={CC1} PCore:MMVD1={via_depth}"
        )
    };
    tyrell(&[
        (tyrell_via("50.00", "100.00", "Tyrell:Tune2"), Vibrato),
        (tyrell_via("50.00", "100.00", "Tyrell:Cutoff"), NonPitch),
        (tyrell_via("50.00", "0.00", "Tyrell:Tune2"), Unconnected),
        (tyrell_via("0.00", "100.00", "Tyrell:Tune2"), Unconnected),
        (
            tyrell_via("50.00", "100.00", "Tyrell:Tune2") + " PCore:MMS1=0",
            Unconnected,
        ),
    ]);
    zebralette(&[(
        format!(
            "MM1:Source={CONSTANT} MM1:Dest1=OSC1:Pitch MM1:Depth1=25.00 \
             MM1:Via={CC1} MM1:ViaDpt=100.00"
        ),
        Vibrato,
    )]);
}

#[test]
fn an_lfo_passes_cc1_on_only_to_what_it_moves() {
    let amount = format!("LFO1:DMS1={CC1} LFO1:DMD1=100.00");
    let rate = format!("LFO1:FMS1={CC1} LFO1:FMD1=2.00");
    let to_pitch = format!(" Tyrell:TMSrc1={LFO_1} Tyrell:TMDpt1=0.20");
    tyrell(&[
        (amount.clone() + &to_pitch, Vibrato),
        (rate.clone() + &to_pitch, Vibrato),
        (format!("LFO1:DMS1={CC1}{to_pitch}"), Unconnected),
        (amount.clone(), NonPitch),
        // Vibrato のつまみは LFO 1 を音程へ送る。
        (amount.clone() + " Tyrell:VtoD=3.00", Vibrato),
        (format!("LFO2:DMS1={CC1} LFO2:DMD1=100.00 Tyrell:VtoD=3.00"), NonPitch),
        (
            format!("{rate} LFO2:FMS1={LFO_1} LFO2:FMD1=1.00 Tyrell:TMSrc1={LFO_2} Tyrell:TMDpt1=1.00"),
            Vibrato,
        ),
        (
            format!("PCore:MMS1={CC1} PCore:MMD1=50.00 PCore:MMT1=ENV2:Dec Tyrell:TMSrc2={ENVELOPE_2} Tyrell:TMDpt2=24.00"),
            Vibrato,
        ),
    ]);
    let slot = |target: &str| {
        format!("OSC1:PiMSrc={LFO_1} OSC1:PiMDpt=1.00 MM1:Source={CC1} MM1:Depth1=-100.00 MM1:Dest1={target}")
    };
    zebralette(&[
        // LFO の深さは、深さの変調元を選んでいなくても LFO の振幅を変える。
        (slot("LFO1:DMD1"), Vibrato),
        // 速さの変調の深さは、変調元を選んでいなければ効かない。
        (slot("LFO1:FMD1"), NonPitch),
        (
            slot("LFO1:FMD1") + &format!(" LFO1:FMS1={VELOCITY}"),
            Vibrato,
        ),
        (slot("LFO2:DMD1"), NonPitch),
        (
            format!("OSC1:PiMSrc={MSEG} OSC1:PiMDpt=9.00 MSEG1:MrphSrc={CC1} MSEG1:MrphDpt=100.00"),
            Vibrato,
        ),
    ]);
}

#[test]
fn a_moved_depth_is_followed_to_the_slot_it_belongs_to() {
    let depth_of_2 = format!("MM1:Source={CC1} MM1:Dest1=MM2:Depth1 MM1:Depth1=50.00 ");
    zebralette(&[
        (
            depth_of_2.clone() + &format!("MM2:Source={CONSTANT} MM2:Dest1=OSC1:Pitch"),
            Vibrato,
        ),
        (
            depth_of_2.clone() + &format!("MM2:Source={CONSTANT} MM2:Dest1=OSC1:Pos"),
            NonPitch,
        ),
        (depth_of_2.clone() + "MM2:Dest1=OSC1:Pitch", NonPitch),
        (
            depth_of_2 + &format!("MM2:Source={CONSTANT} MM2:Dest1=MM1:Depth1"),
            NonPitch,
        ),
        // 保存値が 0 でも、別の変調が深さを動かす。
        (
            format!(
                "MM1:Source={CC1} MM1:Dest1=OSC1:Pitch \
                 MM2:Source={CONTROL_A} MM2:Dest1=MM1:Depth1 MM2:Depth1=50.00"
            ),
            FixedPitch,
        ),
    ]);
}

#[test]
fn tyrelln6_cross_modulation_moves_the_pitch_only_as_osc2_fm() {
    let source = format!("Tyrell:ARMod={CC1} Tyrell:ARDpt=40.00");
    let matrix = format!("PCore:MMS1={CC1} PCore:MMD1=50.00 PCore:MMT1=Tyrell:ARDpt");
    tyrell(&[
        (source.clone() + " Tyrell:ARDest=0", FixedPitch),
        (source.clone() + " Tyrell:ARDest=1", NonPitch),
        (source + " Tyrell:ARDest=2", NonPitch),
        (matrix.clone() + " Tyrell:ARDest=0", FixedPitch),
        (
            format!("{matrix} Tyrell:ARDest=0 Tyrell:ARMod={LFO_1}"),
            Vibrato,
        ),
        (matrix + " Tyrell:ARDest=2", NonPitch),
    ]);
}

#[test]
fn the_destinations_name_every_target_of_cc1() {
    let patch = read(
        "Zebralette3",
        &format!(
            "MM1:Source={CC1} MM1:Dest1=OSC1:Vol MM1:Depth1=5.00 MM1:Dest2=Reverb:Mix MM1:Depth2=5.00"
        ),
    );
    let destinations: Vec<_> = patch.cc1_destinations().unwrap().into_iter().collect();
    assert_eq!(destinations, ["OSC1:Vol", "Reverb:Mix"]);
}

#[test]
fn a_source_is_read_by_its_name_in_the_list() {
    let text = patch(
        "Zebralette3",
        &format!("OSC1:PiMSrc={CC1} OSC1:PiMDpt=1.00"),
    );
    let moved = text.replace("#ms=ModWhl\n#ms=PitchW\n", "#ms=PitchW\n#ms=ModWhl\n");
    let found = H2pPatch::parse("Zebralette3", moved.as_bytes()).unwrap();
    assert_eq!(found.cc1().unwrap(), Unconnected);
}

#[test]
fn another_products_patch_is_refused() {
    for (product, other) in [("TyrellN6", "Zebralette3"), ("Zebralette3", "TyrellN6")] {
        let error = H2pPatch::parse(product, blank(other).as_bytes())
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains(other), "{error}");
    }
    assert!(H2pPatch::parse("Diva", blank("TyrellN6").as_bytes()).is_err());
}

#[test]
fn an_unknown_shape_is_an_error_rather_than_a_guess() {
    let text = patch("TyrellN6", "");
    for (from, to) in [
        ("// Section for ugly", "// Section"),
        ("#AM=TyrellN6\n", ""),
        ("#ms=none\n", ""),
        ("#ms=ModWhl\n", "#ms=Wheel\n"),
        ("\nTMSrc1=0\n", "\n"),
        ("\nTMSrc1=0\n", "\nTMSrc1=99\n"),
        ("\nVtoD=0.00\n", "\nVtoD=x\n"),
    ] {
        assert!(text.contains(from), "{from}");
        let broken = text.replacen(from, to, 1);
        let found = H2pPatch::parse("TyrellN6", broken.as_bytes()).and_then(|patch| patch.cc1());
        assert!(found.is_err(), "{from:?} -> {to:?}");
    }
    let unknown_target = format!("PCore:MMS1={CC1} PCore:MMD1=5.00 PCore:MMT1=New:Thing");
    assert!(read("TyrellN6", &unknown_target).cc1().is_err());
}
