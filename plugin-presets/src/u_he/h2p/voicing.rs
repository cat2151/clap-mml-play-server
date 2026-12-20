//! 和音を押さえても 1 音しか鳴らない音色か。

use anyhow::{bail, Result};

use super::H2pPatch;

const VOICE_MODE: &str = "VCC:Mode";

impl H2pPatch {
    /// duo は 2 音まで鳴るので mono に数えない。
    pub fn is_mono(&self) -> Result<bool> {
        Ok(match self.value(VOICE_MODE)? {
            "0" | "3" => false,
            "1" | "2" => true,
            mode => bail!(".h2p の {VOICE_MODE} が未知の値: {mode}"),
        })
    }
}

#[cfg(test)]
mod tests;
