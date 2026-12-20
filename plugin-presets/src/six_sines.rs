//! Six Sines の音色（`.sxsnp`）から、CC1 の接続を読む。
//!
//! parameter の ID と modulation の番号は、本体の source が「一度保存に使ったら変えない」と
//! 決めている値。形に合わない物は推測で読まずエラーにする。

use std::collections::{BTreeSet, HashMap};

use anyhow::{bail, ensure, Context, Result};

use crate::Cc1Reach;

/// 変調の接続を実機の音で確かめた版。`.sxsnp` に本体の版は入っていないので、版を知っている呼び出し元が比べる。
pub const SIX_SINES_VERIFIED_VERSION: &str = "1.2.0.18ecb36";

const PATCH_ID: &str = "org.baconpaul.six-sines";

const MOD_WHEEL: u32 = 201;
/// Envelope・LFO を通した後の Macro。`400` からの、つまみの値そのものは変調で動かない。
const FIRST_MODULATED_MACRO: u32 = 410;
const OWN_LFO: u32 = 5400;
const OWN_ENVELOPE: u32 = 5401;

const ROWS_PER_NODE: u32 = 3;
/// これ以上の変調方式は FM。平均の周波数も動くので、深さを変えると音程に届き得る。
const FIRST_FM_MODE: f64 = 2.0;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Kind {
    Operator,
    Feedback,
    Mixer,
    Matrix,
    Macro,
    Tune,
    Pan,
    Output,
}

/// 変調の行を持つ単位。
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Node {
    kind: Kind,
    index: u32,
}

struct Layout {
    kind: Kind,
    name: &'static str,
    first: u32,
    stride: u32,
    count: u32,
    /// 変調元は 2 つおきで、その次の ID が深さ。
    sources: u32,
    targets: u32,
}

const fn layout(
    kind: Kind,
    name: &'static str,
    [first, stride, count, sources, targets]: [u32; 5],
) -> Layout {
    Layout {
        kind,
        name,
        first,
        stride,
        count,
        sources,
        targets,
    }
}

const LAYOUTS: [Layout; 8] = [
    layout(Kind::Operator, "Op", [1500, 250, 6, 150, 160]),
    layout(Kind::Feedback, "Feedback", [10000, 100, 6, 40, 55]),
    layout(Kind::Mixer, "Mixer", [20000, 100, 6, 50, 60]),
    layout(Kind::Matrix, "Matrix", [30000, 200, 15, 70, 80]),
    layout(Kind::Macro, "Macro", [40000, 250, 6, 50, 60]),
    layout(Kind::Tune, "Main Tune", [50000, 0, 1, 100, 200]),
    layout(Kind::Pan, "Main Pan", [51000, 0, 1, 100, 200]),
    layout(Kind::Output, "Main Output", [500, 0, 1, 120, 150]),
];

/// 効いている変調の 1 行。
struct Row {
    node: Node,
    source: u32,
    target: u32,
}

/// 変調が動かす物。
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Moved {
    /// node の値そのもの。Op は周波数比、Tune は全体の音程、Macro は出力。
    Value,
    /// Envelope か LFO が node の値を動かす深さ。
    Depth,
    Envelope,
    Lfo,
    Other,
}

pub struct SixSinesPatch {
    parameters: HashMap<u32, f64>,
}

