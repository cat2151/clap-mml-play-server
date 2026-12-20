//! Altitude の CLAP state から、modulation の接続と Macro を読む。
//!
//! state の形は公開されていないので、確かめた版の形に合わない物は推測で読まずエラーにする。
use std::collections::BTreeSet;
use std::ops::{Range, RangeInclusive};

use anyhow::{ensure, Context, Result};

use super::clap_state::{self, PARAMETERS_AT};
use crate::Cc1Reach;

/// state の形を確かめた版。state に版は入っていないので、版を知っている呼び出し元が比べる。
pub const ALTITUDE_STATE_VERSION: &str = "1.6.9";

const LENGTHS: RangeInclusive<usize> = 22745..=24041;
/// parameter と Macro 名の間に、音色ごとに数の違うこの大きさの要素が並ぶ。
const VARIABLE_ITEM_LEN: usize = 12;
const PARAMETERS: usize = 1260;
const MACROS: usize = 4;
/// 前に可変長の部分があるので、Macro 名の位置は末尾から数える。
const MACRO_NAMES_FROM_END: usize = 792;
const MACRO_NAME_LEN: usize = 10;

const FIRST_MACRO: usize = 1;
const MASTER_MONO: usize = 182;
const MATRIX_SOURCES: usize = 185;
const MATRIX_DESTINATIONS: usize = 192;
const MATRIX_AMOUNTS: usize = 213;
const MATRIX_SLOTS: usize = 21;
const MATRIX_SLOTS_PER_SOURCE: usize = 3;
const MATH_BLENDS: usize = 310;
const MATH_SOURCES_A: usize = 322;
const MATH_SOURCES_B: usize = 326;
/// LFO・Envelope・Math・Step はどれも 4 基で、parameter も 4 基ぶんずつ並ぶ。
const UNITS: usize = 4;
const LAST_SOURCE: usize = 46;
/// amount は 0〜1 で -100%〜+100% を表す。
const NO_AMOUNT: f32 = 0.5;

/// 値をそのまま次へ渡す物。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Source {
    ModWheel,
    Macro(usize),
    Modulator(Kind, usize),
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Kind {
    Lfo,
    Envelope,
    Math,
    Step,
}

const KINDS: [Kind; 4] = [Kind::Lfo, Kind::Envelope, Kind::Math, Kind::Step];

impl Kind {
    /// 先頭の destination の ID・先頭の amount の ID・1 基あたりの割り当て数。
    fn assignments(self) -> (usize, usize, usize) {
        match self {
            Self::Lfo => (442, 454, 3),
            Self::Envelope => (278, 294, 4),
            Self::Math => (330, 346, 4),
            Self::Step => (362, 378, 4),
        }
    }

    /// この種類の parameter の ID の範囲（先頭と末尾）。どの範囲も 1 基目から始まる。
    fn parameters(self) -> &'static [(usize, usize)] {
        match self {
            Self::Lfo => &[(418, 477)],
            Self::Envelope => &[(234, 309)],
            Self::Math => &[(310, 361), (1107, 1114), (1210, 1225)],
            Self::Step => &[(362, 417), (1150, 1153), (1206, 1209)],
        }
    }
}

