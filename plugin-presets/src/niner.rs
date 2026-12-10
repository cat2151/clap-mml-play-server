//! Niner（Hyperfocus DSP）の factory 音色を、導入済みの本体から取り出して plugin state に組む。
//!
//! factory 音色は本体の中に JSON（`{"name": …, "version": …, "params": {…}}`）のまま埋め込まれていて、
//! CLAP の preset-discovery も preset-load も無い。そこで本体のバイト列から JSON を探して読み
//! （[`factory_presets_in_binary`]）、そこから state を組む（[`niner_state_blob`]）。
//! 音色データを repo に持たないので、本体を導入した環境でだけ音色が現れる。
//!
//! state は nih-plug の形式で、8 byte の little endian 長さの後に JSON が続く。JSON の `params` は
//! param ID → `{"f32": 値}` / `{"bool": 値}` で、値はパラメーター自身の単位（正規化前）。factory の
//! `params` も同じ単位なので、名前を引き直して範囲へ丸めるだけで済む。state に書かない `version` と、
//! `fields` のうち `seq_steps` 以外（editor の大きさ・MIDI Learn など）は、読ませた instance の値のまま残る。
//!
//! 範囲へ丸めるのは、本体のエディターが音色を選ぶときに値を範囲へ丸めて param へ書くから。state は
//! 範囲外の値をそのまま音へ使うので、丸めないとエディターで選んだ音と違う音になる（factory には
//! `mid_noise_decay_ms` が下限 1 を下回る 0 の音色がある）。
//!
//! `fields` の `seq_steps` は内蔵 sequencer の pattern で、本体の既定は 4 拍ごとの kick。host の
//! transport が再生→停止→再生と動くと、Note-On と無関係にこの pattern が鳴るので、空にして渡す。

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{bail, Context, Result};
use serde_json::{Map, Value};

pub const NINER_PLUGIN_ID: &str = "com.hyperfocusdsp.niner";

/// factory 音色を指す仮想パスの拡張子。`<本体>.clap/<音色名>.niner` の形で、ファイルは実在しない。
/// 音色名を保存上のキーにし、列挙順やインストール先を識別子にしない。
pub const NINER_PRESET_EXTENSION: &str = "niner";

/// factory 音色ごとの部位（selector の分類）。値は帯域エネルギー比と層の構成で決めた。
/// 載っていない音色（本体の更新で増えた物）は分類なしで一覧に出る。
const FACTORY_PARTS: [(&str, &str); 14] = [
    ("Clean Sub", "kick"),
    ("Punchy Techno", "kick"),
    ("909-ish", "kick"),
    ("808", "kick"),
    ("909", "kick"),
    ("Init", "kick"),
    ("overdose", "kick"),
    ("psy", "kick"),
    ("tight", "kick"),
    ("niner", "kick"),
    ("sd1", "snare"),
    ("sd2", "snare"),
    ("hh", "hi-hat"),
    ("clap", "percussion"),
];

pub fn is_niner(id: Option<&str>, path: &str) -> bool {
    id.map_or_else(
        || {
            Path::new(path)
                .file_stem()
                .is_some_and(|s| s.eq_ignore_ascii_case("niner"))
        },
        |id| id == NINER_PLUGIN_ID,
    )
}

pub fn is_niner_preset_path(patch: &str) -> bool {
    Path::new(patch)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(NINER_PRESET_EXTENSION))
}

/// factory 音色の部位（`kick`・`snare`・`hi-hat`・`percussion`）。
pub fn factory_part(name: &str) -> Option<&'static str> {
    FACTORY_PARTS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, part)| *part)
}

/// 本体のパスと音色名から仮想パスを作る。音色名がパスの 1 要素として書けなければ `None`。
pub fn factory_reference(bundle: &Path, name: &str) -> Option<PathBuf> {
    let mut components = Path::new(name).components();
    let single = matches!(components.next(), Some(Component::Normal(_)))
        && components.next().is_none()
        && !name.contains([':', '/', '\\']);
    single.then(|| bundle.join(format!("{name}.{NINER_PRESET_EXTENSION}")))
}

