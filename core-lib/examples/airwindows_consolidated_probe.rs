//! Airwindows Consolidated の state で effect を 1 件ずつ選び、plugin が保存し直した
//! state を読み戻して、要求した effect が選ばれたかを確かめる。
//!
//! ```text
//! cargo run --release -p cmrt-core --example airwindows_consolidated_probe -- \
//!     "<CLAP のパス>" <effect 名の一覧（1 行 1 件）> <結果 JSON の出力先>
//! ```
//!
//! Consolidated は state の `currentProcessorName` が未知だと何も言わず直前の effect の
//! ままになる。一覧は重複なしなので、各要求の直前の effect は要求と別名になり、
//! 黙って直前に留まったことを読み戻しで見分けられる。一覧の後ろに、選べないはずの名前
//! （[`UNKNOWN_NAMES`]）も流して、この見分けが働くことを確かめる。
//!
//! 結果 JSON は要求ごとに、読み戻した名前・CLAP param の名前と現在値と既定値・
//! 1 block 通した出力が有限か、を持つ。期待との突き合わせは呼び出し側で行う。

use std::process::ExitCode;

use anyhow::{Context, Result};
use cmrt_core::effect::EffectRenderer;
use cmrt_core::surge_fx_preset::juce_xml;
use cmrt_core::{load_entry, probe_plugin_capabilities};
use xmltree::{Element, EmitterConfig};

const PLUGIN_ID: &str = "com.airwindows.consolidated";
const ROOT_TAG: &str = "awconsolidated";
const NAME_ATTRIBUTE: &str = "currentProcessorName";
const SAMPLE_RATE: f64 = 48_000.0;
const BUFFER_SIZE: usize = 512;
/// 登録に無い名前。大文字小文字だけ違う名前も、完全一致で引くなら選べない。
const UNKNOWN_NAMES: [&str; 3] = ["cmrt-no-such-effect", "", "console8channelin"];

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [plugin_path, names_path, out_path] = args.as_slice() else {
        anyhow::bail!(
            "usage: airwindows_consolidated_probe <CLAP のパス> <effect 名の一覧> <結果 JSON>"
        );
    };
    let report = probe_plugin_capabilities(plugin_path, Some(PLUGIN_ID))?;
    println!(
        "descriptor: id={} version={} factories={:?}",
        report.selected.id, report.selected.version, report.factories
    );
    println!(
        "audio ports: in={} out={} main_out_ch={} rejected={:?}",
        report.audio_input_ports,
        report.audio_output_ports,
        report.main_output_channels,
        report.rejected
    );

    let names_text =
        std::fs::read_to_string(names_path).with_context(|| format!("{names_path} が読めない"))?;
    let mut requests: Vec<(String, bool)> = names_text
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| (line.to_string(), true))
        .collect();
    requests.extend(UNKNOWN_NAMES.iter().map(|name| (name.to_string(), false)));

    let entry = load_entry(plugin_path)?;
    let mut renderer = EffectRenderer::new(&entry, PLUGIN_ID, SAMPLE_RATE, BUFFER_SIZE)?;
    let init_xml = juce_xml::decode(renderer.init_state())?;
    println!("init state: {init_xml}");
    let template = Element::parse(init_xml.as_bytes()).context("init state の XML")?;
    anyhow::ensure!(
        template.name == ROOT_TAG,
        "init state の root が {}",
        template.name
    );
    let mut previous = selected_name(&mut renderer)?;
    renderer.ensure_active()?;

    let mut rows = Vec::with_capacity(requests.len());
    for (requested, listed) in &requests {
        let mut state = template.clone();
        state
            .attributes
            .insert(NAME_ATTRIBUTE.to_string(), requested.clone());
        let mut xml = Vec::new();
        state.write_with_config(
            &mut xml,
            EmitterConfig::new().write_document_declaration(false),
        )?;
        let load_error = renderer
            .load_state(&juce_xml::encode(std::str::from_utf8(&xml)?))
            .err()
            .map(|error| format!("{error:#}"));
        let readback = selected_name(&mut renderer)?;
        let values = renderer.param_values();
        let defaults = renderer.param_defaults();
        let mut block = probe_block();
        let process_error = renderer.process(&mut block, None).err();
        let finite = block.iter().all(|sample| sample.is_finite());
        rows.push(serde_json::json!({
            "requested": requested,
            "listed": listed,
            "previous": previous,
            "readback": readback,
            "load_error": load_error,
            "process_error": process_error.map(|error| error.to_string()),
            "output_finite": finite,
            "params": values.iter().zip(&defaults).map(|((name, value), (_, default))| {
                serde_json::json!({"name": name, "value": value, "default": default})
            }).collect::<Vec<_>>(),
        }));
        previous = readback;
    }
    std::fs::write(out_path, serde_json::to_string_pretty(&rows)?)
        .with_context(|| format!("{out_path} に書けない"))?;
    println!("{} 件を {out_path} に書いた", rows.len());
    Ok(())
}

/// plugin が保存し直した state の `currentProcessorName`。
fn selected_name(renderer: &mut EffectRenderer) -> Result<String> {
    let xml = juce_xml::decode(&renderer.save_state()?)?;
    let root = Element::parse(xml.as_bytes()).context("保存した state の XML")?;
    root.attributes
        .get(NAME_ATTRIBUTE)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("保存した state に {NAME_ATTRIBUTE} が無い: {xml}"))
}

/// 220 Hz・-12 dBFS 程度の正弦波 1 block（interleaved stereo）。
fn probe_block() -> Vec<f32> {
    (0..BUFFER_SIZE)
        .flat_map(|frame| {
            let t = frame as f64 / SAMPLE_RATE;
            let sample = (0.25 * (2.0 * std::f64::consts::PI * 220.0 * t).sin()) as f32;
            [sample, sample]
        })
        .collect()
}
