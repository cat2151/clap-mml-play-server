//! オフラインレンダリングループ

mod live;
mod silence;

use std::time::{Duration, Instant};

use anyhow::Result;
use clack_host::events::event_types::{NoteOffEvent, NoteOnEvent};
use clack_host::prelude::*;
use cmrt_clack_timeline::{process_block_timing, ProcessBlockTiming};
use cmrt_timeline::{BlockSpan, FreeRunningTimeline, SamplePosition, SampleRate};

use crate::host::MidiRenderHost;
use crate::patch_tag::parse_patch_wire;
use crate::sforzando::SfzStreaming;
use crate::CoreConfig;
use cmrt_server_config::PatchForm;

mod apricot_patch;
mod capability_probe;
mod cartridge_patch;
mod descriptor;
mod floe_preset;
mod instance;
mod lifecycle;
mod niner_patch;
mod offline;
mod parallel;
mod patch_state;
mod patch_switch;
mod playback;
mod prepared_state;
pub(crate) use prepared_state::prepare_native_state;
mod h2p_patch;
mod jc303_patch;
mod obxf_patch;
mod process;
mod process_inputs;
mod serial_instantiation;
mod sfz_state;
mod six_sines_patch;
mod voicing_probe;
mod vvp_patch;
use descriptor::{probe_capabilities, resolve_note_dialect, NoteEventDialect, PluginCapabilities};
use floe_preset::{ensure_floe_capable, load_floe_state};
use h2p_patch::load_h2p_state;
pub(crate) use instance::create_plugin_instance_without_patch;
use jc303_patch::load_jc303_state;
use patch_state::{ensure_accepts_generic_state_file, load_patch};
pub(crate) use patch_state::{load_plugin_state, save_plugin_state};
use process_inputs::{input_buffer, push_offline_note_event};
use sfz_state::load_initial_sfz_state;
use silence::ActiveNotes;
use six_sines_patch::{ensure_six_sines_capable, load_six_sines_state};
use vvp_patch::{ensure_vvp_capable, load_vvp_state};

pub use capability_probe::{probe_plugin_capabilities, PluginProbeReport, ProbedDescriptor};
pub use descriptor::{select_descriptor, SelectedDescriptor};
pub use live::LiveMidiEvent;
pub use serial_instantiation::plugin_requires_serial_instantiation;

#[cfg(test)]
mod tests;
pub use offline::{render, render_to_memory};
pub use parallel::{create_renderers_parallel, RendererCreated, RendererHandoff, RendererSpec};
pub use playback::RealtimePlaybackSchedule;

pub struct RealtimeRenderer {
    plugin_instance: Option<PluginInstance<MidiRenderHost>>,
    processor: Option<StartedPluginAudioProcessor<MidiRenderHost>>,
    /// パッチロード前の初期 state（Init Saw）。set_patch(None) で復元する。
    init_state: Option<Vec<u8>>,
    /// 現在ロードされているパッチのパス。None は初期 state。
    /// 呼び出し側が要求した値をそのまま持つ（cartridge の正規化前）。
    current_patch: Option<String>,
    /// プラグインへ送り済みの cartridge program（cartridge の path と 0-based index）。
    /// `None` は「cartridge 由来の voice が載っていない」。
    loaded_program: Option<(String, u8)>,
    /// 直近に読んだ cartridge。同じ cartridge の別 program へ移るときの読み直しを省く
    /// ためだけの cache で、プラグインの状態とは無関係。
    cartridge_cache: Option<(String, crate::dx7::Dx7Cartridge)>,
    plugin_id: String,
    /// `activate()` の前に読んだプラグインの能力。port と event の組み立てはこれに従う。
    capabilities: PluginCapabilities,
    /// note event の方言。Surge XT は CLAP、Dexed は MIDI。
    note_dialect: NoteEventDialect,
    buf_size: usize,
    /// audio input port を持たないプラグイン（Dexed）では空のまま使わない。
    in_left: Vec<f32>,
    in_right: Vec<f32>,
    out_left: Vec<f32>,
    out_right: Vec<f32>,
    input_ports: AudioPorts,
    output_ports: AudioPorts,
    output_events_buf: EventBuffer,
    /// live 経路で実際に process 済みの note。停止時はこの分だけ NoteOff を送る。
    active_notes: ActiveNotes,
    /// 次の live block の頭で、process 済みの全 note へ NoteOff を流す予約。
    release_in_next_block: bool,
    /// CLAP `steady_time` is activation-local and never moves backwards, including across a
    /// musical transport reset or a patch probe.
    process_cursor_samples: u64,
    sample_rate: SampleRate,
}

