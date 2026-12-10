//! Niner: state で載せた音が、本体のエディターで音色を選んだ音と同じであること。

use super::*;
use clack_host::events::event_types::ParamValueEvent;
use plugin_presets::niner::NINER_PARAMS;

/// `clap.params` の `(ID, 正規化された現在値)` を index 順に。
fn clap_ids_and_values(renderer: &mut RealtimeRenderer) -> Vec<(ClapId, f64)> {
    let instance = renderer.plugin_instance_mut();
    let handle = instance.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    (0..params.count(&handle))
        .map(|index| {
            let mut buffer = ParamInfoBuffer::new();
            let info = params.get_info(&handle, index, &mut buffer).unwrap();
            (info.id, params.get_value(&handle, info.id).unwrap())
        })
        .collect()
}

/// `values`（正規化値）を param value event で送る 1 block を回す。
fn send_param_values(renderer: &mut RealtimeRenderer, values: &[(ClapId, f64)]) {
    let mut events = EventBuffer::new();
    for (id, value) in values {
        events.push(&ParamValueEvent::new(0, *id, Pckn::match_all(), *value));
    }
    renderer
        .process_chunk_with_events(BUFFER_SIZE as u32, &events)
        .unwrap();
}

/// 2 音ずつ鳴らし、1 音目どうし・2 音目どうしの最大差。前置きに smoother の落ち着く無音を回す。
fn two_hit_diffs(a: &mut RealtimeRenderer, b: &mut RealtimeRenderer) -> [f32; 2] {
    idle(a);
    idle(b);
    let first = max_diff(&render_hit(a), &render_hit(b));
    [first, max_diff(&render_hit(a), &render_hit(b))]
}

/// 本体のエディターで音色を選ぶのと同じ経路で鳴らした音が、state で載せた音と同じになること。
///
/// エディターは音色の値を正規化して param へ 1 つずつ書く。それを、state で載せた instance が
/// CLAP に見せる正規化値を別の fresh instance へ param value event で送ることで再現する。正規化値は
/// plugin の中で値へ戻されるので、曲線の param が f32 の 1 ulp ほどずれる。state の後に同じ event を
/// 送った instance と比べてこのずれを揃え、音が一致すること（＝違いはこの丸めだけ）を確かめる。
#[test]
#[ignore = "実 Niner CLAP が要る"]
fn the_state_sounds_like_choosing_the_preset_in_the_editor() {
    for preset in &factory_presets() {
        let mut by_state = renderer();
        load(&mut by_state, preset);
        let values = clap_ids_and_values(&mut by_state);
        let mut by_editor = renderer();
        send_param_values(&mut by_editor, &values);
        let mut by_state_then_editor = renderer();
        load(&mut by_state_then_editor, preset);
        send_param_values(&mut by_state_then_editor, &values);
        by_state
            .process_chunk_with_events(BUFFER_SIZE as u32, &EventBuffer::new())
            .unwrap();
        for ((id, sent), (_, now)) in values.iter().zip(clap_ids_and_values(&mut by_editor)) {
            assert!(
                (sent - now).abs() < 1e-6,
                "{} {id:?}: {sent} → {now}",
                preset.name
            );
        }

        let rounding = two_hit_diffs(&mut by_state_then_editor, &mut by_editor);
        let mut by_editor_again = renderer();
        send_param_values(&mut by_editor_again, &values);
        let mut by_state_again = renderer();
        load(&mut by_state_again, preset);
        by_state_again
            .process_chunk_with_events(BUFFER_SIZE as u32, &EventBuffer::new())
            .unwrap();
        let direct = two_hit_diffs(&mut by_state_again, &mut by_editor_again);
        println!(
            "{}: state とエディター経路の最大差 1 音目 {} / 2 音目 {}、丸めを揃えると {} / {}",
            preset.name, direct[0], direct[1], rounding[0], rounding[1]
        );
        assert_eq!(rounding, [0.0; 2], "{}", preset.name);
        assert!(direct[0] < 1e-3, "{}: {direct:?}", preset.name);
    }
}

/// [`NINER_PARAMS`] の範囲が本体の範囲と一致すること。下限・上限ちょうどは正規化値 0・1 に、
/// そのわずかに内側は 0・1 にならない。
#[test]
#[ignore = "実 Niner CLAP が要る"]
fn the_param_ranges_match_the_plugin() {
    let presets = factory_presets();
    let base = preset_named(&presets, "Init");
    // 1 つの param だけを `value` にした音色を載せ、CLAP の正規化値を index 順に返す。
    let probe = |key: &str, value: f32| -> Vec<(String, f64)> {
        let mut preset = base.clone();
        preset.params.insert(key.into(), Value::from(value));
        let mut renderer = renderer();
        load(&mut renderer, &preset);
        clap_values(&mut renderer)
    };
    for param in &NINER_PARAMS {
        let NinerParamKind::Float { min, max } = param.kind else {
            continue;
        };
        let inset = (max - min) * 1e-3;
        let [at_min, above_min, below_max, at_max] =
            [min, min + inset, max - inset, max].map(|value| probe(param.key, value));
        // 4 つの probe で値が変わる CLAP の param は 1 つだけで、それがこの param。
        let moved: Vec<usize> = (0..at_min.len())
            .filter(|index| at_min[*index].1 != at_max[*index].1)
            .collect();
        let [index] = moved.as_slice() else {
            panic!("{}: CLAP で動いた param が {moved:?}", param.key);
        };
        let name = &at_min[*index].0;
        assert_eq!(at_min[*index].1, 0.0, "{} ({name}) の下限", param.key);
        assert!(
            above_min[*index].1 > 0.0,
            "{} ({name}) の下限の内側",
            param.key
        );
        assert!(
            below_max[*index].1 < 1.0,
            "{} ({name}) の上限の内側",
            param.key
        );
        assert!(
            (at_max[*index].1 - 1.0).abs() < 1e-6,
            "{} ({name}) の上限: {}",
            param.key,
            at_max[*index].1
        );
    }
}
