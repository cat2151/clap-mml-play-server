//! `.vvp` の matrix をたどり、CC1 の行き先を決める。
//!
//! CC1 は matrix の `ModWheel` のほかに、本体の設定 `ModWheelPermaLink` が選ぶ Custom modulator
//! （出荷時は 1 番）のつまみも動かす。音色だけを読むと、この経路を落とす。

use std::collections::{BTreeSet, HashMap};
use std::io::BufRead;
use std::path::Path;

use anyhow::{ensure, Context, Result};

use super::{attribute, quoted_value};
use crate::Cc1Reach;

/// 変調の接続を実機の音で確かめた版。
pub const VAPORIZER2_VERIFIED_VERSION: &str = "3.5.0";

const CC1_SOURCES: [&str; 2] = ["ModWheel", "CustomModulator1"];
const CC1_PERMA_LINK: &str = "1";
/// 選択肢の「なし」。MIDI の割り当てが無い CC も同じ書き方。
const NONE: &str = "---";
const SLOTS: usize = 16;
const LFOS: usize = 5;
/// ここから後ろは波形と sample で、設定は入っていない。
const DATA_SECTION: &str = "<chunkData";

/// 効いている matrix の行。`number` は 1 始まり。
struct Slot<'a> {
    number: usize,
    source: &'a str,
    destination: &'a str,
}

pub struct VvpPatch {
    parameters: HashMap<String, String>,
}

impl VvpPatch {
    /// 設定の部分だけを読む。波形を含めると 1 file で十数 MB になる。
    pub fn read(path: &Path) -> Result<Self> {
        let file = std::fs::File::open(path)
            .with_context(|| format!("音色ファイルを開けない '{}'", path.display()))?;
        let mut settings = String::new();
        for line in std::io::BufReader::new(file).lines() {
            let line = line.with_context(|| format!("'{}'", path.display()))?;
            settings.push_str(&line);
            settings.push('\n');
            if line.contains(DATA_SECTION) {
                break;
            }
        }
        Self::parse(&settings).with_context(|| format!("'{}'", path.display()))
    }

    pub fn parse(xml: &str) -> Result<Self> {
        ensure!(
            xml.contains("<VASTvaporizer2"),
            "Vaporizer2 の音色ファイルではない"
        );
        let (settings, _) = xml
            .split_once(DATA_SECTION)
            .context(".vvp の設定部の終わりが無い")?;
        let parameters = settings
            .split("<PARAM ")
            .skip(1)
            .map(|element| {
                let element = element.split_once("/>").map(|(inside, _)| inside);
                element
                    .and_then(|inside| {
                        Some((
                            quoted_value(inside, "id=\"")?,
                            quoted_value(inside, "text=\"")?,
                        ))
                    })
                    .context(".vvp の PARAM が確かめた形と違う")
            })
            .collect::<Result<_>>()?;
        let patch = Self { parameters };
        patch.slots()?;
        Ok(patch)
    }

    /// CC1 が届く matrix の行き先の名前。
    pub fn cc1_destinations(&self) -> Result<BTreeSet<String>> {
        Ok(destinations_of(&self.slots()?, &CC1_SOURCES)
            .map(str::to_owned)
            .collect())
    }

    pub fn cc1(&self) -> Result<Cc1Reach> {
        let slots = self.slots()?;
        let moved: Vec<_> = destinations_of(&slots, &CC1_SOURCES).collect();
        Ok(if moved.is_empty() {
            Cc1Reach::Unconnected
        } else if moved.iter().any(|destination| self.is_pitch(destination)) {
            Cc1Reach::FixedPitch
        } else if self.shapes_pitch(&slots, moved) {
            Cc1Reach::Vibrato
        } else {
            Cc1Reach::NonPitch
        })
    }

