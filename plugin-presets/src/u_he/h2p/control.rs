//! 音色の主なつまみ（Control A・B）を使うか、どの CC で動くか。

use super::{H2pPatch, Product};

/// 変調元の名前、CC 番号の key、作者の説明文での呼び名。
const CONTROLS: [(&str, &str, &str); 2] = [
    ("CtrlA", "PCore:CtrlA", "Ctrl A"),
    ("CtrlB", "PCore:CtrlB", "Ctrl B"),
];

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct H2pControl {
    /// 変調元に選ばれているか。深さは見ない。
    pub used: bool,
    /// factory 音色の file には無いことがある。plugin が保存した state にはある。
    pub cc: Option<u8>,
    /// 作者の説明文にある働き。
    pub name: Option<String>,
}

impl Product {
    /// 変調元を選ぶ項目の全部。
    fn source_keys(self) -> Vec<String> {
        let matrix: Vec<String> = match self {
            Self::TyrellN6 => [
                "PCore:MMS1",
                "PCore:MMS2",
                "PCore:MMVS1",
                "PCore:MMVS2",
                "Tyrell:ARMod",
            ]
            .map(str::to_owned)
            .to_vec(),
            Self::Zebralette3 => (1..=6)
                .flat_map(|slot| [format!("MM{slot}:Source"), format!("MM{slot}:Via")])
                .collect(),
        };
        self.fixed_source_keys()
            .map(str::to_owned)
            .chain(matrix)
            .collect()
    }
}

impl H2pPatch {
    /// Control A・B の順。
    pub fn controls(&self) -> [H2pControl; 2] {
        let keys = self.product.source_keys();
        let used: Vec<&str> = keys
            .iter()
            .filter(|key| !self.is_switched_off(key))
            .filter_map(|key| self.source(key).ok().flatten())
            .collect();
        CONTROLS.map(|(source, cc, called)| H2pControl {
            used: used.contains(&source),
            cc: self
                .value(cc)
                .ok()
                .and_then(|value| value.parse().ok())
                .filter(|cc| *cc < 128),
            name: self
                .usage
                .as_deref()
                .and_then(|usage| described(usage, called)),
        })
    }

    fn is_switched_off(&self, key: &str) -> bool {
        key.split_once(':')
            .and_then(|(section, _)| self.values.get(&format!("{section}:Active")))
            .is_some_and(|active| active == "0")
    }
}

/// 説明文は `'MW = soften\r\nAT, Ctrl A = vibrato'` の形で、改行は文字の `\r\n`。
fn described(usage: &str, control: &str) -> Option<String> {
    usage
        .trim_matches('\'')
        .split("\\r\\n")
        .filter_map(|entry| entry.split_once('='))
        .find(|(inputs, _)| inputs.contains(control))
        .map(|(_, name)| name.trim())
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests;