impl SixSinesPatch {
    pub fn parse(xml: &[u8]) -> Result<Self> {
        let end = xml
            .iter()
            .rposition(|&byte| byte != 0)
            .map_or(0, |at| at + 1);
        let root = xmltree::Element::parse(&xml[..end]).context(".sxsnp が XML でない")?;
        ensure!(
            root.name == "patch" && root.attributes.get("id").map(String::as_str) == Some(PATCH_ID),
            "Six Sines の音色ではない"
        );
        let mut parameters = HashMap::new();
        for element in root
            .get_child("params")
            .context(".sxsnp に params が無い")?
            .children
            .iter()
            .filter_map(|child| child.as_element())
        {
            let attribute = |name: &str| {
                element
                    .attributes
                    .get(name)
                    .with_context(|| format!(".sxsnp の param に {name} が無い"))
            };
            let id = attribute("id")?.parse()?;
            let value: f64 = attribute("v")?.parse()?;
            ensure!(value.is_finite(), ".sxsnp の param {id} が数でない");
            parameters.insert(id, value);
        }
        // Op 1 だけは既定で鳴るので、無い物を 0 と読むと誤る。
        ensure!(
            parameters.contains_key(&1501),
            ".sxsnp に Op 1 の Active が無い"
        );
        Ok(Self { parameters })
    }

    /// CC1 が届く先。`node の名前:変調先の番号`。
    pub fn cc1_destinations(&self) -> BTreeSet<String> {
        self.rows()
            .iter()
            .filter(|row| row.source == MOD_WHEEL)
            .map(|row| format!("{}:{}", row.node.name(), row.target))
            .collect()
    }

    pub fn cc1(&self) -> Result<Cc1Reach> {
        let rows = self.rows();
        let start: Vec<_> = rows
            .iter()
            .filter(|row| row.source == MOD_WHEEL)
            .map(|row| (row.node, self.moved(row)))
            .collect();
        Ok(if start.is_empty() {
            Cc1Reach::Unconnected
        } else if self.reaches_pitch(&rows, &start, |moved| moved == Moved::Value)? {
            Cc1Reach::FixedPitch
        } else if self.reaches_pitch(&rows, &start, |_| true)? {
            Cc1Reach::Vibrato
        } else {
            Cc1Reach::NonPitch
        })
    }

    /// 古い音色には、後から足された parameter が無い。読む物の既定値は 0 で、そうでない
    /// Macro の Envelope・LFO の深さは、同じ時に足された Power（既定で切）が無ければ効かない。
    fn value(&self, id: u32) -> f64 {
        self.parameters.get(&id).copied().unwrap_or(0.0)
    }

