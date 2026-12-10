//! Niner: 本体に埋め込まれた factory 音色を state として載せ、読み戻し・復元・発音できること。
//!
//! `CMRT_TEST_NINER_CLAP` に CLAP のパスを渡す。`CMRT_TEST_NINER_OUT_DIR` を渡すと、音色ごとの
//! 試聴用 WAV と、要求値・読み戻し値・音の指標をまとめた `niner_ledger.json` をそこへ書く。

use super::*;
use clack_extensions::params::{ParamInfoBuffer, PluginParams};
use plugin_presets::niner::{
    factory_presets_in_binary, niner_state_blob, param_of, NinerFactoryPreset, NinerParamKind,
    NINER_PLUGIN_ID,
};
use serde_json::{Map, Value};

const NINER_CLAP_ENV: &str = "CMRT_TEST_NINER_CLAP";
const NINER_OUT_DIR_ENV: &str = "CMRT_TEST_NINER_OUT_DIR";

/// Niner 1.0.1 の factory 音色（本体の一覧の順）。
const FACTORY_NAMES: [&str; 14] = [
    "Clean Sub",
    "Punchy Techno",
    "909-ish",
    "808",
    "909",
    "hh",
    "Init",
    "overdose",
    "psy",
    "sd1",
    "sd2",
    "tight",
    "clap",
    "niner",
];

/// 1 音ぶんの描画長（block 数）。factory で最も長い decay（808 の約 2 秒）が収まる長さ。
const NOTE_BLOCKS: usize = 2 * SAMPLE_RATE as usize / BUFFER_SIZE + 1;

/// Niner は instance ごとに、プロセスが終わるまで回り続ける thread を立てる。instance を消した後に
/// DLL を解放するとその thread が解放済みのコードへ戻ってプロセスが落ちる（0xC0000005）ので、
/// entry はテストのプロセスが終わるまで持ち続ける。
fn entry() -> &'static PluginEntry {
    static ENTRY: std::sync::OnceLock<PluginEntry> = std::sync::OnceLock::new();
    ENTRY.get_or_init(|| load_entry(&plugin_path(NINER_CLAP_ENV)).unwrap())
}

fn renderer() -> RealtimeRenderer {
    RealtimeRenderer::new(&test_config_with_plugin_id(NINER_PLUGIN_ID), entry()).unwrap()
}

fn factory_presets() -> Vec<NinerFactoryPreset> {
    let binary = std::fs::read(plugin_path(NINER_CLAP_ENV)).unwrap();
    factory_presets_in_binary(&binary)
}

fn preset_named<'a>(presets: &'a [NinerFactoryPreset], name: &str) -> &'a NinerFactoryPreset {
    presets.iter().find(|preset| preset.name == name).unwrap()
}

fn load(renderer: &mut RealtimeRenderer, preset: &NinerFactoryPreset) {
    let blob = niner_state_blob(preset).unwrap();
    load_plugin_state(renderer.plugin_instance_mut(), &blob).unwrap();
}

/// Note On を 1 つ送り、[`NOTE_BLOCKS`] block 描く（Niner は one-shot なので Note Off は送らない）。
fn render_hit(renderer: &mut RealtimeRenderer) -> Vec<f32> {
    let mut samples = renderer.render_live_chunk(&[[0x90, 36, 127]]).unwrap();
    for _ in 1..NOTE_BLOCKS {
        samples.extend(renderer.render_live_chunk(&[]).unwrap());
    }
    samples
}

/// `clap.params` の `(名前, 正規化された現在値)` を index 順に。
fn clap_values(renderer: &mut RealtimeRenderer) -> Vec<(String, f64)> {
    let instance = renderer.plugin_instance_mut();
    let handle = instance.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    (0..params.count(&handle))
        .map(|index| {
            let mut buffer = ParamInfoBuffer::new();
            let info = params.get_info(&handle, index, &mut buffer).unwrap();
            let value = params.get_value(&handle, info.id).unwrap();
            (String::from_utf8_lossy(info.name).into_owned(), value)
        })
        .collect()
}

