use super::*;
use Cc1Reach::{FixedPitch, NonPitch, Unconnected, Vibrato};

const OP_1: u32 = 1500;
const MATRIX_1: u32 = 30000;
const MACRO_2: u32 = 40250;
const TUNE: u32 = 50000;

fn xml(parameters: &[(u32, f64)]) -> String {
    let parameters: String = [(OP_1 + 1, 1.0)]
        .iter()
        .chain(parameters)
        .map(|(id, value)| format!("<p id=\"{id}\" v=\"{value:.6}\" />"))
        .collect();
    format!("<patch id=\"{PATCH_ID}\" version=\"12\" name=\"a\"><params>{parameters}</params></patch>\0")
}

fn patch(parameters: &[(u32, f64)]) -> SixSinesPatch {
    SixSinesPatch::parse(xml(parameters).as_bytes()).unwrap()
}

fn reach(parameters: &[&[(u32, f64)]]) -> Cc1Reach {
    patch(&parameters.concat()).cc1().unwrap()
}

/// `node` の 1 行目で `source` を `target` へつなぐ。
fn route(node: u32, source: u32, target: u32) -> Vec<(u32, f64)> {
    let layout = LAYOUTS
        .iter()
        .rev()
        .find(|layout| {
            (layout.first..=layout.first + layout.stride * (layout.count - 1)).contains(&node)
        })
        .unwrap();
    vec![
        (node + layout.sources, f64::from(source)),
        (node + layout.sources + 1, 0.5),
        (node + layout.targets, f64::from(target)),
    ]
}

#[test]
fn cc1_on_a_frequency_is_a_direct_pitch_change() {
    for (node, target, expected) in [
        (OP_1, 10, FixedPitch),
        (OP_1, 11, FixedPitch),
        (OP_1, 18, NonPitch),
        (TUNE, 10, FixedPitch),
        (TUNE, 11, FixedPitch),
    ] {
        let found = reach(&[&route(node, MOD_WHEEL, target)]);
        assert_eq!(found, expected, "{node}:{target}");
    }
    assert_eq!(reach(&[]), Unconnected);
    assert_eq!(
        reach(&[&route(OP_1, MOD_WHEEL + 1, 10)]),
        Unconnected,
        "CC2"
    );
}

#[test]
fn a_row_without_depth_or_in_an_inactive_node_is_not_a_connection() {
    let row = route(OP_1, MOD_WHEEL, 10);
    assert_eq!(reach(&[&row, &[(OP_1 + 151, 0.0)]]), Unconnected);
    assert_eq!(reach(&[&row, &[(OP_1 + 1, 0.0)]]), Unconnected);
}

#[test]
fn shaping_the_lfo_or_envelope_counts_only_when_it_drives_the_pitch() {
    for (node, target, drives) in [
        (OP_1, 30, vec![(OP_1 + 3, 0.1)]),
        (OP_1, 50, vec![(OP_1 + 11, 5.0)]),
        (OP_1, 20, vec![(OP_1 + 2, 0.1), (OP_1 + 106, 1.0)]),
        (OP_1, 42, vec![(OP_1 + 10, 5.0), (OP_1 + 106, 1.0)]),
        (TUNE, 25, vec![(TUNE + 403, 0.1)]),
        (TUNE, 51, vec![(TUNE + 400, 0.1)]),
        (TUNE, 20, vec![(TUNE + 404, 0.1), (TUNE + 6, 1.0)]),
    ] {
        let row = route(node, MOD_WHEEL, target);
        assert_eq!(reach(&[&row]), NonPitch, "{node}:{target}");
        assert_eq!(reach(&[&row, &drives]), Vibrato, "{node}:{target}");
    }
}

#[test]
fn adding_to_the_main_tune_depth_needs_no_saved_depth() {
    for target in [14, 17] {
        assert_eq!(reach(&[&route(TUNE, MOD_WHEEL, target)]), Vibrato);
    }
}

#[test]
fn the_own_lfo_and_envelope_are_followed_inside_their_node() {
    let faster_lfo = route(OP_1, MOD_WHEEL, 50);
    let second_row = |source: u32| {
        [
            (OP_1 + 152, f64::from(source)),
            (OP_1 + 153, 0.5),
            (OP_1 + 161, 10.0),
        ]
    };
    assert_eq!(reach(&[&faster_lfo, &second_row(OWN_LFO)]), Vibrato);
    assert_eq!(reach(&[&faster_lfo, &second_row(OWN_ENVELOPE)]), NonPitch);
    assert_eq!(
        reach(&[&faster_lfo, &route(TUNE, OWN_LFO, 10)]),
        NonPitch,
        "Tune の LFO は別の物"
    );
    let enveloped = [(OP_1 + 52, 1.0), (OP_1 + 3, 0.1)];
    let slower_attack = route(OP_1, MOD_WHEEL, 40);
    assert_eq!(reach(&[&slower_attack, &enveloped]), Vibrato);
}

#[test]
fn a_macro_is_passed_through_only_while_its_power_is_on() {
    let on = [(MACRO_2 + 1, 1.0)];
    let into_macro = route(MACRO_2, MOD_WHEEL, 10);
    let modulated = route(OP_1, FIRST_MODULATED_MACRO + 1, 10);
    assert_eq!(reach(&[&into_macro, &modulated]), Unconnected);
    assert_eq!(reach(&[&into_macro, &modulated, &on]), FixedPitch);
    assert_eq!(
        reach(&[&into_macro, &route(OP_1, 401, 10), &on]),
        NonPitch,
        "つまみの値は変調で動かない"
    );
    let faster_lfo = route(MACRO_2, MOD_WHEEL, 50);
    assert_eq!(
        reach(&[&faster_lfo, &modulated, &on, &[(MACRO_2 + 16, 1.0)]]),
        Vibrato
    );
}

#[test]
fn an_fm_depth_is_left_unread() {
    let row = [route(MATRIX_1, MOD_WHEEL, 10), vec![(MATRIX_1 + 1, 1.0)]].concat();
    assert_eq!(reach(&[&row]), NonPitch);
    for mode in [2.0, 3.0] {
        let fm = [row.clone(), vec![(MATRIX_1 + 35, mode)]].concat();
        assert!(patch(&fm).cc1().is_err(), "{mode}");
    }
}

#[test]
fn destinations_name_the_node_and_the_target() {
    let rows = [route(OP_1, MOD_WHEEL, 18), route(TUNE, MOD_WHEEL, 50)].concat();
    let found: Vec<_> = patch(&rows).cc1_destinations().into_iter().collect();
    assert_eq!(found, ["Main Tune:50", "Op 1:18"]);
}

#[test]
fn an_unknown_shape_is_an_error() {
    let known = xml(&[]);
    for broken in [
        known.replace(PATCH_ID, "other"),
        known.replace("params", "settings"),
        known.replace("id=\"1501\"", "id=\"1\""),
        known.replace("v=\"1.000000\"", "v=\"x\""),
        known.replace("</patch>", ""),
    ] {
        assert!(SixSinesPatch::parse(broken.as_bytes()).is_err());
    }
}