/// 仮想パスを本体のパスと音色名へ戻す。
pub fn factory_preset_of(path: &Path) -> Option<(&Path, &str)> {
    let bundle = path.parent()?;
    if !bundle
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("clap"))
    {
        return None;
    }
    let (name, extension) = path.file_name()?.to_str()?.rsplit_once('.')?;
    (!name.is_empty() && extension.eq_ignore_ascii_case(NINER_PRESET_EXTENSION))
        .then_some((bundle, name))
}

/// 本体から取り出した factory 音色。同じ本体はプロセスにつき 1 回だけ読む（約 9 MB）。
pub fn cached_factory_presets(bundle: &Path) -> Result<Arc<Vec<NinerFactoryPreset>>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Arc<Vec<NinerFactoryPreset>>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(presets) = cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(bundle)
    {
        return Ok(presets.clone());
    }
    let binary = std::fs::read(bundle)
        .with_context(|| format!("Niner の本体を読めない: {}", bundle.display()))?;
    let presets = Arc::new(factory_presets_in_binary(&binary));
    if presets.is_empty() {
        bail!(
            "Niner の本体に factory 音色が見つからない: {}",
            bundle.display()
        );
    }
    cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(bundle.to_path_buf(), presets.clone());
    Ok(presets)
}

/// 仮想パスが指す factory 音色の state。未知の音色名はエラーにする（別の音色へ落とさない）。
pub fn factory_state_blob(reference: &Path) -> Result<Vec<u8>> {
    let (bundle, name) = factory_preset_of(reference).with_context(|| {
        format!(
            "Niner の factory 音色の参照ではない: {}",
            reference.display()
        )
    })?;
    let presets = cached_factory_presets(bundle)?;
    let preset = presets
        .iter()
        .find(|preset| preset.name == name)
        .with_context(|| {
            let known = presets
                .iter()
                .map(|preset| preset.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("Niner に factory 音色 '{name}' が無い（ある音色: {known}）")
        })?;
    niner_state_blob(preset)
}

/// 内蔵 sequencer の pattern（16 step の bitmask を 10 進の文字列で持つ）。
const SEQ_STEPS_FIELD: &str = "seq_steps";
const EMPTY_SEQ_STEPS: &str = "0";

/// param の値の型と範囲（パラメーター自身の単位）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NinerParamKind {
    Float { min: f32, max: f32 },
    Bool,
}

/// 本体の param 1 件。`key` は factory JSON（本体の `ParamSnapshot`）の名前、`id` は state の param ID。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NinerParam {
    pub key: &'static str,
    pub id: &'static str,
    pub kind: NinerParamKind,
}

const fn float(key: &'static str, id: &'static str, min: f32, max: f32) -> NinerParam {
    NinerParam {
        key,
        id,
        kind: NinerParamKind::Float { min, max },
    }
}

const fn boolean(key: &'static str, id: &'static str) -> NinerParam {
    NinerParam {
        key,
        id,
        kind: NinerParamKind::Bool,
    }
}