/// plugin が保存し直した state の `(params, fields)`。state は 8 byte の長さ + JSON。
fn saved_state(renderer: &mut RealtimeRenderer) -> (Map<String, Value>, Value) {
    let state = save_plugin_state(renderer.plugin_instance_mut()).unwrap();
    let length = u64::from_le_bytes(state[..8].try_into().unwrap());
    assert_eq!(length as usize, state.len() - 8);
    let state: Value = serde_json::from_slice(&state[8..]).unwrap();
    (
        state["params"].as_object().unwrap().clone(),
        state["fields"].clone(),
    )
}

/// 要求した値（数は範囲へ丸めた f32）が、保存し直した state に同じ値で残っていない key。
fn readback_mismatches(preset: &NinerFactoryPreset, saved: &Map<String, Value>) -> Vec<String> {
    preset
        .params
        .iter()
        .filter(|(key, requested)| {
            let param = param_of(key).unwrap();
            let slot = &saved[param.id];
            match (param.kind, requested) {
                (NinerParamKind::Float { min, max }, Value::Number(number)) => {
                    slot["f32"].as_f64().map(|value| value as f32)
                        != Some((number.as_f64().unwrap() as f32).clamp(min, max))
                }
                (_, requested) => slot["bool"] != **requested,
            }
        })
        .map(|(key, _)| key.clone())
        .collect()
}

fn rms(samples: &[f32]) -> f64 {
    (samples.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
}

/// 振幅が peak の 1/1000 を最後に超えた時刻（秒）。
fn audible_length(samples: &[f32]) -> f64 {
    let threshold = peak(samples) / 1000.0;
    let last = samples
        .iter()
        .rposition(|sample| sample.abs() > threshold)
        .unwrap_or(0);
    (last / 2) as f64 / SAMPLE_RATE
}

fn max_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .fold(0.0_f32, |max, (a, b)| max.max((a - b).abs()))
}

fn out_dir() -> Option<std::path::PathBuf> {
    std::env::var_os(NINER_OUT_DIR_ENV).map(std::path::PathBuf::from)
}

#[test]
#[ignore = "実 Niner CLAP が要る"]
fn the_installed_binary_carries_the_factory_presets() {
    let presets = factory_presets();
    let names: Vec<&str> = presets.iter().map(|preset| preset.name.as_str()).collect();
    assert_eq!(names, FACTORY_NAMES);
    let mut renderer = renderer();
    let (template, _) = saved_state(&mut renderer);
    let mut expected: Vec<&str> = template.keys().map(String::as_str).collect();
    expected.sort_unstable();
    for preset in &presets {
        // 全件が本体の param を 1 つ残らず指定している。
        let mut ids: Vec<&str> = preset
            .params
            .keys()
            .map(|key| param_of(key).unwrap().id)
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, expected, "{}", preset.name);
    }
}

