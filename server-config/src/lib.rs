//! サーバー（render-server / realtime-play-server）が読む config.toml。
//!
//! config.toml そのものは TUI アプリ（clap-mml-render-tui）と共有しているが、
//! **サーバーが読む項目だけ**をここで宣言する。TUI 固有の項目（`loop_dirs` や
//! 用途別 patch カテゴリなど）は未知キーとして無視される。
//!
//! この crate が play server repo 側にあることで、サーバーは TUI repo へ一切依存せず、
//! repo 間の依存が「TUI → play server」の一方向になる。プラグインの標準インストール先や
//! 固定の既定プラグイン Surge XT の解決規則も、プラグインをロードするこちら側の知識として
//! ここが持つ。

mod effect_defaults;
mod nakst_catalog;
mod niner_catalog;
mod patch_base;
mod patch_catalog;
mod patch_dirs;
mod patch_tag;
mod paths;
mod plugin_defaults;
mod plugin_identity;
mod plugin_profile;
mod preset_origin;
mod primary_plugin;
mod u_he_products;

pub use effect_defaults::{
    default_airwindows_consolidated_plugin_path, default_dragonfly_plugin_path,
    default_shu_plugin_path, default_surge_fx_plugin_path, default_surge_fx_preset_root,
    default_tone3000_plugin_path, default_tone3000_preset_root, default_voyage_voyage_plugin_path,
    default_voyage_voyage_preset_root,
};
pub use patch_base::{PatchBase, PatchRoot};
pub use patch_catalog::{
    resolve_patch_catalog, resolve_patch_catalog_roots, PatchCatalogResolution,
};
pub use patch_dirs::{configured_patch_dirs, patch_root_dir, shared_patch_root_dir};
pub use patch_tag::patch_tag_of;
pub use paths::{config_app_dir, config_file_path, six_sines_factory_dir};
pub use plugin_defaults::{
    default_dexed_cartridge_dirs, default_dexed_plugin_path, default_floe_plugin_path,
    default_jc303_plugin_path, default_patches_dirs, default_plugin_path,
    default_sforzando_plugin_path, default_six_sines_plugin_path, default_tyrelln6_plugin_path,
    default_vaporizer2_plugin_path, default_zebralette3_plugin_path,
};
pub use plugin_identity::{
    plugin_file_stem, CACHE_PLAYER_PLUGIN_ID, DEXED_PLUGIN_ID, FLOE_PLUGIN_ID, JC303_PLUGIN_ID,
    SFORZANDO_PLUGIN_ID, SIX_SINES_PLUGIN_ID, SURGE_XT_PLUGIN_ID, TYRELLN6_PLUGIN_ID,
    VAPORIZER2_PLUGIN_ID, ZEBRALETTE3_PLUGIN_ID,
};
pub use plugin_presets::floe::{floe_note_assignments, floe_preset_is_percussion};
pub use plugin_presets::nakst::{ALTITUDE_PATCH_TAG, ALTITUDE_PLUGIN_ID, APRICOT_PLUGIN_ID};
pub use plugin_presets::niner::NINER_PLUGIN_ID;
pub use plugin_presets::obxf::{OBXF_PATCH_TAG, OBXF_PLUGIN_ID};
pub use plugin_presets::sforzando::{
    resolve_sforzando_preset, resolve_sforzando_program, sfz_is_drum_kit, sfz_note_assignments,
    sfz_one_shot_notes, sfz_sample_files, sfz_sample_weight, SforzandoPresetRef,
    SforzandoProgramRef, SfzSampleWeight,
};
pub use plugin_presets::vaporizer2::VAPORIZER2_CATEGORY_CODES;
pub use plugin_presets::{lexical_absolute, DrumKitNote};
pub use plugin_profile::{
    builtin_plugin_profiles, installed_plugin_profiles, merged_plugin_profiles, patch_form_of,
    PatchForm, PluginProfile,
};
pub use preset_origin::{preset_origin, PresetOrigin};
pub use primary_plugin::{
    reject_retired_top_level_plugin_keys, resolve_primary_plugin_profile,
    PRIMARY_PLUGIN_PROFILE_NAME,
};
pub use u_he_products::{u_he_product_of, UHeProduct, U_HE_PRODUCTS, ZEBRALETTE3_PATCH_TAG};