/// `RealtimeRenderer::new_with_timing` が返す、インスタンス生成の内訳。
///
/// サーバー起動時間の大部分は CLAP インスタンスの生成が占めるため、その中の
/// どの操作が支配的かを呼び出し側から計測できるようにしている。ログ形式を
/// ライブラリ側に持ち込まないよう、値を返すだけにしてある。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RendererInitTiming {
    /// `select_descriptor()`（factory 取得 + descriptor 走査）。
    pub plugin_id: Duration,
    /// CLAP の `create_plugin()` + `init()`。
    pub instantiate: Duration,
    /// 初期 state のスナップショット。
    pub save_state: Duration,
    /// `cfg.patch_path` が `Some` のときのみ非ゼロ。
    pub load_patch: Duration,
    /// `activate()`。
    pub activate: Duration,
    /// `start_processing()`。
    pub start_processing: Duration,
    /// 上記すべてとバッファ確保を含む合計。
    pub total: Duration,
}

impl RealtimeRenderer {
    pub fn new(cfg: &CoreConfig, entry: &PluginEntry) -> Result<Self> {
        Self::new_with_timing(cfg, entry).map(|(renderer, _)| renderer)
    }

    /// `new()` と同じ処理を行い、内訳の所要時間も返す。
    pub fn new_with_timing(
        cfg: &CoreConfig,
        entry: &PluginEntry,
    ) -> Result<(Self, RendererInitTiming)> {
        Self::build(cfg, entry, SfzStreaming::PluginDefault)
    }

    /// faster-than-realtime の offline render 用。`new()` との違いは、sforzando の `.sfz` を
    /// サンプル全体を load 時に読む設定（[`SfzStreaming::Disabled`]）で読むことだけ。
    pub fn new_for_offline(cfg: &CoreConfig, entry: &PluginEntry) -> Result<Self> {
        Self::build(cfg, entry, SfzStreaming::Disabled).map(|(renderer, _)| renderer)
    }

    /// State captured after CLAP init and before loading any patch.
    pub fn initial_state(&self) -> Option<&[u8]> {
        self.init_state.as_deref()
    }