/// 本体の param 50 件。`master_volume` の範囲は -60 dB〜+6 dB を倍率にしたもの。
pub const NINER_PARAMS: [NinerParam; 50] = [
    float("decay_ms", "decay", 50.0, 3000.0),
    float("master_volume", "master_vol", 0.001, 1.995_262_3),
    float("sub_gain", "sub_gain", 0.0, 1.0),
    float("sub_fstart", "sub_fstart", 20.0, 800.0),
    float("sub_fend", "sub_fend", 20.0, 400.0),
    float("sub_sweep_ms", "sub_sweep", 5.0, 500.0),
    float("sub_sweep_curve", "sub_curve", 0.1, 12.0),
    float("sub_phase_offset", "sub_phase", 0.0, 360.0),
    float("mid_gain", "mid_gain", 0.0, 1.0),
    float("mid_fstart", "mid_fstart", 100.0, 2000.0),
    float("mid_fend", "mid_fend", 50.0, 800.0),
    float("mid_sweep_ms", "mid_sweep", 3.0, 300.0),
    float("mid_sweep_curve", "mid_curve", 0.1, 12.0),
    float("mid_phase_offset", "mid_phase", 0.0, 360.0),
    float("mid_decay_ms", "mid_decay", 20.0, 1000.0),
    float("mid_tone_gain", "mid_tone", 0.0, 1.0),
    float("mid_noise_gain", "mid_noise", 0.0, 1.0),
    float("mid_noise_color", "mid_noise_col", 0.0, 1.0),
    float("mid_noise_decay_ms", "mid_noise_dec", 1.0, 400.0),
    float("top_gain", "top_gain", 0.0, 1.0),
    float("top_decay_ms", "top_decay", 1.0, 50.0),
    float("top_freq", "top_freq", 1000.0, 8000.0),
    float("top_bw", "top_bw", 0.2, 3.0),
    float("top_metal", "top_metal", 0.0, 1.0),
    float("drift_amount", "drift", 0.0, 1.0),
    float("accent_amount", "accent_amt", 0.0, 1.0),
    float("sat_mode", "sat_mode", 0.0, 3.0),
    float("sat_drive", "sat_drive", 0.0, 1.0),
    float("sat_mix", "sat_mix", 0.0, 1.0),
    float("kick_clip_mode", "kick_clip_mode", 0.0, 3.0),
    float("kick_clip_drive", "kick_clip_drive", 0.0, 1.0),
    float("eq_tilt_db", "eq_tilt", -6.0, 6.0),
    float("eq_low_boost_db", "eq_low", -3.0, 9.0),
    float("eq_notch_freq", "eq_notch_f", 100.0, 600.0),
    float("eq_notch_q", "eq_notch_q", 0.0, 10.0),
    float("eq_notch_depth_db", "eq_notch_d", 0.0, 20.0),
    float("comp_amount", "comp_amount", 0.0, 1.0),
    float("comp_react", "comp_react", 0.0, 1.0),
    float("comp_drive", "comp_drive", 0.0, 1.0),
    boolean("comp_limit_on", "comp_limit"),
    float("comp_atk_ms", "comp_atk", 0.3, 50.0),
    float("comp_rel_ms", "comp_rel", 20.0, 800.0),
    float("comp_knee_db", "comp_knee", 0.0, 12.0),
    boolean("clap_on", "clap_on"),
    float("clap_level", "clap_level", 0.0, 1.5),
    float("clap_freq", "clap_freq", 500.0, 5000.0),
    float("clap_tail_ms", "clap_tail", 50.0, 400.0),
    float("dj_filter_pos", "dj_filt_pos", -1.0, 1.0),
    float("dj_filter_res", "dj_filt_res", 0.0, 1.0),
    boolean("dj_filter_pre", "dj_filt_pre"),
];

/// 本体に埋め込まれた factory 音色 1 件。`params` は factory JSON の `params` そのまま。
#[derive(Clone, Debug, PartialEq)]
pub struct NinerFactoryPreset {
    pub name: String,
    pub params: Map<String, Value>,
}

/// factory JSON の key の param。
pub fn param_of(key: &str) -> Option<&'static NinerParam> {
    NINER_PARAMS.iter().find(|param| param.key == key)
}

