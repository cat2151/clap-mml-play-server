//! `.h2p` の変調の接続をたどり、CC1 の行き先を決める。

use std::collections::BTreeSet;

use anyhow::{ensure, Context, Result};

use super::{H2pPatch, Product};
use crate::Cc1Reach;

const MOD_WHEEL: &str = "ModWhl";
const NO_TARGET: &str = "none:assigned";
const CROSS_MOD_DEPTH: &str = "Tyrell:ARDpt";
/// osc1 で osc2 を FM する量。深くするほど osc2 の音程が上がる。
const OSC2_FM: &str = "Tyrell:Osc2FM";
/// 変調元を選ばなければ効かない深さ。LFO の `DMD1` は、変調元が無くても LFO の振幅を削るので違う。
const INERT_WITHOUT_SOURCE: [&str; 2] = [":FMD1", ":MrphDpt"];

/// 変調元 1 つを行き先 1 つへ送る設定。変調元を選んでいない物は含めない。
struct Assignment<'a> {
    source: &'a str,
    /// 変調元の選択・深さの key。
    via: Option<(&'a str, String)>,
    via_is_active: bool,
    depth_key: String,
    depth: f64,
    target: String,
}

/// 変調元・深さ・行き先の組が決まっている項目。
struct FixedSlot(&'static str, &'static str, &'static str);

const LFO_SLOTS: [FixedSlot; 4] = [
    FixedSlot("LFO1:DMS1", "LFO1:DMD1", "LFO1:Level"),
    FixedSlot("LFO1:FMS1", "LFO1:FMD1", "LFO1:Rate"),
    FixedSlot("LFO2:DMS1", "LFO2:DMD1", "LFO2:Level"),
    FixedSlot("LFO2:FMS1", "LFO2:FMD1", "LFO2:Rate"),
];

impl Product {
    pub(super) fn fixed_source_keys(self) -> impl Iterator<Item = &'static str> {
        self.fixed_slots()
            .iter()
            .chain(&LFO_SLOTS)
            .map(|FixedSlot(source, ..)| *source)
    }

    fn fixed_slots(self) -> &'static [FixedSlot] {
        match self {
            Self::TyrellN6 => &[
                FixedSlot("Tyrell:TMSrc1", "Tyrell:TMDpt1", "Tyrell:Tune1"),
                FixedSlot("Tyrell:TMSrc2", "Tyrell:TMDpt2", "Tyrell:Tune2"),
                FixedSlot("Tyrell:PWSrc", "Tyrell:PWDpt", "Tyrell:PulseWidth"),
                FixedSlot("Tyrell:FMSrc1", "Tyrell:FMDpt1", "Tyrell:Cutoff"),
                FixedSlot("Tyrell:FMSrc2", "Tyrell:FMDpt2", "Tyrell:Cutoff"),
            ],
            Self::Zebralette3 => &[
                FixedSlot("OSC1:PiMSrc", "OSC1:PiMDpt", "OSC1:Pitch"),
                FixedSlot("OSC1:PosSrc", "OSC1:PosDpt", "OSC1:Pos"),
                FixedSlot("OSC1:VolSrc", "OSC1:VolDpt", "OSC1:Vol"),
                FixedSlot("OSC1:PanSrc", "OSC1:PanDpt", "OSC1:Pan"),
                FixedSlot("OSC1:WidSrc", "OSC1:WidDpt", "OSC1:Width"),
                FixedSlot("OSC1:SpecSrc", "OSC1:SpecDpt", "OSC1:SpecDis"),
                FixedSlot("MSEG1:MrphSrc", "MSEG1:MrphDpt", "MSEG1:CMorph"),
                FixedSlot("Osc1FX1:Source", "Osc1FX1:Depth", "Osc1FX1:Value"),
                FixedSlot("Osc1FX2:Source", "Osc1FX2:Depth", "Osc1FX2:Value"),
            ],
        }
    }

    /// 節と、その節の出力を表す変調元の名前。
    fn modulators(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::TyrellN6 => &[
                ("ENV1", "ADSR1"),
                ("ENV2", "ADSR2"),
                ("LFO1", "LFO1"),
                ("LFO2", "LFO2"),
            ],
            Self::Zebralette3 => &[
                ("Env1", "Envelope 1"),
                ("LFO1", "LFO 1"),
                ("LFO2", "LFO 2"),
                ("MSEG1", "MSEG 1"),
            ],
        }
    }

    /// 基音を動かす行き先。Detune は voice が 1 つでも動かす。SoftSync は osc2 を osc1 の音程へ
    /// 揃えるだけ、Spectral Distortion は倍音をずらすだけなので含めない。
    fn pitch_targets(self) -> &'static [&'static str] {
        match self {
            Self::TyrellN6 => &[
                "Tyrell:Tune1",
                "Tyrell:Tune2",
                "Tyrell:Fine2",
                "Tyrell:Detune",
                OSC2_FM,
            ],
            Self::Zebralette3 => &["OSC1:Pitch", "OSC1:Detune"],
        }
    }

    fn is_pitch(self, target: &str) -> bool {
        self.pitch_targets().contains(&target)
    }
}

