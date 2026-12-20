//! `set_patch()` — 要求されたパッチを、プラグインへの実際の操作へ翻訳して適用する。
//!
//! パッチの「形式」を知っているのは [`super::patch_state`]（`.fxp` と CLAP state）・
//! [`super::cartridge_patch`]（cartridge の 1 program）・[`super::vvp_patch`]（`.vvp`）で、
//! ここはそのどれを使うかを決めて、いま何が載っているかを記録するだけ。
//!
//! 差し替えの**前後にどんな下準備をしてよいか**（鳴っている音を切る・反映のために
//! `process()` を空回しする）もここが持つ（[`RealtimeRenderer::switch_patch`]）。
//! 呼び出し側ごとに手順を組み立てると、**空回しが鳴っている音の再生位置を進める**という
//! 副作用を 1 か所で止められない。

use anyhow::Result;
use clack_host::prelude::PluginInstance;

use super::patch_state::{ensure_accepts_generic_state_file, load_patch, load_plugin_state};
use super::RealtimeRenderer;
use crate::cache_wav::cache_wav_state;
use crate::dx7::{parse_cartridge_patch_path, CartridgePatchPath};
use crate::host::MidiRenderHost;
use crate::patch_tag::parse_patch_wire;
use cmrt_cache_player::CACHE_PLAYER_PLUGIN_ID;
use cmrt_server_config::PatchForm;

impl RealtimeRenderer {
    /// 再生前にパッチ（wire）を切り替える。同一パッチなら何もしない。
    /// `None` は生成直後にスナップショットした初期 state（Init Saw）へ戻す。
    /// state のロードは main-thread 操作のため、process() と直列なスレッドから呼ぶこと。
    ///
    /// cartridge patch（Dexed）だけは state load ではなく `process()` 経由の
    /// SysEx + Program Change になる（[`super::cartridge_patch`]）。`.vvp`（Vaporizer2）は
    /// Surge XT の `.fxp` と同じ state load だが、**渡す前に XML を包む**ので経路が別
    /// （[`super::vvp_patch`]）。
    ///
    /// **キャッシュ WAV だけは同一の綴りでも読み直す。** 綴りはパスであって中身ではなく、
    /// DAW は同じパスへ焼き直すので、綴りで省くと焼き直し前の音がスロットに残る
    /// （読み直しは数 ms で、鳴っている voice も切らない）。
    pub fn set_patch(&mut self, patch: Option<&str>) -> Result<()> {
        let target = self.resolve_patch_target(patch)?;
        if self.current_patch.as_deref() == patch && !target.reloads_on_same_patch() {
            return Ok(());
        }
        match target {
            PatchTarget::SynthPatch { path, tag } => {
                self.forget_cartridge_program();
                let id = self.plugin_id.clone();
                super::synthpatch::load_synthpatch(self.plugin_instance_mut(), &id, &path, &tag)?;
            }
            PatchTarget::NinerPreset(path) => {
                self.forget_cartridge_program();
                let id = self.plugin_id.clone();
                super::niner_patch::load_niner_preset(self.plugin_instance_mut(), &id, &path)?;
            }
            PatchTarget::Cartridge(cartridge) => self.load_cartridge_patch(&cartridge)?,
            PatchTarget::Vvp(path) => {
                self.forget_cartridge_program();
                self.load_vvp_patch(&path)?;
            }
            PatchTarget::FloePreset(path) => {
                self.forget_cartridge_program();
                self.load_floe_preset(&path)?;
            }
            PatchTarget::Sfz(path) => {
                self.forget_cartridge_program();
                self.load_sfz_state(&path)?;
            }
            PatchTarget::SixSines(path) => {
                self.forget_cartridge_program();
                self.load_six_sines_patch(&path)?;
            }
            PatchTarget::H2p(path) => {
                self.forget_cartridge_program();
                self.load_h2p_patch(&path)?;
            }
            PatchTarget::Jc303Preset(path) => {
                self.forget_cartridge_program();
                self.load_jc303_patch(&path)?;
            }
            PatchTarget::CacheWav(path) => {
                self.forget_cartridge_program();
                let state = cache_wav_state(&path)?;
                load_plugin_state(self.plugin_instance_mut(), &state)
                    .map_err(|e| anyhow::anyhow!("キャッシュ WAV のロードに失敗 ({path}): {e}"))?;
            }
            PatchTarget::StateFile(path) => {
                ensure_accepts_generic_state_file(&self.plugin_id, &path)?;
                self.forget_cartridge_program();
                let plugin_id = self.plugin_id.clone();
                let plugin_instance = self.plugin_instance_mut();
                load_patch(plugin_instance, &plugin_id, &path)?;
            }
            PatchTarget::InitState => {
                let init_state = self.init_state.take().ok_or_else(|| {
                    anyhow::anyhow!("初期 state が未取得のため初期音色へ戻せない")
                })?;
                self.forget_cartridge_program();
                let result = load_plugin_state(self.plugin_instance_mut(), &init_state);
                self.init_state = Some(init_state);
                result.map_err(|e| anyhow::anyhow!("初期 state の復元に失敗: {}", e))?;
            }
        }
        self.current_patch = patch.map(str::to_string);
        Ok(())
    }

