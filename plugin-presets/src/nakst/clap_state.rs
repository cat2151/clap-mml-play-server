//! Altitude と Apricot の CLAP state に共通の形。parameter の番号と選択肢の符号化は音源ごとに違う。
use anyhow::{ensure, Context, Result};

pub(super) const HEADER: [(usize, u32); 2] = [(0, 16120), (12, 24)];
/// ここから parameter の値（f32）が ID 順に並ぶ。
pub(super) const PARAMETERS_AT: usize = 124;

/// 先頭から `count` 個の parameter の値。
pub(super) fn parameters(product: &str, state: &[u8], count: usize) -> Result<Vec<f32>> {
    let word = |offset: usize| -> Result<[u8; 4]> {
        state
            .get(offset..offset + 4)
            .and_then(|bytes| bytes.try_into().ok())
            .with_context(|| format!("truncated {product} state"))
    };
    for (offset, expected) in HEADER {
        let found = u32::from_le_bytes(word(offset)?);
        ensure!(
            found == expected,
            "unverified {product} state: {found} at {offset}, expected {expected}"
        );
    }
    (0..count)
        .map(|id| Ok(f32::from_le_bytes(word(PARAMETERS_AT + 4 * id)?)))
        .collect()
}