impl Source {
    fn from_number(number: usize) -> Option<Self> {
        Some(match number {
            1..=4 => Self::Modulator(Kind::Lfo, number - 1),
            6..=9 => Self::Modulator(Kind::Envelope, number - 6),
            12 => Self::ModWheel,
            17..=20 => Self::Modulator(Kind::Math, number - 17),
            21..=24 => Self::Macro(number - 21),
            25..=28 => Self::Modulator(Kind::Lfo, number - 25),
            32..=33 => Self::Modulator(Kind::Step, number - 32),
            43..=46 => Self::Modulator(Kind::Math, number - 43),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AltitudeMacro {
    /// 0〜1。
    pub value: f32,
    /// state にある名前そのまま。空と既定の `Macro N` もあり得る。
    pub name: String,
    /// 動かす先の CLAP parameter ID。空なら音に効かない。
    pub destinations: BTreeSet<u32>,
}

pub struct AltitudeState {
    parameters: Vec<f32>,
    macro_names: Vec<String>,
}

impl AltitudeState {
    /// [`Self::parse`] できる state の中で、Macro 1〜4 の値が占める byte の範囲。
    pub const MACRO_VALUES: Range<usize> =
        PARAMETERS_AT + 4 * FIRST_MACRO..PARAMETERS_AT + 4 * (FIRST_MACRO + MACROS);

    pub fn parse(state: &[u8]) -> Result<Self> {
        ensure!(
            LENGTHS.contains(&state.len())
                && (state.len() - LENGTHS.start()).is_multiple_of(VARIABLE_ITEM_LEN),
            "unverified Altitude state length {}",
            state.len()
        );
        let parameters = clap_state::parameters("Altitude", state, PARAMETERS)?;
        let macro_names = (0..MACROS)
            .map(|i| macro_name(state, i))
            .collect::<Result<_>>()?;
        let parsed = Self {
            parameters,
            macro_names,
        };
        parsed.validate()?;
        Ok(parsed)
    }

    fn validate(&self) -> Result<()> {
        let number = |id: usize, last: usize| {
            let value = self.parameters[id];
            ensure!(
                value.fract() == 0.0 && (0.0..=last as f32).contains(&value),
                "Altitude parameter {id} has an unknown number {value}"
            );
            Ok(())
        };
        let unit = |id: usize| {
            let value = self.parameters[id];
            ensure!(
                (0.0..=1.0).contains(&value),
                "Altitude parameter {id} is out of range: {value}"
            );
            Ok(())
        };
        for id in
            (MATRIX_SOURCES..MATRIX_DESTINATIONS).chain(MATH_SOURCES_A..MATH_SOURCES_B + UNITS)
        {
            number(id, LAST_SOURCE)?;
        }
        for slot in 0..MATRIX_SLOTS {
            number(MATRIX_DESTINATIONS + slot, PARAMETERS)?;
            unit(MATRIX_AMOUNTS + slot)?;
        }
        for kind in KINDS {
            let (destinations, amounts, slots) = kind.assignments();
            for i in 0..slots * UNITS {
                number(destinations + i, PARAMETERS)?;
                unit(amounts + i)?;
            }
        }
        for id in (FIRST_MACRO..FIRST_MACRO + MACROS).chain(MATH_BLENDS..MATH_BLENDS + UNITS) {
            unit(id)?;
        }
        Ok(())
    }

    /// 和音を押さえても 1 音しか鳴らないか。最大の voice 数の設定は、mono なら効かない。
    pub fn is_mono(&self) -> bool {
        self.parameters[MASTER_MONO] >= 0.5
    }

    /// Macro 1〜4。
    pub fn macros(&self) -> Vec<AltitudeMacro> {
        self.macro_names
            .iter()
            .enumerate()
            .map(|(i, name)| AltitudeMacro {
                value: self.parameters[FIRST_MACRO + i],
                name: name.clone(),
                destinations: public(self.destinations(Source::Macro(i))),
            })
            .collect()
    }

    /// CC1 が動かす先の CLAP parameter ID。Math と Macro は通り抜けた先を返す。
    pub fn cc1_destinations(&self) -> BTreeSet<u32> {
        public(self.destinations(Source::ModWheel))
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

    /// `source` の値が届く parameter。接続は循環し得る。
    fn destinations(&self, source: Source) -> BTreeSet<usize> {
        let mut found = BTreeSet::new();
        let mut visited = BTreeSet::new();
        let mut pending = vec![source];
        while let Some(source) = pending.pop() {
            if !visited.insert(source) {
                continue;
            }
            pending.extend(
                (0..UNITS)
                    .filter(|&unit| self.math_reads(unit, source))
                    .map(|unit| Source::Modulator(Kind::Math, unit)),
            );
            for id in self.direct_destinations(source) {
                match macro_of(id) {
                    Some(next) => pending.push(next),
                    None => {
                        found.insert(id);
                    }
                }
            }
        }
        found
    }

    fn math_reads(&self, unit: usize, source: Source) -> bool {
        let blend = self.parameters[MATH_BLENDS + unit];
        (blend < 1.0 && self.source(MATH_SOURCES_A + unit) == Some(source))
            || (blend > 0.0 && self.source(MATH_SOURCES_B + unit) == Some(source))
    }

    fn direct_destinations(&self, source: Source) -> Vec<usize> {
        let matrix = (0..MATRIX_SLOTS)
            .filter(|slot| {
                self.source(MATRIX_SOURCES + slot / MATRIX_SLOTS_PER_SOURCE) == Some(source)
            })
            .map(|slot| (MATRIX_DESTINATIONS + slot, MATRIX_AMOUNTS + slot));
        let own = match source {
            Source::Modulator(kind, unit) => {
                let (destinations, amounts, slots) = kind.assignments();
                (0..slots)
                    .map(|slot| unit + UNITS * slot)
                    .map(|i| (destinations + i, amounts + i))
                    .collect()
            }
            _ => Vec::new(),
        };
        matrix
            .chain(own)
            .filter(|&(_, amount)| self.parameters[amount] != NO_AMOUNT)
            .filter_map(|(destination, _)| self.destination(destination))
            .collect()
    }

    /// `moved` を動かすと、音程に届いている modulation の形が変わるか。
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

    /// modulator の parameter `id` を動かしたときに、動き方が変わる parameter。
    /// 割り当ての amount は、保存値が 0% でも動かせば効くので値を見ない。
    fn shaped_destinations(&self, id: usize) -> BTreeSet<usize> {
        let assigned = |destination: usize| match self.destination(destination) {
            Some(id) => match macro_of(id) {
                Some(next) => self.destinations(next),
                None => BTreeSet::from([id]),
            },
            None => BTreeSet::new(),
        };
        if (MATRIX_AMOUNTS..MATRIX_AMOUNTS + MATRIX_SLOTS).contains(&id) {
            return assigned(id - MATRIX_AMOUNTS + MATRIX_DESTINATIONS);
        }
        for kind in KINDS {
            let (destinations, amounts, slots) = kind.assignments();
            if (amounts..amounts + slots * UNITS).contains(&id) {
                return assigned(id - amounts + destinations);
            }
            let range = kind
                .parameters()
                .iter()
                .find(|(first, last)| (first..=last).contains(&&id));
            if let Some((first, _)) = range {
                let unit = (id - first) % UNITS;
                return self.destinations(Source::Modulator(kind, unit));
            }
        }
        BTreeSet::new()
    }

    fn source(&self, id: usize) -> Option<Source> {
        Source::from_number(self.parameters[id] as usize)
    }

    /// 0 は未割り当てで、それ以外は parameter ID + 1。
    fn destination(&self, id: usize) -> Option<usize> {
        (self.parameters[id] as usize).checked_sub(1)
    }
}

fn macro_of(id: usize) -> Option<Source> {
    (FIRST_MACRO..FIRST_MACRO + MACROS)
        .contains(&id)
        .then(|| Source::Macro(id - FIRST_MACRO))
}

/// 名前に `Pitch` を含む parameter。
fn is_pitch(id: usize) -> bool {
    matches!(
        id,
        55..=70
            | 174..=175
            | 179..=180
            | 817..=818
            | 829..=876
            | 1070
            | 1141..=1143
            | 1156..=1182
            | 1257..=1259
    )
}

fn public(ids: BTreeSet<usize>) -> BTreeSet<u32> {
    ids.into_iter().map(|id| id as u32).collect()
}

/// NUL の後ろには前の文字列の残りがあり得る。
fn macro_name(state: &[u8], index: usize) -> Result<String> {
    let field = state
        .len()
        .checked_sub(MACRO_NAMES_FROM_END)
        .map(|names| names + MACRO_NAME_LEN * index)
        .and_then(|start| state.get(start..start + MACRO_NAME_LEN))
        .context("truncated Altitude state")?;
    let end = field
        .iter()
        .position(|&byte| byte == 0)
        .with_context(|| format!("Altitude macro {} has an unterminated name", index + 1))?;
    Ok(String::from_utf8_lossy(&field[..end]).into_owned())
}

#[cfg(test)]
mod tests;