    fn is_on(&self, id: u32) -> bool {
        self.value(id) > 0.5
    }

    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for layout in &LAYOUTS {
            for index in 0..layout.count {
                let node = Node {
                    kind: layout.kind,
                    index,
                };
                if !self.is_active(node) {
                    continue;
                }
                let base = node.base();
                for row in 0..ROWS_PER_NODE {
                    let source_id = base + layout.sources + 2 * row;
                    let source = self.value(source_id).round() as u32;
                    let depth = self.value(source_id + 1);
                    let target = self.value(base + layout.targets + row).round() as u32;
                    if source != 0 && target != 0 && depth != 0.0 {
                        rows.push(Row {
                            node,
                            source,
                            target,
                        });
                    }
                }
            }
        }
        rows
    }

    /// Macro は Power が切れていると、変調を通らずつまみの値のまま出る。
    fn is_active(&self, node: Node) -> bool {
        match node.kind {
            Kind::Tune | Kind::Pan | Kind::Output => true,
            _ => self.is_on(node.base() + 1),
        }
    }

    fn moved(&self, row: &Row) -> Moved {
        match (row.node.kind, row.target) {
            (_, 40..=49) => Moved::Envelope,
            (_, 50..=52) => Moved::Lfo,
            (Kind::Operator, 10 | 11) | (Kind::Tune, 10 | 11) | (Kind::Macro, 10) => Moved::Value,
            (Kind::Tune, 14 | 17) => Moved::Depth,
            (Kind::Operator | Kind::Macro | Kind::Tune, 20)
                if self.envelope_moves_value(row.node) =>
            {
                Moved::Depth
            }
            (Kind::Operator, 30) | (Kind::Tune, 25) if self.lfo_moves_value(row.node) => {
                Moved::Depth
            }
            (Kind::Matrix, 10 | 20 | 30) => Moved::Value,
            _ => Moved::Other,
        }
    }

    fn reaches_pitch(
        &self,
        rows: &[Row],
        start: &[(Node, Moved)],
        follows: fn(Moved) -> bool,
    ) -> Result<bool> {
        let mut visited = Vec::new();
        let mut pending = start.to_vec();
        while let Some(found @ (node, moved)) = pending.pop() {
            if !follows(moved) || visited.contains(&found) {
                continue;
            }
            visited.push(found);
            if node.kind == Kind::Matrix && self.value(node.base() + 35) >= FIRST_FM_MODE {
                bail!(
                    "{} の FM を CC1 で動かす音色は、音程への効き方を確かめていない",
                    node.name()
                );
            }
            if moved == Moved::Value && Self::is_pitch(node) {
                return Ok(true);
            }
            pending.extend(self.next(rows, node, moved));
        }
        Ok(false)
    }

    /// `node` の `moved` が動いたときに、続けて動く物。
    fn next(&self, rows: &[Row], node: Node, moved: Moved) -> Vec<(Node, Moved)> {
        let read_by = |source: u32| {
            rows.iter()
                .filter(move |row| row.source == source && (source < OWN_LFO || row.node == node))
                .map(|row| (row.node, self.moved(row)))
        };
        let mut found = Vec::new();
        match moved {
            Moved::Value if node.kind == Kind::Macro => {
                found.extend(read_by(FIRST_MODULATED_MACRO + node.index));
            }
            Moved::Depth => found.push((node, Moved::Value)),
            Moved::Envelope => {
                found.extend(read_by(OWN_ENVELOPE));
                if self.envelope_moves_value(node) {
                    found.push((node, Moved::Value));
                }
                if self.lfo_is_enveloped(node) {
                    found.push((node, Moved::Lfo));
                }
            }
            Moved::Lfo => {
                found.extend(read_by(OWN_LFO));
                if self.lfo_moves_value(node) {
                    found.push((node, Moved::Value));
                }
            }
            Moved::Value | Moved::Other => {}
        }
        found
    }

    /// ほかの Op を変調するだけの Op も含める。周波数比がずれると、聞こえる音程も動く。
    fn is_pitch(node: Node) -> bool {
        matches!(node.kind, Kind::Operator | Kind::Tune)
    }

    fn envelope_moves_value(&self, node: Node) -> bool {
        let (power, depths): (u32, &[u32]) = match node.kind {
            Kind::Operator => (106, &[2, 10]),
            // 13 は「Envelope を掛ける」設定で、つまみの深さに関わらず効く。
            Kind::Macro => (8, &[13, 15]),
            Kind::Tune => (6, &[401, 404]),
            _ => return false,
        };
        self.is_on(node.base() + power) && self.any_set(node, depths)
    }

    fn lfo_moves_value(&self, node: Node) -> bool {
        self.any_set(
            node,
            match node.kind {
                Kind::Operator => &[3, 11],
                Kind::Macro => &[16],
                Kind::Tune => &[400, 403],
                _ => &[],
            },
        )
    }

    fn lfo_is_enveloped(&self, node: Node) -> bool {
        match node.kind {
            Kind::Operator => self.is_on(node.base() + 52),
            Kind::Macro => self.is_on(node.base() + 37),
            Kind::Tune => self.is_on(node.base() + 307),
            _ => false,
        }
    }

    fn any_set(&self, node: Node, offsets: &[u32]) -> bool {
        offsets
            .iter()
            .any(|offset| self.value(node.base() + offset) != 0.0)
    }
}

impl Node {
    fn layout(self) -> &'static Layout {
        LAYOUTS
            .iter()
            .find(|layout| layout.kind == self.kind)
            .expect("全部の Kind が表にある")
    }

    fn base(self) -> u32 {
        self.layout().first + self.layout().stride * self.index
    }

    fn name(self) -> String {
        let layout = self.layout();
        if layout.count == 1 {
            layout.name.into()
        } else {
            format!("{} {}", layout.name, self.index + 1)
        }
    }
}

#[cfg(test)]
mod tests;