/// 全音色を同じ instance で続けて切り替え、毎回、要求値の読み戻し・発音・
/// fresh instance への state 復元が一致することを確かめる。
#[test]
#[ignore = "実 Niner CLAP が要る"]
fn every_factory_preset_applies_reads_back_restores_and_sounds() {
    let presets = factory_presets();
    assert_eq!(presets.len(), FACTORY_NAMES.len());
    let mut switching = renderer();
    let mut previous_clap = clap_values(&mut switching);
    let mut previous_saved = saved_state(&mut switching).0;
    let mut ledger = Vec::new();
    let mut hits: Vec<(String, Vec<f32>)> = Vec::new();

    // 一覧順に続けて切り替える。隣り合う 2 件は必ず別音色で、`Init` も途中に挟まる。
    for preset in &presets {
        load(&mut switching, preset);

        let (saved, fields) = saved_state(&mut switching);
        let mismatches = readback_mismatches(preset, &saved);
        assert!(mismatches.is_empty(), "{}: {mismatches:?}", preset.name);
        assert_eq!(fields["seq_steps"], "0", "{}", preset.name);

        // 台帳用: 前の音色から変わった param の数。範囲外の値（例: 下限 1 ms に 0 ms）は CLAP の
        // 正規化値では端に丸められるので、state で変わっても CLAP では変わらないことがある。
        let clap = clap_values(&mut switching);
        let changed_clap = clap
            .iter()
            .zip(&previous_clap)
            .filter(|((_, now), (_, before))| now != before)
            .count();
        let changed_saved = saved
            .iter()
            .filter(|(id, value)| previous_saved[id.as_str()] != **value)
            .count();

        let hit = render_hit(&mut switching);
        assert!(
            hit.iter().all(|sample| sample.is_finite()),
            "{}",
            preset.name
        );
        assert!(peak(&hit) > 0.01, "{}: 鳴っていない", preset.name);

        // 保存し直した state を fresh instance へ戻した音は、組んだ state を fresh instance へ
        // 載せた音と同じ。CLAP から見える値も、切り替えた instance・復元した instance・
        // fresh instance で同じ（切り替えた instance が前の音色の値に留まっていない）。
        let resaved = save_plugin_state(switching.plugin_instance_mut()).unwrap();
        let mut restored = renderer();
        load_plugin_state(restored.plugin_instance_mut(), &resaved).unwrap();
        assert_eq!(saved_state(&mut restored).0, saved, "{}", preset.name);
        let mut fresh = renderer();
        load(&mut fresh, preset);
        let fresh_clap = clap_values(&mut fresh);
        assert_eq!(clap, fresh_clap, "{}", preset.name);
        assert_eq!(clap_values(&mut restored), fresh_clap, "{}", preset.name);
        let restored_hit = render_hit(&mut restored);
        let fresh_hit = render_hit(&mut fresh);
        let restore_diff = max_diff(&restored_hit, &fresh_hit);
        // 切り替えた instance の音は、Drift が 0 の音色でだけ fresh instance と同じになる。
        // Drift は打鍵ごとに乱数を進めて揺らす機能で、乱数は state の load で巻き戻らない。
        let drift = preset.params["drift_amount"].as_f64().unwrap();
        let switch_diff = max_diff(&hit, &fresh_hit);

        ledger.push(serde_json::json!({
            "name": preset.name,
            "state_params_changed_from_previous": changed_saved,
            "clap_params_changed_from_previous": changed_clap,
            "peak": peak(&hit),
            "rms": rms(&hit),
            "audible_seconds": audible_length(&hit),
            "restore_max_diff": restore_diff,
            "drift_amount": drift,
            "switch_vs_fresh_max_diff": switch_diff,
            "requested": preset.params,
            "readback": saved,
        }));
        if let Some(dir) = out_dir() {
            crate::write_wav(
                &hit,
                SAMPLE_RATE as u32,
                dir.join(format!("{}.wav", preset.name)),
            )
            .unwrap();
        }
        assert!(
            restore_diff < 1e-4,
            "{}: 復元後の音が {restore_diff} 違う",
            preset.name
        );
        if drift == 0.0 {
            assert!(
                switch_diff < 1e-4,
                "{}: 切り替えた音が fresh instance と {switch_diff} 違う",
                preset.name
            );
        }
        hits.push((preset.name.clone(), hit));
        previous_clap = clap;
        previous_saved = saved;
    }

    // どの 2 音色も別の音になる（どこかで前の音色や Init に落ちていない）。
    for (index, (name, hit)) in hits.iter().enumerate() {
        for (other_name, other) in &hits[index + 1..] {
            assert!(
                max_diff(hit, other) > 1e-3,
                "{name} と {other_name} が同じ音"
            );
        }
    }
    if let Some(dir) = out_dir() {
        std::fs::write(
            dir.join("niner_ledger.json"),
            serde_json::to_string_pretty(&ledger).unwrap(),
        )
        .unwrap();
    }
}

/// 曲と曲の間の、transport を渡さない live block（server が再生していない間に回すのと同じ）。
fn idle(renderer: &mut RealtimeRenderer) -> Vec<f32> {
    let mut samples = Vec::new();
    for _ in 0..NOTE_BLOCKS {
        samples.extend(renderer.render_live_chunk(&[]).unwrap());
    }
    samples
}

mod catalog;
mod editor;
mod transport;
