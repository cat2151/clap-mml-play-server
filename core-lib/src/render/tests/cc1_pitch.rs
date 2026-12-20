//! CC1 を動かしたときの実際の音程を測り、接続から読んだ分類と照合する。
use super::*;
use crate::Cc1Reach;

const MOD_WHEEL: u8 = 1;
const SETTLE_BLOCKS: usize = 10;
const NOTE_BLOCKS: usize = 188;
const ATTACK_FRAMES: usize = 9_600;
const WINDOW: usize = 4_096;
const HOP: usize = 2_048;
const LAGS: std::ops::Range<usize> = 24..1_000;
const ONSET_LEVEL: f32 = 0.01;
const ONSET_WINDOW: usize = 1_024;
const ONSET_LAGS: std::ops::Range<usize> = 24..400;
/// 周期らしさが一番高い山に対する、もっと短い周期の山を採る下限。倍の周期を拾わないため。
const FIRST_PEAK_RATIO: f32 = 0.93;
/// 同じ CC1 どうしで許す音程の差（cent）。
const SAME_PITCH_CENTS: f32 = 4.0;
const MOVED_PITCH_CENTS: f32 = 10.0;

pub(super) fn assert_pitch_follows(
    patch: &str,
    plugin_id: &str,
    entry: &PluginEntry,
    state: &[u8],
    expected: Cc1Reach,
) {
    let [control, moved] = control_and_moved(plugin_id, entry, state);
    eprintln!("{patch}: control {control:.1} / CC1 {moved:.1} cent");
    assert!(control < SAME_PITCH_CENTS, "{patch}: 対照が揃わない");
    if matches!(expected, Cc1Reach::Unconnected | Cc1Reach::NonPitch) {
        assert!(moved < SAME_PITCH_CENTS, "{patch}");
    } else {
        assert!(moved > MOVED_PITCH_CENTS, "{patch}");
    }
}

/// CC1 = 0 どうしと、CC1 = 0 と 127 の、音程の差（cent）。
pub(super) fn control_and_moved(plugin_id: &str, entry: &PluginEntry, state: &[u8]) -> [f32; 2] {
    let [first, again, wheel] =
        [0, 0, 127].map(|value| pitch_range(&play(plugin_id, entry, state, value)));
    [difference(first, again), difference(first, wheel)]
}

fn difference(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs())
}

/// 鳴り出しの一瞬の音程の、CC1 = 0 どうしと、CC1 = 0 と 127 の差（cent）。
/// 短い envelope が音程を動かす音色は、[`control_and_moved`] の範囲では差が出ない。
pub(super) fn control_and_moved_at_onset(
    plugin_id: &str,
    entry: &PluginEntry,
    state: &[u8],
) -> [f32; 2] {
    let [first, again, wheel] = [0, 0, 127].map(|value| {
        let mono = play(plugin_id, entry, state, value);
        let start = mono.iter().position(|s| s.abs() > ONSET_LEVEL).unwrap();
        cents(&mono[start..], ONSET_WINDOW, ONSET_LAGS)
    });
    [(first - again).abs(), (first - wheel).abs()]
}

/// CC1 を `value` にして C4 を 2 秒鳴らした音。
fn play(plugin_id: &str, entry: &PluginEntry, state: &[u8], value: u8) -> Vec<f32> {
    let config = test_config_with_plugin_id(plugin_id);
    let mut renderer = RealtimeRenderer::new(&config, entry).unwrap();
    load_plugin_state(renderer.plugin_instance_mut(), state).unwrap();
    let mut render = |events: &[[u8; 3]]| renderer.render_live_chunk(events).unwrap();
    for _ in 0..SETTLE_BLOCKS {
        render(&[]);
    }
    render(&[[0xb0, MOD_WHEEL, value]]);
    for _ in 0..SETTLE_BLOCKS {
        render(&[]);
    }
    let mut samples = render(&[[0x90, 60, 100]]);
    for _ in 1..NOTE_BLOCKS {
        samples.extend(render(&[]));
    }
    samples.chunks(2).map(|frame| frame[0] + frame[1]).collect()
}

/// 音程（cent）の下側と上側の 5% 点。
fn pitch_range(mono: &[f32]) -> [f32; 2] {
    let mut cents: Vec<f32> = (ATTACK_FRAMES..mono.len() - WINDOW - LAGS.end)
        .step_by(HOP)
        .map(|at| cents(&mono[at..], WINDOW, LAGS))
        .collect();
    cents.sort_by(f32::total_cmp);
    let edge = cents.len() / 20;
    [cents[edge], cents[cents.len() - 1 - edge]]
}

fn cents(samples: &[f32], window: usize, lags: std::ops::Range<usize>) -> f32 {
    let likeness: Vec<f32> = (0..=lags.end)
        .map(|lag| {
            let (mut product, mut energy) = (0.0, f32::MIN_POSITIVE);
            for i in 0..window - 1 {
                let (a, b) = (samples[i], samples[i + lag]);
                product += a * b;
                energy += a * a + b * b;
            }
            2.0 * product / energy
        })
        .collect();
    let peaks: Vec<usize> = lags
        .filter(|&lag| likeness[lag] > likeness[lag - 1] && likeness[lag] >= likeness[lag + 1])
        .collect();
    let highest = peaks.iter().map(|&lag| likeness[lag]).fold(0.0, f32::max);
    let lag = *peaks
        .iter()
        .find(|&&lag| highest > 0.0 && likeness[lag] >= FIRST_PEAK_RATIO * highest)
        .expect("音程が読めない");
    let (before, at, after) = (likeness[lag - 1], likeness[lag], likeness[lag + 1]);
    let period = lag as f32 + (before - after) / (2.0 * (before - 2.0 * at + after));
    1200.0 * (SAMPLE_RATE as f32 / period).log2()
}