/// 本体のバイト列から factory 音色を、埋め込まれた順に取り出す。
///
/// `"name"` の直前が `{` で、`name`（文字列）・`version`（数）・`params`（object）を持ち、
/// `params` の key がすべて既知の JSON だけを音色とみなす。同名は最初の 1 件だけを採る。
pub fn factory_presets_in_binary(binary: &[u8]) -> Vec<NinerFactoryPreset> {
    const NAME_KEY: &[u8] = b"\"name\"";
    let mut presets: Vec<NinerFactoryPreset> = Vec::new();
    let mut from = 0;
    while let Some(found) = find(&binary[from..], NAME_KEY) {
        let name_at = from + found;
        from = name_at + NAME_KEY.len();
        let Some(start) = object_start_before(binary, name_at) else {
            continue;
        };
        let Some(preset) = parse_preset(&binary[start..]) else {
            continue;
        };
        if presets.iter().all(|known| known.name != preset.name) {
            presets.push(preset);
        }
    }
    presets
}

/// factory 音色の値を範囲へ丸めて全 param に書き、内蔵 sequencer の pattern を空にした state を組む。
///
/// 音色が param を 1 つでも欠くと、切り替え前の音色の値がその param に残るので、エラーにする。
/// 値の型が param と合わない（数の param に bool など）ときもエラーにする。
pub fn niner_state_blob(preset: &NinerFactoryPreset) -> Result<Vec<u8>> {
    let mut params = Map::new();
    for param in &NINER_PARAMS {
        let value = preset.params.get(param.key);
        let slot = match (param.kind, value) {
            (NinerParamKind::Bool, Some(Value::Bool(on))) => serde_json::json!({ "bool": on }),
            (NinerParamKind::Float { min, max }, Some(Value::Number(number))) => {
                let Some(value) = number.as_f64() else {
                    bail!(
                        "Niner の音色 '{}' の '{}' が数として読めない",
                        preset.name,
                        param.key
                    );
                };
                serde_json::json!({ "f32": (value as f32).clamp(min, max) })
            }
            (_, Some(other)) => bail!(
                "Niner の音色 '{}' の '{}' の型が合わない: {other}",
                preset.name,
                param.key
            ),
            (_, None) => bail!("Niner の音色 '{}' に '{}' が無い", preset.name, param.key),
        };
        params.insert(param.id.to_string(), slot);
    }
    let state = serde_json::json!({
        "params": params,
        "fields": { SEQ_STEPS_FIELD: EMPTY_SEQ_STEPS },
    });
    let json = serde_json::to_vec(&state).expect("serde_json::Value は必ず書ける");
    let mut bytes = (json.len() as u64).to_le_bytes().to_vec();
    bytes.extend_from_slice(&json);
    Ok(bytes)
}

/// 先頭 1 byte で当たりを付けてから比べる（`windows().position()` の比べ方だと本体 1 つの走査に 0.2 秒かかった）。
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let (&first, _) = needle.split_first()?;
    let mut from = 0;
    while let Some(offset) = haystack[from..].iter().position(|&byte| byte == first) {
        let at = from + offset;
        if haystack[at..].starts_with(needle) {
            return Some(at);
        }
        from = at + 1;
    }
    None
}

/// `name_at` の直前（空白を飛ばして）にある `{` の位置。
fn object_start_before(binary: &[u8], name_at: usize) -> Option<usize> {
    let before = binary[..name_at]
        .iter()
        .rposition(|byte| !byte.is_ascii_whitespace())?;
    (binary[before] == b'{').then_some(before)
}

fn parse_preset(bytes: &[u8]) -> Option<NinerFactoryPreset> {
    let value = serde_json::Deserializer::from_slice(bytes)
        .into_iter::<Value>()
        .next()?
        .ok()?;
    let Value::Object(mut object) = value else {
        return None;
    };
    let name = object.get("name")?.as_str()?.to_string();
    object.get("version")?.as_u64()?;
    let Value::Object(params) = object.remove("params")? else {
        return None;
    };
    (!params.is_empty() && params.keys().all(|key| param_of(key).is_some()))
        .then_some(NinerFactoryPreset { name, params })
}

#[cfg(test)]
mod tests;