    fn build(
        cfg: &CoreConfig,
        entry: &PluginEntry,
        sfz_streaming: SfzStreaming,
    ) -> Result<(Self, RendererInitTiming)> {
        let started = Instant::now();
        let mut timing = RendererInitTiming::default();

        let step = Instant::now();
        let descriptor = select_descriptor(entry, cfg.plugin_id.as_deref())?;
        timing.plugin_id = step.elapsed();

        let step = Instant::now();
        let mut plugin_instance = create_plugin_instance_without_patch(entry, &descriptor)?;
        timing.instantiate = step.elapsed();

        // capability は `activate()` の前に main thread から読む（CLAP の規約）。
        let capabilities = probe_capabilities(&mut plugin_instance, &descriptor)?;
        let note_dialect = resolve_note_dialect(&capabilities, &descriptor)?;

        // パッチ未指定の再生で初期音色（Init Saw）へ戻せるよう、ロード前の state を取っておく。
        // state extension が無いプラグインでは None（set_patch(None) がエラーになるだけ）。
        let step = Instant::now();
        let init_state = save_plugin_state(&mut plugin_instance).ok();
        timing.save_state = step.elapsed();

        // cartridge patch は event なので `activate()` 前には送れない。
        // `start_processing()` のあと、下で `set_patch()` から送る。
        let wire = cfg
            .patch_path
            .as_deref()
            .map(parse_patch_wire)
            .transpose()?;
        let form = wire.map(|wire| wire.form);
        let cartridge_patch = form == Some(PatchForm::Cartridge);
        if let (Some(wire), false) = (wire, cartridge_patch) {
            let step = Instant::now();
            let patch = wire.path;
            // `.vvp` も state なので activate 前でよいが、**渡す前に XML を包む**必要がある。
            // `load_patch()` は `.fxp` の chunk 切り出ししか知らないので、そのまま渡すと
            // Vaporizer2 が読めない生 XML を state として押し込むことになる。
            if wire.form == PatchForm::Sfz {
                let template = init_state.as_deref().ok_or_else(|| {
                    anyhow::anyhow!(
                        "Sforzando init state を保存できない requested='{patch}' plugin_id='{}'",
                        descriptor.id
                    )
                })?;
                load_initial_sfz_state(
                    &mut plugin_instance,
                    template,
                    patch,
                    &descriptor.id,
                    sfz_streaming,
                )?;
            } else if wire.form == PatchForm::FloePreset {
                ensure_floe_capable(&descriptor.id)?;
                load_floe_state(&mut plugin_instance, patch)?;
            } else if wire.form == PatchForm::Vvp {
                ensure_vvp_capable(&descriptor.id)?;
                load_vvp_state(&mut plugin_instance, patch)?;
            } else if wire.form == PatchForm::SixSines {
                ensure_six_sines_capable(&descriptor.id)?;
                load_six_sines_state(&mut plugin_instance, patch)?;
            } else if wire.form == PatchForm::H2p {
                // まだ `process()` を回していないので反映は遅れない（空回しは要らない）。
                load_h2p_state(&mut plugin_instance, &descriptor.id, patch)?;
            } else if wire.form == PatchForm::ApricotPreset {
                apricot_patch::load_apricot_preset(&mut plugin_instance, &descriptor.id, patch)?;
            } else if wire.form == PatchForm::NinerPreset {
                niner_patch::load_niner_preset(&mut plugin_instance, &descriptor.id, patch)?;
            } else if wire.form == PatchForm::Jc303Preset {
                let template = init_state.as_deref().ok_or_else(|| {
                    anyhow::anyhow!("JC303 の init state を保存できない requested='{patch}'")
                })?;
                load_jc303_state(&mut plugin_instance, &descriptor.id, template, patch)?;
            } else {
                obxf_patch::ensure_state_file_owner(&descriptor.id, wire.tag)?;
                ensure_accepts_generic_state_file(&descriptor.id, patch)?;
                load_patch(&mut plugin_instance, &descriptor.id, patch)?;
            }
            timing.load_patch = step.elapsed();
        }
        let audio_config = PluginAudioConfiguration {
            sample_rate: cfg.sample_rate,
            min_frames_count: cfg.buffer_size as u32,
            max_frames_count: cfg.buffer_size as u32,
        };
        let step = Instant::now();
        let audio_processor = plugin_instance.activate(|_, _| (), audio_config)?;
        timing.activate = step.elapsed();

        let step = Instant::now();
        let processor = audio_processor
            .start_processing()
            .map_err(|e| anyhow::anyhow!("start_processing 失敗: {:?}", e))?;
        timing.start_processing = step.elapsed();

        let mut renderer = Self {
            plugin_instance: Some(plugin_instance),
            processor: Some(processor),
            init_state,
            // cartridge はまだ送っていないので、下の `set_patch()` を早期 return させない。
            current_patch: (!cartridge_patch).then(|| cfg.patch_path.clone()).flatten(),
            loaded_program: None,
            cartridge_cache: None,
            plugin_id: descriptor.id,
            capabilities,
            note_dialect,
            buf_size: cfg.buffer_size,
            in_left: input_buffer(&capabilities, cfg.buffer_size),
            in_right: input_buffer(&capabilities, cfg.buffer_size),
            out_left: vec![0.0; cfg.buffer_size],
            out_right: vec![0.0; cfg.buffer_size],
            input_ports: AudioPorts::with_capacity(
                2 * capabilities.audio_input_ports as usize,
                capabilities.audio_input_ports as usize,
            ),
            output_ports: AudioPorts::with_capacity(2, 1),
            output_events_buf: EventBuffer::new(),
            active_notes: ActiveNotes::default(),
            release_in_next_block: false,
            process_cursor_samples: 0,
            sample_rate: SampleRate::new(cfg.sample_rate)
                .map_err(|error| anyhow::anyhow!(error))?,
        };
        if cartridge_patch {
            let step = Instant::now();
            renderer.set_patch(cfg.patch_path.as_deref())?;
            timing.load_patch = step.elapsed();
        } else if form == Some(PatchForm::SixSines) {
            renderer.apply_six_sines_state()?;
        }
        timing.total = started.elapsed();
        Ok((renderer, timing))
    }