impl H2pPatch {
    /// CC1 が届く先。`節:項目` か、音色の中に項目の無い行き先の名前。
    pub fn cc1_destinations(&self) -> Result<BTreeSet<String>> {
        Ok(moved_by_cc1(&self.assignments()?))
    }

    pub fn cc1(&self) -> Result<Cc1Reach> {
        let assignments = self.assignments()?;
        let moved = moved_by_cc1(&assignments);
        Ok(if moved.is_empty() {
            Cc1Reach::Unconnected
        } else if moved.iter().any(|target| self.product.is_pitch(target)) {
            Cc1Reach::FixedPitch
        } else if self.shapes_pitch(&assignments, moved) {
            Cc1Reach::Vibrato
        } else {
            Cc1Reach::NonPitch
        })
    }

    fn assignments(&self) -> Result<Vec<Assignment<'_>>> {
        let names = self.product.modulators().iter().map(|(_, name)| *name);
        for name in names.chain([MOD_WHEEL]) {
            ensure!(
                self.sources.iter().any(|source| source == name),
                ".h2p の変調元の一覧に {name} が無い"
            );
        }
        let mut found = Vec::new();
        for FixedSlot(source, depth, target) in self.product.fixed_slots().iter().chain(&LFO_SLOTS)
        {
            if let Some(source) = self.source(source)? {
                found.push(self.assignment(source, None, depth, target)?);
            }
        }
        match self.product {
            Product::TyrellN6 => {
                found.push(self.assignment("LFO1", None, "Tyrell:VtoD", "Tyrell:Tune1")?);
                if let Some(source) = self.source("Tyrell:ARMod")? {
                    let target = self.cross_mod_target()?;
                    found.push(self.assignment(source, None, CROSS_MOD_DEPTH, target)?);
                }
                for slot in 1..=2 {
                    self.matrix_assignment(
                        &mut found,
                        (
                            format!("PCore:MMS{slot}"),
                            format!("PCore:MMVS{slot}"),
                            format!("PCore:MMVD{slot}"),
                        ),
                        format!("PCore:MMD{slot}"),
                        &format!("PCore:MMT{slot}"),
                    )?;
                }
            }
            Product::Zebralette3 => {
                for slot in 1..=6 {
                    if self.number(&format!("MM{slot}:Active"))? == 0.0 {
                        continue;
                    }
                    for target in 1..=2 {
                        self.matrix_assignment(
                            &mut found,
                            (
                                format!("MM{slot}:Source"),
                                format!("MM{slot}:Via"),
                                format!("MM{slot}:ViaDpt"),
                            ),
                            format!("MM{slot}:Depth{target}"),
                            &format!("MM{slot}:Dest{target}"),
                        )?;
                    }
                }
            }
        }
        Ok(found)
    }

    fn matrix_assignment<'a>(
        &'a self,
        found: &mut Vec<Assignment<'a>>,
        (source, via, via_depth): (String, String, String),
        depth: String,
        target: &str,
    ) -> Result<()> {
        let target = self.value(target)?;
        let (Some(source), false) = (self.source(&source)?, target == NO_TARGET) else {
            return Ok(());
        };
        let section = target.split_once(':').map(|(section, _)| section);
        ensure!(
            section.is_some_and(|section| self.sections.iter().any(|known| known == section)),
            ".h2p の matrix の行き先が未知: {target}"
        );
        let via = self.source(&via)?.map(|via| (via, via_depth));
        found.push(self.assignment(source, via, &depth, target)?);
        Ok(())
    }

    fn assignment<'a>(
        &self,
        source: &'a str,
        via: Option<(&'a str, String)>,
        depth_key: &str,
        target: &str,
    ) -> Result<Assignment<'a>> {
        let via_is_active = match &via {
            Some((_, key)) => self.number(key)? != 0.0,
            None => false,
        };
        // 変調元を選んでいない cross modulation の深さは、そのまま効く。
        let target = if target == CROSS_MOD_DEPTH && self.source("Tyrell:ARMod")?.is_none() {
            self.cross_mod_target()?
        } else {
            target
        };
        Ok(Assignment {
            source,
            via,
            via_is_active,
            depth_key: depth_key.to_owned(),
            depth: self.number(depth_key)?,
            target: target.to_owned(),
        })
    }

    fn cross_mod_target(&self) -> Result<&'static str> {
        let destination = self.value("Tyrell:ARDest")?;
        match destination {
            "0" => Some(OSC2_FM),
            "1" => Some("Tyrell:PulseWidth"),
            "2" => Some("Tyrell:Cutoff"),
            _ => None,
        }
        .with_context(|| format!(".h2p の Tyrell:ARDest が未知: {destination}"))
    }

    /// `moved` を動かすと、音程に届いている変調の形が変わるか。接続は循環し得る。
    fn shapes_pitch(&self, assignments: &[Assignment], moved: BTreeSet<String>) -> bool {
        let mut visited = BTreeSet::new();
        let mut pending: Vec<_> = moved.into_iter().collect();
        while let Some(key) = pending.pop() {
            if !visited.insert(key.clone()) {
                continue;
            }
            for target in self.shaped_targets(assignments, &key) {
                if self.product.is_pitch(&target) {
                    return true;
                }
                pending.push(target);
            }
        }
        false
    }

    /// `key` を動かしたときに、動き方が変わる行き先。
    /// 深さは、保存値が 0 でも動かせば効くので値を見ない。
    fn shaped_targets(&self, assignments: &[Assignment], key: &str) -> Vec<String> {
        let modulator = self
            .product
            .modulators()
            .iter()
            .find(|(section, _)| {
                key.split_once(':')
                    .is_some_and(|(found, _)| found == *section)
                    && !INERT_WITHOUT_SOURCE
                        .iter()
                        .any(|depth| key.ends_with(depth))
            })
            .map(|(_, name)| *name);
        let active = active(assignments);
        let has_depth = |found: &&Assignment| {
            found.depth_key == key || found.via.as_ref().is_some_and(|(_, depth)| depth == key)
        };
        let reads = |found: &&Assignment| {
            modulator.is_some_and(|name| found.source == name || found.via_source() == Some(name))
        };
        assignments
            .iter()
            .filter(has_depth)
            .chain(active.into_iter().filter(reads))
            .map(|found| found.target.clone())
            .collect()
    }
}

