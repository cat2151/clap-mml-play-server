use super::super::tests::patch;
use super::*;

const PRODUCTS: [&str; 2] = ["TyrellN6", "Zebralette3"];
const CCS: &str = "CtrlA=74\nCtrlB=11\n";

/// `edits` の接続・説明文 `usage`・CC 番号の行 `ccs` を持つ音色のつまみ。
fn controls(product: &str, edits: &str, usage: &str, ccs: &str) -> [H2pControl; 2] {
    let text = patch(product, edits)
        .replace("'MW = vibrato'", usage)
        .replace(
            "\n\n// Section for ugly",
            &format!("#cm=PCore\n{ccs}\n\n// Section for ugly"),
        );
    H2pPatch::parse(product, text.as_bytes())
        .unwrap()
        .controls()
}

fn used(product: &str, edits: &str) -> [bool; 2] {
    controls(product, edits, "''", CCS).map(|control| control.used)
}

#[test]
fn a_control_is_used_when_any_modulation_reads_it() {
    for (product, keys) in [
        (
            "TyrellN6",
            "PCore:MMS1 PCore:MMS2 PCore:MMVS1 PCore:MMVS2 Tyrell:TMSrc1 Tyrell:TMSrc2 \
             Tyrell:PWSrc Tyrell:FMSrc1 Tyrell:FMSrc2 Tyrell:ARMod LFO1:FMS1 LFO1:DMS1 \
             LFO2:FMS1 LFO2:DMS1",
        ),
        (
            "Zebralette3",
            "MM1:Source MM6:Source MM1:Via MM6:Via OSC1:PiMSrc OSC1:PosSrc OSC1:VolSrc \
             OSC1:PanSrc OSC1:WidSrc OSC1:SpecSrc MSEG1:MrphSrc Osc1FX1:Source Osc1FX2:Source \
             LFO1:FMS1 LFO1:DMS1 LFO2:FMS1 LFO2:DMS1",
        ),
    ] {
        assert_eq!(used(product, ""), [false, false], "{product}");
        for key in keys.split_whitespace() {
            assert_eq!(used(product, &format!("{key}=3")), [true, false], "{key}");
            assert_eq!(used(product, &format!("{key}=4")), [false, true], "{key}");
            assert_eq!(used(product, &format!("{key}=1")), [false, false], "{key}");
        }
    }
}

#[test]
fn a_matrix_slot_that_is_switched_off_uses_nothing() {
    assert_eq!(
        used("Zebralette3", "MM2:Source=3 MM2:Via=4 MM2:Active=0"),
        [false, false]
    );
}

/// plugin が保存した state では、`CtrlB` の後ろに変調元が増えて番号がずれる。
#[test]
fn a_source_is_read_by_its_name_in_the_list() {
    let text = patch("Zebralette3", "OSC1:VolSrc=4")
        .replace("#ms=PitchW\n", "#ms=PitchW\n#ms=CtrlC\n")
        .replace("OSC1:VolSrc=4", "OSC1:VolSrc=5");
    let found = H2pPatch::parse("Zebralette3", text.as_bytes())
        .unwrap()
        .controls();
    assert_eq!(found.map(|control| control.used), [true, false]);
}

#[test]
fn the_cc_is_the_saved_one_in_range() {
    for product in PRODUCTS {
        let ccs = |ccs: &str| controls(product, "LFO1:FMS1=3", "''", ccs).map(|control| control.cc);
        assert_eq!(ccs(CCS), [Some(74), Some(11)]);
        assert_eq!(ccs("CtrlA=128\nCtrlB=127\n"), [None, Some(127)]);
        assert_eq!(ccs(""), [None, None]);
    }
}

#[test]
fn the_usage_text_names_the_controls() {
    for (usage, expected) in [
        (
            r"'MW = lo pass\r\nCtrl A = bass dominator\r\nCtrl B =  short amp env '",
            [Some("bass dominator"), Some("short amp env")],
        ),
        (
            r"'MW = brighten\r\nAT, Ctrl A = vibrato\r\nAT via Ctrl B = circus'",
            [Some("vibrato"), Some("circus")],
        ),
        (r"'MW = tone\r\nCtrl A =\r\nCtrl B'", [None, None]),
        ("''", [None, None]),
    ] {
        let found = controls("Zebralette3", "", usage, CCS);
        assert_eq!(
            found.each_ref().map(|control| control.name.as_deref()),
            expected,
            "{usage}"
        );
    }
}