    /// 要求されたパッチを、実際に行う操作へ翻訳する。
    ///
    /// `None` は Dexed でも Surge と同じく「生成直後の state へ戻す」でよい。
    /// 却下案: Dexed の `None` を初期 program へ正規化する。cartridge + Program Change 方式で
    /// state load 直後の guard に当たるのを避けるための物だったが、single voice SysEx へ変えて
    /// guard と無関係になった（[`cartridge_patch`]）。
    fn resolve_patch_target(&self, patch: Option<&str>) -> Result<PatchTarget> {
        let Some(patch) = patch else {
            return Ok(PatchTarget::InitState);
        };
        let wire = parse_patch_wire(patch)?;
        let path = wire.path.to_string();
        Ok(match wire.form {
            PatchForm::SynthPatch => PatchTarget::SynthPatch {
                path,
                tag: wire.tag.to_string(),
            },
            PatchForm::NinerPreset => PatchTarget::NinerPreset(path),
            PatchForm::Cartridge => PatchTarget::Cartridge(parse_cartridge_patch_path(&path)?),
            PatchForm::Sfz => PatchTarget::Sfz(path),
            PatchForm::FloePreset => PatchTarget::FloePreset(path),
            PatchForm::Vvp => PatchTarget::Vvp(path),
            PatchForm::SixSines => PatchTarget::SixSines(path),
            PatchForm::H2p => PatchTarget::H2p(path),
            PatchForm::Jc303Preset => PatchTarget::Jc303Preset(path),
            PatchForm::CacheWav => PatchTarget::CacheWav(path),
            PatchForm::StateFile => {
                super::obxf_patch::ensure_state_file_owner(&self.plugin_id, wire.tag)?;
                PatchTarget::StateFile(path)
            }
        })
    }

    /// 音色を差し替える。差し替えの前後の**下準備までを含んだ**入口。
    ///
    /// - `reset_before` … 載せる前に、鳴っている音を切って処理状態を捨てる
    /// - `settle_blocks` … 載せたあとに空回しする `process()` のブロック数。
    ///   state load だけでは反映されないプラグイン（Dexed）のために要る
    ///
    /// # 空回しは「鳴っている音の再生位置」を進める
    ///
    /// `reset()` の all sound off も settle の空回しも `process()` を呼ぶ。呼んだぶんだけ
    /// プラグインの中の時間は進むので、**鳴っている voice を持ったまま差し替えるプラグイン
    /// では、その音が空回しぶん先へ飛ぶ。**
    ///
    /// DAW の先読みは小節 N を鳴らしている最中に、**同じ instance の別スロットへ**小節 N+1 を
    /// 載せる。cache-player は「鳴っている音はスロットの差し替えで切らない」契約なので、
    /// reset と settle の計 2560 フレーム（53.3ms）ぶん鳴っている小節の再生位置が飛び、
    /// そのぶん小節の終わりが鳴らずに終わっていた（`docs/adr/0018-patch-load-must-not-spin-the-plugin.md`）。
    ///
    /// だから [`Self::keeps_voices_across_patch_load`] が真のプラグインでは
    /// **1 ブロックも回さない。** cache-player の state load は `load()` がスロットへ
    /// 差した時点で完了しているので、反映のための空回しも元から要らない。
    pub fn switch_patch(
        &mut self,
        patch: Option<&str>,
        reset_before: bool,
        settle_blocks: usize,
    ) -> Result<()> {
        let may_spin = !self.keeps_voices_across_patch_load();
        if reset_before && may_spin {
            self.reset();
        }
        self.set_patch(patch)?;
        if may_spin {
            for _ in 0..settle_blocks {
                self.render_live_chunk_with_offsets(&[])?;
            }
        }
        Ok(())
    }

