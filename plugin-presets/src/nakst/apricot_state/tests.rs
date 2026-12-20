use super::*;

const OSC_1_COARSE_PITCH: usize = 14;
const OSC_1_UNISON_DETUNE: usize = 27;
const FILTER_CUTOFF: usize = 39;
const MOD_WHEEL: usize = 6;

/// 何もつながっていない state。
fn unconnected() -> Vec<u8> {
    let mut state = vec![0; LENGTH];
    for (offset, value) in clap_state::HEADER {
        state[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    for (_, amount) in matrix_slots().chain(MODULATORS.iter().flat_map(|m| m.assignments).copied())
    {
        set(&mut state, amount, NO_AMOUNT);
    }
    state
}

fn set(state: &mut [u8], id: usize, value: f32) {
    let at = clap_state::PARAMETERS_AT + 4 * id;
    state[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn set_number(state: &mut [u8], id: usize, number: usize) {
    set(state, id, number as f32 / NUMBER_SCALE);
}

/// Matrix の `row` 行目の 1 つ目の割り当て。
fn matrix(state: &mut [u8], row: usize, source: usize, destination: usize) {
    set_number(state, MATRIX_SOURCES + row, source);
    assign(
        state,
        (MATRIX_DESTINATIONS + 2 * row, MATRIX_AMOUNTS + 2 * row),
        destination,
    );
}

fn assign(state: &mut [u8], (destination, amount): (usize, usize), target: usize) {
    set_number(state, destination, target + 1);
    set(state, amount, 0.75);
}

fn reach(state: &[u8]) -> Cc1Reach {
    ApricotState::parse(state).unwrap().cc1()
}

#[test]
fn the_direct_destination_decides_the_reach() {
    let mut state = unconnected();
    assert_eq!(reach(&state), Cc1Reach::Unconnected);
    for (destination, expected) in [
        (FILTER_CUTOFF, Cc1Reach::NonPitch),
        (OSC_1_UNISON_DETUNE, Cc1Reach::NonPitch),
        (OSC_1_COARSE_PITCH, Cc1Reach::FixedPitch),
    ] {
        matrix(&mut state, 0, MOD_WHEEL, destination);
        assert_eq!(reach(&state), expected, "{destination}");
        assert_eq!(
            ApricotState::parse(&state).unwrap().cc1_destinations(),
            BTreeSet::from([destination as u32])
        );
    }
}

#[test]
fn the_second_destination_of_a_matrix_row_belongs_to_the_same_source() {
    let mut state = unconnected();
    matrix(&mut state, 3, MOD_WHEEL, FILTER_CUTOFF);
    assign(
        &mut state,
        (MATRIX_DESTINATIONS + 7, MATRIX_AMOUNTS + 7),
        OSC_1_COARSE_PITCH,
    );
    assert_eq!(reach(&state), Cc1Reach::FixedPitch);
}

#[test]
fn an_assignment_without_an_amount_is_not_a_connection() {
    let mut state = unconnected();
    matrix(&mut state, 0, MOD_WHEEL, OSC_1_COARSE_PITCH);
    set(&mut state, MATRIX_AMOUNTS, NO_AMOUNT);
    assert_eq!(reach(&state), Cc1Reach::Unconnected);
}

#[test]
fn another_source_on_the_pitch_does_not_count_as_cc1() {
    let mut state = unconnected();
    matrix(&mut state, 0, MOD_WHEEL, FILTER_CUTOFF);
    matrix(&mut state, 1, 8, OSC_1_COARSE_PITCH);
    assign(&mut state, LFO_1.assignments[0], OSC_1_COARSE_PITCH);
    assert_eq!(reach(&state), Cc1Reach::NonPitch);
}

#[test]
fn moving_an_amount_affects_only_its_own_destination() {
    for modulator in [ENVELOPE_1, ENVELOPE_2, LFO_1, LFO_2] {
        let mut state = unconnected();
        let [first, second] = [modulator.assignments[0], modulator.assignments[1]];
        assign(&mut state, first, OSC_1_COARSE_PITCH);
        assign(&mut state, second, FILTER_CUTOFF);
        // 保存値が 0% でも、CC1 が amount を動かせば音程が揺れる。
        set(&mut state, first.1, NO_AMOUNT);
        matrix(&mut state, 0, MOD_WHEEL, first.1);
        assert_eq!(reach(&state), Cc1Reach::Vibrato, "{modulator:?}");
        matrix(&mut state, 0, MOD_WHEEL, second.1);
        assert_eq!(reach(&state), Cc1Reach::NonPitch, "{modulator:?}");
    }
}

#[test]
fn moving_a_modulator_affects_everything_it_is_connected_to() {
    for (numbers, modulator) in [
        (&[5][..], AMP_ENVELOPE),
        (&[3], ENVELOPE_1),
        (&[4], ENVELOPE_2),
        (&[1, 11], LFO_1),
        (&[2, 12], LFO_2),
    ] {
        for &number in numbers {
            let mut state = unconnected();
            matrix(&mut state, 0, MOD_WHEEL, modulator.parameters.0);
            assert_eq!(reach(&state), Cc1Reach::NonPitch, "{number}");
            matrix(&mut state, 1, number, OSC_1_COARSE_PITCH);
            assert_eq!(reach(&state), Cc1Reach::Vibrato, "{number}");
        }
    }
}

#[test]
fn a_modulator_is_followed_through_other_modulators_even_in_a_loop() {
    let mut state = unconnected();
    matrix(&mut state, 0, MOD_WHEEL, LFO_1.parameters.0);
    assign(&mut state, LFO_1.assignments[0], LFO_2.parameters.0);
    assign(&mut state, LFO_2.assignments[0], LFO_1.parameters.0);
    assert_eq!(reach(&state), Cc1Reach::NonPitch);
    assign(&mut state, LFO_2.assignments[1], OSC_1_COARSE_PITCH);
    assert_eq!(reach(&state), Cc1Reach::Vibrato);
}

#[test]
fn an_unverified_shape_is_an_error() {
    let state = unconnected();
    assert!(ApricotState::parse(&state[1..]).is_err());
    assert!(ApricotState::parse(&[state.as_slice(), &[0]].concat()).is_err());
    for (id, value) in [
        (MATRIX_SOURCES, (LAST_SOURCE + 1) as f32 / NUMBER_SCALE),
        (MATRIX_DESTINATIONS, (PARAMETERS + 1) as f32 / NUMBER_SCALE),
        (MATRIX_DESTINATIONS, 0.5 / NUMBER_SCALE),
        (MATRIX_DESTINATIONS, f32::NAN),
        (MATRIX_AMOUNTS, 1.5),
    ] {
        let mut state = state.clone();
        set(&mut state, id, value);
        assert!(ApricotState::parse(&state).is_err(), "{id}: {value}");
    }
    for (at, _) in clap_state::HEADER {
        let mut state = state.clone();
        state[at] ^= 1;
        assert!(ApricotState::parse(&state).is_err(), "{at}");
    }
}

#[test]
fn master_mono_decides_the_voicing() {
    let mut state = unconnected();
    assert!(!ApricotState::parse(&state).unwrap().is_mono());
    set(&mut state, MASTER_MONO, 1.0);
    assert!(ApricotState::parse(&state).unwrap().is_mono());
}