use std::collections::BTreeMap;

use anyhow::{Context as _, Result};
use serde::Deserialize;

pub const DEFAULT_OFFLINE_RENDER_SERVER_WORKERS: usize = 4;

macro_rules! define_app_http_defaults {
    ($port:literal) => {
        /// TUI の `--server` と DAW HTTP server/client が共有する既定 port。
        pub const DEFAULT_APP_HTTP_SERVER_PORT: u16 = $port;
        /// [`DEFAULT_APP_HTTP_SERVER_PORT`] と同じ endpoint を表す既定 base URL。
        pub const DEFAULT_APP_HTTP_BASE_URL: &str = concat!("http://127.0.0.1:", stringify!($port));
    };
}

define_app_http_defaults!(42151);
pub const DEFAULT_OFFLINE_RENDER_SERVER_PORT: u16 = 42153;
pub const DEFAULT_REALTIME_PLAY_SERVER_PORT: u16 = 42154;
const MIN_OFFLINE_RENDER_WORKERS: usize = 1;
const MAX_OFFLINE_RENDER_WORKERS: usize = 16;

/// config.toml のうち、サーバーが読む項目。
///
/// TUI 側の `cmrt_runtime::Config` とは別宣言だが、同じ TOML キーを指している。
/// 「サーバーが何を読むか」がこの構造体だけで分かるようにするのが狙い。
/// 項目を増やすときは TUI 側のキー名と必ず合わせること。
#[derive(Deserialize, Debug, Clone)]
pub struct ServerConfig {
    /// 固定の既定プラグイン Surge XT のパス。load 時に profile から解決する。
    #[serde(default)]
    pub plugin_path: String,
    /// Surge XT の CLAP plugin ID。profile 解決後の値が入る。
    #[serde(default)]
    pub plugin_id: Option<String>,
    /// プラグインごとの設定。Surge XT は既定プラグインの override、他は混在用。
    #[serde(default)]
    pub plugins: BTreeMap<String, PluginProfile>,
    pub output_midi: String,
    pub output_wav: String,
    pub sample_rate: f64,
    pub buffer_size: usize,
    /// Surge XT のパッチ検索対象ディレクトリ一覧。load 時に profile から解決する。
    pub patches_dirs: Option<Vec<String>>,
    /// render-server backend のオフラインレンダリング同時実行数
    #[serde(default = "default_offline_render_server_workers")]
    pub offline_render_server_workers: usize,
    /// render-server backend が使う localhost port
    #[serde(default = "default_offline_render_server_port")]
    pub offline_render_server_port: u16,
    /// realtime play server backend が使う localhost port
    #[serde(default = "default_realtime_play_server_port")]
    pub realtime_play_server_port: u16,
}

impl ServerConfig {
    /// config.toml を読んで固定の既定プラグイン Surge XT を解決する。
    ///
    /// TUI と違い、無い場合にひな形を書き出すことはしない。ひな形は TUI 固有の項目まで
    /// 含むので、TUI 側 (`cmrt_runtime::Config::load`) だけが持つ責務にしてある。
    pub fn load() -> Result<Self> {
        let path = config_file_path().ok_or_else(|| {
            anyhow::anyhow!(
                "システムの設定ディレクトリが取得できません。HOME 環境変数などを確認してください。"
            )
        })?;
        let text = std::fs::read_to_string(&path).with_context(|| {
            format!(
                "config.toml が読めない ({})。先に clap-mml-render-tui を一度起動して\
                 config.toml を作成してください。",
                path.display()
            )
        })?;
        Self::from_toml_str(&text)
            .with_context(|| format!("config.toml の読み込みに失敗 ({})", path.display()))
    }