    /// 鳴っている音を確実に止めてから、処理状態をリセットする。
    ///
    /// `reset()` だけでは音が止まらないので、先に全 note を切る（[`silence`] 参照）。
    pub fn reset(&mut self) {
        self.release_all_notes();
        if let Some(processor) = self.processor.as_mut() {
            processor.reset();
        }
        self.active_notes.clear();
    }

    pub fn render_next_chunk(
        &mut self,
        playback: &mut RealtimePlaybackSchedule,
    ) -> Result<Option<Vec<f32>>> {
        if playback.is_finished() {
            return Ok(None);
        }

        let frames = self
            .buf_size
            .min((playback.total_samples - playback.current_sample) as usize)
            as u32;
        let buf_end = playback.current_sample + frames as u64;
        let mut input_events_raw = EventBuffer::new();
        let mut processed_messages = Vec::new();
        while playback.event_cursor < playback.events.len()
            && playback.events[playback.event_cursor].sample_pos < buf_end
        {
            let ev = &playback.events[playback.event_cursor];
            let offset = (ev.sample_pos.saturating_sub(playback.current_sample)) as u32;
            push_offline_note_event(&mut input_events_raw, offset, ev.message, self.note_dialect);
            processed_messages.push(ev.message.to_short_message());
            playback.event_cursor += 1;
        }

        let timing = self.playback_block_timing(playback, frames)?;
        let samples = self
            .process_chunk_with_timing(frames, &input_events_raw, timing)
            .map(|processed| processed.samples)?;
        self.active_notes.record_messages(&processed_messages);
        playback.current_sample = buf_end;
        Ok(Some(samples))
    }

    /// オフライン／スケジュール再生のブロックタイミング。
    ///
    /// `steady_time` は renderer ローカルで単調（プラグインが自由走行の時計として使う）、
    /// transport は曲の tempo map から作る。曲の位置は renderer のカーソルではなく
    /// スケジュールの再生位置で決めること（renderer は使い回されうる）。
    fn playback_block_timing(
        &self,
        playback: &RealtimePlaybackSchedule,
        frames: u32,
    ) -> Result<ProcessBlockTiming> {
        let Some(transport) = playback.transport.as_ref() else {
            let block = BlockSpan::new(SamplePosition(self.process_cursor_samples), frames)
                .map_err(|error| anyhow::anyhow!(error))?;
            return Ok(process_block_timing(
                block,
                self.sample_rate,
                &FreeRunningTimeline,
            ));
        };
        let musical_block = BlockSpan::new(SamplePosition(playback.musical_sample()), frames)
            .map_err(|error| anyhow::anyhow!(error))?;
        let mut timing = process_block_timing(musical_block, self.sample_rate, transport);
        timing.steady_time = self.process_cursor_samples;
        Ok(timing)
    }

    /// 1 chunk のフレーム数。live のスケジューラが chunk 境界を計算するのに使う。
    pub fn buf_size(&self) -> usize {
        self.buf_size
    }

    /// 実際に載っている CLAP plugin ID。
    ///
    /// 論理 instance と物理インスタンスを分離した呼び出し側（再生サーバーの予備プール）が、
    /// 「このスロットにいま何が載っているか」を確かめるために使う。
    pub fn plugin_id(&self) -> &str {
        &self.plugin_id
    }
}

struct ProcessedChunk {
    samples: Vec<f32>,
    ended_note_ids: Vec<u32>,
}
