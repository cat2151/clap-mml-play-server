use super::*;

fn patch(product: &str, settings: &str) -> H2pPatch {
    H2pPatch::parse(
        product,
        format!("#AM={product}\n#ms=none\n{settings}\n// Section for ugly compressed\n").as_bytes(),
    )
    .unwrap()
}

#[test]
fn only_the_two_single_note_modes_are_mono() {
    for product in ["TyrellN6", "Zebralette3"] {
        for (mode, mono) in [(0, false), (1, true), (2, true), (3, false)] {
            let patch = patch(product, &format!("#cm=VCC\nMode={mode}"));
            assert_eq!(patch.is_mono().unwrap(), mono, "{product} {mode}");
        }
    }
}

#[test]
fn an_unknown_or_missing_mode_is_an_error() {
    for settings in ["#cm=VCC\nMode=4", "#cm=VCC\n", "#cm=LFO1\nMode=1"] {
        assert!(patch("TyrellN6", settings).is_mono().is_err(), "{settings}");
    }
}
