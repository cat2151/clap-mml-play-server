//! Niner: host の transport が再生→停止→再生と動いても、内蔵 sequencer が鳴らないこと。

use super::*;
use cmrt_timeline::ConstantTempoTimeline;

use crate::midi::{MidiEvent, SmfTempoChange, TimedMidiEvent};

/// 拍ごとに 1 音を置いた 2 秒の曲（`notes` が false なら音符なし）。120 BPM の tempo map 付き。
fn song(notes: bool) -> RealtimePlaybackSchedule {
    let beat = SAMPLE_RATE as u64 / 2;
    let events = if notes {
        (0..4)
            .map(|index| TimedMidiEvent {
                sample_pos: index * beat,
                message: MidiEvent::NoteOn {
                    channel: 0,
                    key: 36,
                    velocity: 127,
                },
            })
            .collect()
    } else {
        Vec::new()
    };
    let tempo = SmfTempoChange {
        at_seconds: 0.0,
        tempo_bpm: 120.0,
        numerator: 4,
        denominator: 4,
    };
    RealtimePlaybackSchedule::with_tempo_map(events, 4 * beat, &[tempo], 0)
}

fn play(renderer: &mut RealtimeRenderer, mut schedule: RealtimePlaybackSchedule) -> Vec<f32> {
    let mut samples = Vec::new();
    while let Some(chunk) = renderer.render_next_chunk(&mut schedule).unwrap() {
        samples.extend(chunk);
    }
    samples
}

/// 音符の無い曲を再生→停止→再生し、`[1 曲目, 間, 2 曲目, transport だけの block 列]` の peak を返す。
fn silent_song_peaks(preset: Option<&NinerFactoryPreset>) -> [f32; 4] {
    let mut renderer = renderer();
    if let Some(preset) = preset {
        load(&mut renderer, preset);
    }
    let first = play(&mut renderer, song(false));
    let gap = idle(&mut renderer);
    let second = play(&mut renderer, song(false));
    // 曲を介さず、再生中の transport だけを渡す block 列でも同じことが起きるか。
    let timeline = ConstantTempoTimeline::new(120.0, 4, 4).unwrap();
    let sample_rate = SampleRate::new(SAMPLE_RATE).unwrap();
    let mut timeline_only = Vec::new();
    for index in 0..NOTE_BLOCKS as u64 {
        let block = BlockSpan::new(
            SamplePosition(index * BUFFER_SIZE as u64),
            BUFFER_SIZE as u32,
        )
        .unwrap();
        let timing = process_block_timing(block, sample_rate, &timeline);
        timeline_only.extend(renderer.render_live_chunk_with_timing(&[], timing).unwrap());
    }
    [
        peak(&first),
        peak(&gap),
        peak(&second),
        peak(&timeline_only),
    ]
}

/// 内蔵 sequencer は、transport が再生→停止と動いた後の再生で、音符と無関係に pattern を鳴らす。
/// factory 音色の state は pattern を空にするので、音符の無い区間は無音のまま。
#[test]
#[ignore = "実 Niner CLAP が要る"]
fn the_internal_pattern_stays_silent_across_play_stop_play() {
    let presets = factory_presets();
    let kick = preset_named(&presets, "909");

    let untouched = silent_song_peaks(None);
    println!("本体の既定の state: 1 曲目 / 間 / 2 曲目 / transport のみ = {untouched:?}");
    let factory = silent_song_peaks(Some(kick));
    println!("factory 音色の state: 1 曲目 / 間 / 2 曲目 / transport のみ = {factory:?}");
    assert!(
        untouched[2] > 0.01,
        "本体の既定の pattern が 2 曲目で鳴らない: {untouched:?}"
    );
    assert_eq!(factory, [0.0; 4]);

    // 音符はそのまま鳴る。
    let mut renderer = renderer();
    load(&mut renderer, kick);
    play(&mut renderer, song(true));
    idle(&mut renderer);
    let second = play(&mut renderer, song(true));
    let beat = SAMPLE_RATE as usize / 2;
    for index in 0..4 {
        let window = &second[2 * index * beat..2 * (index * beat + beat / 4)];
        assert!(peak(window) > 0.01, "2 曲目の {index} 拍目が鳴らない");
    }
}