    /// 深さの保存値が 0 の行は、別の行が深さを動かしても本体が変調元を読まないので含めない。
    fn slots(&self) -> Result<Vec<Slot<'_>>> {
        let mut slots = Vec::new();
        for number in 1..=SLOTS {
            let value = |name: &str| {
                let key = format!("{name}{number}");
                self.parameters
                    .get(&key)
                    .map(String::as_str)
                    .with_context(|| format!(".vvp に {key} が無い"))
            };
            let source = value("m_uModMatSrce")?;
            let destination = value("m_uModMatDest")?;
            let depth = value("m_fModMatVal")?;
            let depth: f64 = depth
                .parse()
                .with_context(|| format!(".vvp の m_fModMatVal{number} が数でない: {depth}"))?;
            if source != NONE && destination != NONE && depth != 0.0 {
                slots.push(Slot {
                    number,
                    source,
                    destination,
                });
            }
        }
        Ok(slots)
    }

    /// 基音を動かす行き先。鳴らしていない osc・sampler の物は含めない。
    /// Detune は、複数の voice を平均の音程を保って広げるだけなので含めない。
    fn is_pitch(&self, destination: &str) -> bool {
        let is_on = |switch: &str| self.parameters.get(switch).is_some_and(|text| text == "On");
        match destination {
            "Pitch" => true,
            "SamplerPitch" => is_on("m_bSamplerOnOff"),
            _ => destination
                .strip_prefix("Osc")
                .and_then(|rest| rest.strip_suffix("Cents"))
                .is_some_and(|bank| is_on(&format!("m_bOscOnOff_Osc{bank}"))),
        }
    }

    /// `moved` を動かすと、音程に届いている変調の形が変わるか。接続は循環し得る。
    fn shapes_pitch(&self, slots: &[Slot], moved: Vec<&str>) -> bool {
        let mut visited = BTreeSet::new();
        let mut pending: Vec<_> = moved.into_iter().map(str::to_owned).collect();
        while let Some(key) = pending.pop() {
            if !visited.insert(key.clone()) {
                continue;
            }
            for destination in self.shaped_destinations(slots, &key) {
                if self.is_pitch(&destination) {
                    return true;
                }
                pending.push(destination);
            }
        }
        false
    }

    /// `key` を動かしたときに、動き方が変わる行き先。
    fn shaped_destinations(&self, slots: &[Slot], key: &str) -> Vec<String> {
        if let Some(number) = key.strip_prefix("ModMatrixValue") {
            return slots
                .iter()
                .filter(|slot| slot.number.to_string() == number)
                .map(|slot| slot.destination.to_owned())
                .collect();
        }
        let sources: Vec<String> = if let Some(lfo) = key.strip_suffix("Frequency") {
            vec![lfo.to_owned()]
        } else if let Some(envelope) = key.get(..5).filter(|_| key.starts_with("MSEG")) {
            let shaped_lfos = (1..=LFOS).filter(|lfo| {
                let key = format!("m_uLFOMSEG_LFO{lfo}");
                self.parameters.get(&key).is_some_and(|by| by == envelope)
            });
            shaped_lfos
                .map(|lfo| format!("LFO{lfo}"))
                .chain([format!("{envelope}Env")])
                .collect()
        } else {
            return Vec::new();
        };
        let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
        destinations_of(slots, &sources)
            .map(str::to_owned)
            .collect()
    }
}

fn destinations_of<'a>(
    slots: &'a [Slot<'a>],
    sources: &'a [&'a str],
) -> impl Iterator<Item = &'a str> {
    slots
        .iter()
        .filter(|slot| sources.contains(&slot.source))
        .map(|slot| slot.destination)
}

/// 本体の設定が、CC1 で Custom modulator 1 だけを動かす出荷時のままかを確かめる。
/// 設定は音色でなくマシンごとで、違えば [`VvpPatch::cc1`] の答えも違う。
pub fn ensure_default_vaporizer2_mod_wheel() -> Result<()> {
    let path = dirs::config_dir()
        .context("Vaporizer2 の設定の置き場が決まらない")?
        .join("Vaporizer2")
        .join("VASTvaporizerSettings.xml");
    match std::fs::read_to_string(&path) {
        Ok(settings) => ensure_default_mod_wheel(&settings),
        // 本体は、設定が無ければ出荷時の値で動く。
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).context("Vaporizer2 の設定を読めない"),
    }
}

fn ensure_default_mod_wheel(settings: &str) -> Result<()> {
    for (name, default) in [("ModWheelPermaLink", CC1_PERMA_LINK), ("CC1", NONE)] {
        let found = attribute(settings, name);
        ensure!(
            found.as_deref().is_none_or(|value| value == default),
            "Vaporizer2 の設定 {name} が出荷時の {default} でない: {found:?}"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests;