    /// このプラグインは、音色を差し替えても**鳴っている音を切らない**契約か。
    ///
    /// 真なら、差し替えのついでに `process()` を回してはいけない
    /// （[`Self::switch_patch`] の「空回しは再生位置を進める」）。
    pub fn keeps_voices_across_patch_load(&self) -> bool {
        keeps_voices_across_patch_load(&self.plugin_id)
    }

    pub(crate) fn plugin_instance_mut(&mut self) -> &mut PluginInstance<MidiRenderHost> {
        self.plugin_instance
            .as_mut()
            .expect("plugin instance is always present while renderer is alive")
    }
}

/// その plugin ID は「音色を差し替えても鳴っている音を切らない」プラグインか。
///
/// いまのところ組み込みの cache-player だけ。他のプラグインは差し替えのたびに
/// 鳴っている音を切ってよい（切らないと前の音色の voice が新しい state で鳴り続ける）。
fn keeps_voices_across_patch_load(plugin_id: &str) -> bool {
    plugin_id == CACHE_PLAYER_PLUGIN_ID
}

/// `set_patch()` の要求を、プラグインへの実際の操作へ翻訳したもの。
enum PatchTarget {
    /// Apricot・Altitude: 内蔵 factory か user file を preset-load。タグで送り先の製品を確かめる。
    SynthPatch { path: String, tag: String },
    /// Niner: 本体の factory 音色から組んだ state をロード。
    NinerPreset(String),
    /// Dexed: cartridge SysEx + Program Change。
    Cartridge(CartridgePatchPath),
    /// Vaporizer2: `.vvp` の XML を JUCE binary-XML で包んで CLAP state としてロード。
    Vvp(String),
    /// Floe: `.floe-preset` を Floe 固有 extension でロード。
    FloePreset(String),
    /// sforzando: 解決済み ARIA program を vendor state としてロード。
    Sfz(String),
    /// Six Sines: `.sxsnp` の XML をそのまま CLAP state としてロード。
    SixSines(String),
    /// TyrellN6・Zebralette3: `.h2p` をそのまま CLAP state としてロード。
    H2p(String),
    /// JC303: `.json` の値を init state へ書き込み、CLAP state としてロード。
    Jc303Preset(String),
    /// 組み込み cache-player: `.wav` の**パス**を CLAP state としてロード。
    ///
    /// ここだけ「ファイルの中身」ではなく「ファイルの場所」を state にする
    /// （理由は [`crate::cache_wav`]）。
    CacheWav(String),
    /// Surge XT: `.fxp` を CLAP state としてロード。
    StateFile(String),
    /// 生成直後にスナップショットした state へ戻す。
    InitState,
}

impl PatchTarget {
    /// 同じ綴りをもう一度渡されても読み直すか。
    ///
    /// 綴りが中身を決める patch は省いてよい。キャッシュ WAV は綴りがパスなので、
    /// 中身が変わったかは綴りからは分からない。
    fn reloads_on_same_patch(&self) -> bool {
        matches!(self, PatchTarget::CacheWav(_))
    }
}

#[cfg(test)]
mod tests;
