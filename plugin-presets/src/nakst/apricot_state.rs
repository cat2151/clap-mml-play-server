//! Apricot の CLAP state から、CC1 の接続を読む。
//!
//! state の形は公開されていないので、確かめた版の形に合わない物は推測で読まずエラーにする。
use std::collections::BTreeSet;

use anyhow::{ensure, Result};

use super::clap_state;
use crate::Cc1Reach;

/// state の形を確かめた版。state に版は入っていないので、版を知っている呼び出し元が比べる。
pub const APRICOT_STATE_VERSION: &str = "1.1.34";

const LENGTH: usize = 16133;
const PARAMETERS: usize = 185;

const MASTER_MONO: usize = 1;
const MATRIX_SOURCES: usize = 92;
const MATRIX_DESTINATIONS: usize = 96;
const MATRIX_AMOUNTS: usize = 104;
const MATRIX_SLOTS: usize = 8;
const MATRIX_SLOTS_PER_SOURCE: usize = 2;
const LAST_SOURCE: usize = 13;
/// 選択肢の番号は、この数で割った値で入っている。
const NUMBER_SCALE: f32 = 65536.0;
/// amount は 0〜1 で -100%〜+100% を表す。
const NO_AMOUNT: f32 = 0.5;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Source {
    ModWheel,
    Modulator(&'static Modulator),
}

#[derive(Debug, Eq, PartialEq)]
struct Modulator {
    /// 動き方を決める parameter の ID（先頭と末尾）。
    parameters: (usize, usize),
    /// Matrix を通らない割り当ての、destination と amount の ID。
    assignments: &'static [(usize, usize)],
}

const AMP_ENVELOPE: &Modulator = &Modulator {
    parameters: (50, 53),
    assignments: &[],
};
const ENVELOPE_1: &Modulator = &Modulator {
    parameters: (58, 65),
    assignments: &[(62, 64), (63, 65)],
};
const ENVELOPE_2: &Modulator = &Modulator {
    parameters: (66, 73),
    assignments: &[(70, 72), (71, 73)],
};
const LFO_1: &Modulator = &Modulator {
    parameters: (74, 82),
    assignments: &[(79, 81), (80, 82)],
};
const LFO_2: &Modulator = &Modulator {
    parameters: (83, 91),
    assignments: &[(88, 90), (89, 91)],
};
const MODULATORS: [&Modulator; 5] = [AMP_ENVELOPE, ENVELOPE_1, ENVELOPE_2, LFO_1, LFO_2];

impl Source {
    fn from_number(number: usize) -> Option<Self> {
        Some(match number {
            1 | 11 => Self::Modulator(LFO_1),
            2 | 12 => Self::Modulator(LFO_2),
            3 => Self::Modulator(ENVELOPE_1),
            4 => Self::Modulator(ENVELOPE_2),
            5 => Self::Modulator(AMP_ENVELOPE),
            6 => Self::ModWheel,
            _ => return None,
        })
    }
}

pub struct ApricotState {
    parameters: Vec<f32>,
}

impl ApricotState {
    pub fn parse(state: &[u8]) -> Result<Self> {
        ensure!(
            state.len() == LENGTH,
            "unverified Apricot state length {}",
            state.len()
        );
        let parsed = Self {
            parameters: clap_state::parameters("Apricot", state, PARAMETERS)?,
        };
        parsed.validate()?;
        Ok(parsed)
    }

    fn validate(&self) -> Result<()> {
        for id in MATRIX_SOURCES..MATRIX_DESTINATIONS {
            self.ensure_number(id, LAST_SOURCE)?;
        }
        for (destination, amount) in matrix_slots().chain(
            MODULATORS
                .iter()
                .flat_map(|modulator| modulator.assignments.iter().copied()),
        ) {
            self.ensure_number(destination, PARAMETERS)?;
            let value = self.parameters[amount];
            ensure!(
                (0.0..=1.0).contains(&value),
                "Apricot parameter {amount} is out of range: {value}"
            );
        }
        Ok(())
    }

    fn ensure_number(&self, id: usize, last: usize) -> Result<()> {
        let number = self.parameters[id] * NUMBER_SCALE;
        ensure!(
            number.fract() == 0.0 && (0.0..=last as f32).contains(&number),
            "Apricot parameter {id} has an unknown number {number}"
        );
        Ok(())
    }

    /// 和音を押さえても 1 音しか鳴らないか。最大の voice 数の設定は、mono なら効かない。
    pub fn is_mono(&self) -> bool {
        self.parameters[MASTER_MONO] >= 0.5
    }

    /// CC1 が直接動かす CLAP parameter ID。
    pub fn cc1_destinations(&self) -> BTreeSet<u32> {
        self.destinations(Source::ModWheel)
            .into_iter()
            .map(|id| id as u32)
            .collect()
    }

    pub fn cc1(&self) -> Cc1Reach {
        let destinations = self.destinations(Source::ModWheel);
        if destinations.is_empty() {
            Cc1Reach::Unconnected
        } else if destinations.iter().any(|&id| is_pitch(id)) {
            Cc1Reach::FixedPitch
        } else if self.shapes_pitch(destinations) {
            Cc1Reach::Vibrato
        } else {
            Cc1Reach::NonPitch
        }
    }

    fn destinations(&self, source: Source) -> BTreeSet<usize> {
        let own = match source {
            Source::Modulator(modulator) => modulator.assignments,
            Source::ModWheel => &[],
        };
        matrix_slots()
            .enumerate()
            .filter(|(slot, _)| {
                let row = MATRIX_SOURCES + slot / MATRIX_SLOTS_PER_SOURCE;
                Source::from_number(self.number(row)) == Some(source)
            })
            .map(|(_, assignment)| assignment)
            .chain(own.iter().copied())
            .filter(|&(_, amount)| self.parameters[amount] != NO_AMOUNT)
            .filter_map(|(destination, _)| self.destination(destination))
            .collect()
    }

    /// `moved` を動かすと、音程に届いている modulation の形が変わるか。接続は循環し得る。
    fn shapes_pitch(&self, moved: BTreeSet<usize>) -> bool {
        let mut visited = BTreeSet::new();
        let mut pending: Vec<_> = moved.into_iter().collect();
        while let Some(id) = pending.pop() {
            if !visited.insert(id) {
                continue;
            }
            let reached = self.shaped_destinations(id);
            if reached.iter().any(|&id| is_pitch(id)) {
                return true;
            }
            pending.extend(reached);
        }
        false
    }

    /// parameter `id` を動かしたときに、動き方が変わる parameter。
    /// 割り当ての amount は、保存値が 0% でも動かせば効くので値を見ない。
    fn shaped_destinations(&self, id: usize) -> BTreeSet<usize> {
        let assignment = matrix_slots()
            .chain(
                MODULATORS
                    .iter()
                    .flat_map(|m| m.assignments.iter().copied()),
            )
            .find(|&(_, amount)| amount == id);
        if let Some((destination, _)) = assignment {
            return self.destination(destination).into_iter().collect();
        }
        MODULATORS
            .into_iter()
            .find(|modulator| (modulator.parameters.0..=modulator.parameters.1).contains(&id))
            .map(|modulator| self.destinations(Source::Modulator(modulator)))
            .unwrap_or_default()
    }

    fn number(&self, id: usize) -> usize {
        (self.parameters[id] * NUMBER_SCALE) as usize
    }

    /// 0 は未割り当てで、それ以外は parameter ID + 1。
    fn destination(&self, id: usize) -> Option<usize> {
        self.number(id).checked_sub(1)
    }
}

/// Matrix の destination と amount の ID。
fn matrix_slots() -> impl Iterator<Item = (usize, usize)> {
    (0..MATRIX_SLOTS).map(|slot| (MATRIX_DESTINATIONS + slot, MATRIX_AMOUNTS + slot))
}

/// Master Octave と、名前に `Pitch` を含む parameter。
/// Unison Detune は voice を左右対称に広げるだけで、音程は動かない。
fn is_pitch(id: usize) -> bool {
    matches!(id, 2 | 14..=17 | 25..=26 | 151..=166 | 183..=184)
}

#[cfg(test)]
mod tests;
