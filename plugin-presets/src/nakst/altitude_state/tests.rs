use super::*;

const CC1: f32 = 12.0;
const MACRO_1: f32 = 21.0;
const FILTER_1_CUTOFF: usize = 7;
const OSC_1_FINE_PITCH: usize = 63;
const LFO_1_RATE: usize = 426;

/// 接続が 1 つも無い state。
fn blank() -> Vec<u8> {
    let mut state = vec![0; *LENGTHS.start()];
    for (offset, value) in clap_state::HEADER {
        state[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    for i in 0..MACROS {
        set(&mut state, FIRST_MACRO + i, 0.5);
    }
    for slot in 0..MATRIX_SLOTS {
        set(&mut state, MATRIX_AMOUNTS + slot, NO_AMOUNT);
    }
    for kind in KINDS {
        let (_, amounts, slots) = kind.assignments();
        for i in 0..slots * UNITS {
            set(&mut state, amounts + i, NO_AMOUNT);
        }
    }
    state
}

fn set(state: &mut [u8], id: usize, value: f32) {
    let at = PARAMETERS_AT + 4 * id;
    state[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// `row`（0 始まり）の Matrix で source を target へつなぐ。
fn matrix(state: &mut [u8], row: usize, source: f32, target: usize, amount: f32) {
    let slot = row * MATRIX_SLOTS_PER_SOURCE;
    set(state, MATRIX_SOURCES + row, source);
    set(state, MATRIX_DESTINATIONS + slot, (target + 1) as f32);
    set(state, MATRIX_AMOUNTS + slot, amount);
}

fn assign(state: &mut [u8], kind: Kind, unit: usize, slot: usize, target: usize, amount: f32) {
    let (destinations, amounts, _) = kind.assignments();
    set(
        state,
        destinations + unit + UNITS * slot,
        (target + 1) as f32,
    );
    set(state, amounts + unit + UNITS * slot, amount);
}

fn read(state: &[u8]) -> AltitudeState {
    AltitudeState::parse(state).unwrap()
}

fn ids(ids: &[usize]) -> BTreeSet<u32> {
    ids.iter().map(|&id| id as u32).collect()
}

#[test]
fn nothing_is_connected_in_a_blank_state() {
    let state = read(&blank());
    assert_eq!(state.cc1(), Cc1Reach::Unconnected);
    assert!(state.cc1_destinations().is_empty());
    assert!(state.macros().iter().all(|m| m.destinations.is_empty()));
}

#[test]
fn a_matrix_row_reaches_its_own_three_slots() {
    let mut state = blank();
    set(&mut state, MATRIX_SOURCES + 1, CC1);
    for slot in 0..MATRIX_SLOTS {
        set(
            &mut state,
            MATRIX_DESTINATIONS + slot,
            (500 + slot + 1) as f32,
        );
        set(&mut state, MATRIX_AMOUNTS + slot, 1.0);
    }
    assert_eq!(read(&state).cc1_destinations(), ids(&[503, 504, 505]));
}

#[test]
fn math_alone_connects_cc1() {
    let mut state = blank();
    set(&mut state, MATH_SOURCES_A + 2, CC1);
    assign(&mut state, Kind::Math, 2, 3, FILTER_1_CUTOFF, 0.9);
    let read = read(&state);
    assert_eq!(read.cc1_destinations(), ids(&[FILTER_1_CUTOFF]));
    assert_eq!(read.cc1(), Cc1Reach::NonPitch);
}

#[test]
fn math_passes_its_bipolar_output_to_the_matrix_and_to_another_math() {
    let mut state = blank();
    set(&mut state, MATH_SOURCES_A, CC1);
    matrix(&mut state, 0, 43.0, FILTER_1_CUTOFF, 1.0);
    set(&mut state, MATH_SOURCES_A + 1, 17.0);
    assign(&mut state, Kind::Math, 1, 0, 500, 1.0);
    assert_eq!(
        read(&state).cc1_destinations(),
        ids(&[FILTER_1_CUTOFF, 500])
    );
}

#[test]
fn the_math_blend_drops_the_unused_side() {
    for (blend, side_a, side_b) in [(0.0, true, false), (0.5, true, true), (1.0, false, true)] {
        for (source, connected) in [(MATH_SOURCES_A, side_a), (MATH_SOURCES_B, side_b)] {
            let mut state = blank();
            set(&mut state, MATH_BLENDS, blend);
            set(&mut state, source, CC1);
            assign(&mut state, Kind::Math, 0, 0, FILTER_1_CUTOFF, 1.0);
            assert_eq!(
                !read(&state).cc1_destinations().is_empty(),
                connected,
                "blend {blend}, source parameter {source}"
            );
        }
    }
}

#[test]
fn cc1_goes_through_a_macro() {
    let mut state = blank();
    matrix(&mut state, 0, CC1, FIRST_MACRO, 1.0);
    matrix(&mut state, 1, MACRO_1, FILTER_1_CUTOFF, 0.0);
    let read = read(&state);
    assert_eq!(read.cc1_destinations(), ids(&[FILTER_1_CUTOFF]));
    assert_eq!(read.macros()[0].destinations, ids(&[FILTER_1_CUTOFF]));
    assert!(read.macros()[1].destinations.is_empty());
}

#[test]
fn a_cycle_ends() {
    let mut state = blank();
    matrix(&mut state, 0, CC1, FIRST_MACRO, 1.0);
    matrix(&mut state, 1, MACRO_1, FIRST_MACRO + 1, 1.0);
    matrix(&mut state, 2, MACRO_1 + 1.0, FIRST_MACRO, 1.0);
    // 互いの速さを動かし合う LFO。
    matrix(&mut state, 3, MACRO_1, LFO_1_RATE, 1.0);
    assign(&mut state, Kind::Lfo, 0, 0, LFO_1_RATE + 1, 1.0);
    assign(&mut state, Kind::Lfo, 1, 0, LFO_1_RATE, 1.0);
    let read = read(&state);
    assert_eq!(read.cc1_destinations(), ids(&[LFO_1_RATE]));
    assert_eq!(read.cc1(), Cc1Reach::NonPitch);
}

#[test]
fn a_zero_amount_is_not_a_connection() {
    let mut state = blank();
    matrix(&mut state, 0, CC1, OSC_1_FINE_PITCH, NO_AMOUNT);
    assert_eq!(read(&state).cc1(), Cc1Reach::Unconnected);
    matrix(&mut state, 0, CC1, OSC_1_FINE_PITCH, 0.49);
    assert_eq!(read(&state).cc1(), Cc1Reach::FixedPitch);
}

#[test]
fn moving_an_lfo_that_reaches_pitch_is_vibrato() {
    let mut state = blank();
    matrix(&mut state, 0, CC1, LFO_1_RATE, 1.0);
    assert_eq!(read(&state).cc1(), Cc1Reach::NonPitch);
    let mut assigned = state.clone();
    assign(&mut assigned, Kind::Lfo, 0, 2, OSC_1_FINE_PITCH, 0.6);
    assert_eq!(read(&assigned).cc1(), Cc1Reach::Vibrato);
    // 別の LFO が音程を動かしていても関係しない。
    let mut other = state.clone();
    assign(&mut other, Kind::Lfo, 1, 2, OSC_1_FINE_PITCH, 0.6);
    assert_eq!(read(&other).cc1(), Cc1Reach::NonPitch);
    // LFO 1 → LFO 2 の速さ → 音程。
    assign(&mut other, Kind::Lfo, 0, 0, LFO_1_RATE + 1, 0.6);
    assert_eq!(read(&other).cc1(), Cc1Reach::Vibrato);
    // LFO 1 (bi) を Matrix で音程へ。
    matrix(&mut state, 1, 25.0, OSC_1_FINE_PITCH, 0.6);
    assert_eq!(read(&state).cc1(), Cc1Reach::Vibrato);
}

#[test]
fn moving_an_amount_reaches_only_its_own_assignment() {
    let (_, amounts, _) = Kind::Lfo.assignments();
    let mut state = blank();
    matrix(&mut state, 0, CC1, amounts, 1.0);
    // 保存値が 0% の割り当ても、CC1 で深さが付く。
    assign(&mut state, Kind::Lfo, 0, 0, OSC_1_FINE_PITCH, NO_AMOUNT);
    assert_eq!(read(&state).cc1(), Cc1Reach::Vibrato);
    assign(&mut state, Kind::Lfo, 0, 0, FILTER_1_CUTOFF, 1.0);
    assign(&mut state, Kind::Lfo, 0, 1, OSC_1_FINE_PITCH, 1.0);
    assert_eq!(read(&state).cc1(), Cc1Reach::NonPitch);
}

#[test]
fn the_macro_value_range_covers_the_four_values_only() {
    let mut state = blank();
    state[AltitudeState::MACRO_VALUES].fill(0);
    let values =
        |state: &[u8]| -> Vec<f32> { read(state).macros().iter().map(|m| m.value).collect() };
    assert_eq!(values(&state), [0.0; 4]);
    let mut expected = blank();
    for i in 0..MACROS {
        set(&mut expected, FIRST_MACRO + i, 0.0);
    }
    assert_eq!(state, expected);
}

#[test]
fn macro_values_and_names_are_read_up_to_the_nul() {
    for items in [0, 4, 108] {
        let mut state = blank();
        state.resize(state.len() + VARIABLE_ITEM_LEN * items, 0);
        set(&mut state, FIRST_MACRO, 0.25);
        let names = state.len() - MACRO_NAMES_FROM_END;
        // 可変長の部分の末尾を名前と読み違えない。
        state[names - 10..names].fill(b'x');
        state[names..names + 10].copy_from_slice(b"HP\0ro 1\0\0\0");
        state[names + 10..names + 20].copy_from_slice(b"Nine char\0");
        let macros = read(&state).macros();
        assert_eq!((macros[0].value, macros[0].name.as_str()), (0.25, "HP"));
        assert_eq!(macros[1].name, "Nine char");
        assert_eq!(macros[2].name, "");
    }
}

#[test]
fn a_state_of_another_shape_is_unreadable() {
    let unreadable = |change: &dyn Fn(&mut Vec<u8>)| {
        let mut state = blank();
        change(&mut state);
        assert!(AltitudeState::parse(&state).is_err());
    };
    assert!(AltitudeState::parse(&blank()).is_ok());
    unreadable(&|s| s.clear());
    unreadable(&|s| s.truncate(LENGTHS.start() - 1));
    unreadable(&|s| s.resize(LENGTHS.start() + 1, 0));
    unreadable(&|s| s.resize(LENGTHS.end() + VARIABLE_ITEM_LEN, 0));
    for (offset, _) in clap_state::HEADER {
        unreadable(&|s| s[offset] ^= 1);
    }
    for (id, value) in [
        (MATRIX_SOURCES, 47.0),
        (MATRIX_SOURCES, 1.5),
        (MATRIX_SOURCES, -1.0),
        (MATH_SOURCES_B + 3, 47.0),
        (MATRIX_DESTINATIONS, 1261.0),
        (Kind::Step.assignments().0, f32::NAN),
        (MATRIX_AMOUNTS, 1.1),
        (Kind::Lfo.assignments().1, f32::NAN),
        (MATH_BLENDS, -0.1),
        (FIRST_MACRO, f32::INFINITY),
    ] {
        unreadable(&|s| set(s, id, value));
    }
    unreadable(&|s| {
        let names = s.len() - MACRO_NAMES_FROM_END;
        s[names..names + MACRO_NAME_LEN].fill(b'x');
    });
}

#[test]
fn master_mono_decides_the_voicing() {
    let mut state = blank();
    assert!(!AltitudeState::parse(&state).unwrap().is_mono());
    set(&mut state, MASTER_MONO, 1.0);
    assert!(AltitudeState::parse(&state).unwrap().is_mono());
}
