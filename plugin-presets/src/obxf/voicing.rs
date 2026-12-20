//! 和音を押さえても 1 音しか鳴らない音色か。
//!
//! 根拠: surge-synthesizer/OB-Xf 1223e6f7b209b9affa91331c26f39d4095a4088e の Motherboard::voicesPerKey、
//! SynthEngine::{processPolyphony,processUnisonVoices}、StateManager::setActiveProgramStateFrom。

use anyhow::{Context, Result};
use xmltree::Element;

const MAX_VOICES: u32 = 32;
/// これより前の版の音色は `UnisonVoices` が 1〜8 voice の目盛りで、本体が読み込み時に直す。
const WIDE_UNISON_SINCE: &str = "2025-12-13";
const OLD_MAX_UNISON_VOICES: f32 = 8.0;

/// unison が 1 音で全部の voice を使う音色は、`Polyphony` が 1 でなくても次の音が前の音を消す。
pub fn obxf_is_mono(fxp: &[u8]) -> Result<bool> {
    let program = super::program_of(fxp)?;
    let polyphony = voices(value(&program, "Polyphony")?);
    let per_key = if value(&program, "Unison")? >= 0.5 {
        unison_voices(&program)?
    } else {
        1
    };
    Ok(per_key >= polyphony)
}

fn unison_voices(program: &Element) -> Result<u32> {
    let value = value(program, "UnisonVoices")?;
    let version = program
        .attributes
        .get("ob-xf_version")
        .context("OB-Xf program に streaming version が無い")?;
    if version.as_str() < WIDE_UNISON_SINCE {
        let last = OLD_MAX_UNISON_VOICES - 1.0;
        return Ok(1 + (value * last).round().clamp(0.0, last) as u32);
    }
    Ok(voices(value))
}

fn voices(value: f32) -> u32 {
    (1 + (value * MAX_VOICES as f32) as u32).min(MAX_VOICES)
}

fn value(program: &Element, id: &str) -> Result<f32> {
    program
        .attributes
        .get(id)
        .and_then(|value| value.parse().ok())
        .filter(|value| (0.0..=1.0).contains(value))
        .with_context(|| format!("OB-Xf program の {id} が 0〜1 の数でない"))
}

#[cfg(test)]
mod tests;