    /// 既定の置き場ではなく、指定した config.toml を読む。
    ///
    /// **診断用。** 実ユーザーの config.toml を書き換えずに `[plugins.*]` を
    /// 差し替えて試すための入口で、TUI 側の
    /// `cmrt_runtime::Config::load_from_path` と対になる。既定の置き場を探しに
    /// 行かないので、実ユーザーの設定には 1 バイトも触らない。
    pub fn load_from_path(path: &std::path::Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("config.toml が読めない ({})", path.display()))?;
        Self::from_toml_str(&text)
            .with_context(|| format!("config.toml の読み込みに失敗 ({})", path.display()))
    }

    /// `load` の中身のうち、ファイルに触らない部分。
    pub fn from_toml_str(text: &str) -> Result<Self> {
        let mut cfg: Self = toml::from_str(text).context("config.toml のパースに失敗")?;
        reject_retired_top_level_plugin_keys(text).context("config.toml のプラグイン設定が不正")?;
        cfg.apply_primary_plugin_profile()
            .context("config.toml のプラグイン設定が不正")?;
        cfg.validate().context("config.toml の検証に失敗")?;
        Ok(cfg)
    }

    /// 固定の Surge XT profile を既存 runtime view へ焼き込む。
    fn apply_primary_plugin_profile(&mut self) -> Result<()> {
        let profile = resolve_primary_plugin_profile(&self.plugins)?;
        self.plugin_path = profile.plugin_path;
        self.plugin_id = profile.plugin_id;
        self.patches_dirs = profile.patches_dirs;
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        validate_offline_render_workers(
            "offline_render_server_workers",
            self.offline_render_server_workers,
        )?;
        if self.offline_render_server_port == 0 {
            anyhow::bail!("offline_render_server_port は 1〜65535 の範囲で設定してください");
        }
        if self.realtime_play_server_port == 0 {
            anyhow::bail!("realtime_play_server_port は 1〜65535 の範囲で設定してください");
        }
        Ok(())
    }

    /// `CoreConfig.patch_base` の基点にする 1 本のディレクトリ。
    pub fn patch_root_dir(&self) -> Option<String> {
        patch_root_dir(self.patches_dirs.as_deref())
    }

    /// 名前で指したプラグインの `patches_dirs`（空文字の要素は落とす）。
    ///
    /// 組み込みプロファイルと `[plugins.*]` を合わせた結果から引くので、config に
    /// 節が無くても組み込みの既定値があれば返る。どちらにも無ければ空。
    pub fn patch_dirs_of(&self, plugin_name: &str) -> Vec<String> {
        merged_plugin_profiles(&self.plugins)
            .get(plugin_name)
            .map(|profile| configured_patch_dirs(profile.patches_dirs.as_deref()))
            .unwrap_or_default()
    }

    /// このマシンで実際に使えるプラグインのプロファイル（`plugin_path` が実在するものだけ）。
    ///
    /// Surge XT 1 つではなく、**同じプロセスに同時に載せられる候補**を返す。
    /// 再生サーバーの予備インスタンスプールが、行ごとに違うプラグインを載せるために使う。
    pub fn installed_plugin_profiles(&self) -> BTreeMap<String, PluginProfile> {
        installed_plugin_profiles(&self.plugins)
    }
}

fn default_offline_render_server_workers() -> usize {
    DEFAULT_OFFLINE_RENDER_SERVER_WORKERS
}

fn default_offline_render_server_port() -> u16 {
    DEFAULT_OFFLINE_RENDER_SERVER_PORT
}

fn default_realtime_play_server_port() -> u16 {
    DEFAULT_REALTIME_PLAY_SERVER_PORT
}

fn validate_offline_render_workers(name: &str, workers: usize) -> Result<()> {
    if !(MIN_OFFLINE_RENDER_WORKERS..=MAX_OFFLINE_RENDER_WORKERS).contains(&workers) {
        anyhow::bail!(
            "{} は {}〜{} の範囲で設定してください（現在値: {}）",
            name,
            MIN_OFFLINE_RENDER_WORKERS,
            MAX_OFFLINE_RENDER_WORKERS,
            workers
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests;