impl Assignment<'_> {
    fn via_source(&self) -> Option<&str> {
        self.via
            .as_ref()
            .filter(|_| self.via_is_active)
            .map(|(source, _)| *source)
    }
}

/// via は深さを動かすので、行き先でなく深さに届くと数える。
fn moved_by_cc1(assignments: &[Assignment]) -> BTreeSet<String> {
    active(assignments)
        .into_iter()
        .flat_map(|found| {
            let target = (found.source == MOD_WHEEL).then(|| found.target.clone());
            let depth = (found.via_source() == Some(MOD_WHEEL)).then(|| found.depth_key.clone());
            target.into_iter().chain(depth)
        })
        .collect()
}

/// 深さが 0 でないか、0 でも別の変調が深さを動かす接続。
fn active<'a, 'b>(assignments: &'b [Assignment<'a>]) -> Vec<&'b Assignment<'a>> {
    let (mut found, mut idle): (Vec<_>, Vec<_>) =
        assignments.iter().partition(|found| found.depth != 0.0);
    loop {
        let (moved, rest): (Vec<_>, Vec<_>) = idle
            .into_iter()
            .partition(|idle| found.iter().any(|by| by.target == idle.depth_key));
        if moved.is_empty() {
            return found;
        }
        found.extend(moved);
        idle = rest;
    }
}
