//! u-he の `.h2p`（TyrellN6・Zebralette3）の設定部を読む。
//!
//! 形は公開されていないので、確かめた形に合わない物は推測で読まずエラーにする。

use std::collections::HashMap;

use anyhow::{ensure, Context, Result};

mod cc1;
mod control;
mod voicing;

pub use control::H2pControl;

/// 変調の接続を実機の音で確かめた版。`.h2p` に版は入っていないので、版を知っている呼び出し元が比べる。
pub const H2P_VERIFIED_VERSION: &str = "3.0.0";

/// ここから後ろは圧縮データで、設定は入っていない。
const COMPRESSED_SECTION: &str = "// Section for ugly";
const NO_SOURCE: &str = "none";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Product {
    TyrellN6,
    Zebralette3,
}

pub struct H2pPatch {
    product: Product,
    /// 作者の説明文。中の改行は文字の `\r\n` なので 1 行に収まっている。
    usage: Option<String>,
    /// `#ms=` の名前。変調元の番号はこの並びの位置。plugin の parameter の選択肢とは番号が違う。
    sources: Vec<String>,
    sections: Vec<String>,
    /// key は `節:項目`。matrix の行き先も同じ書き方をする。
    values: HashMap<String, String>,
}

impl H2pPatch {
    /// `product` は `#AM=` に現れる製品名。違う製品の音色はエラー。
    pub fn parse(product: &str, bytes: &[u8]) -> Result<Self> {
        let known = match product {
            "TyrellN6" => Product::TyrellN6,
            "Zebralette3" => Product::Zebralette3,
            _ => anyhow::bail!("{product} の .h2p は読めない"),
        };
        let text = String::from_utf8_lossy(bytes);
        let (settings, _) = text
            .split_once(COMPRESSED_SECTION)
            .context(".h2p の設定部の終わりが無い")?;
        let mut model = None;
        let mut usage = None;
        let mut sources = Vec::new();
        let mut sections: Vec<String> = Vec::new();
        let mut values = HashMap::new();
        let mut lines = settings.lines();
        while let Some(line) = lines.next() {
            if line == "Usage:" {
                usage = lines.next().map(str::to_owned);
            } else if let Some(name) = line.strip_prefix("#AM=") {
                model = model.or(Some(name));
            } else if let Some(name) = line.strip_prefix("#ms=") {
                sources.push(name.to_owned());
            } else if let Some(name) = line.strip_prefix("#cm=") {
                sections.push(name.to_owned());
            } else if let (Some(section), Some((key, value))) =
                (sections.last(), line.split_once('='))
            {
                values.insert(format!("{section}:{key}"), value.to_owned());
            }
        }
        ensure!(
            model == Some(product),
            "{product} の音色ではない（#AM={}）",
            model.unwrap_or("なし")
        );
        ensure!(
            sources.first().is_some_and(|name| name == NO_SOURCE),
            ".h2p の変調元の一覧（#ms=）が確かめた形と違う"
        );
        Ok(Self {
            product: known,
            usage,
            sources,
            sections,
            values,
        })
    }

    fn value(&self, key: &str) -> Result<&str> {
        self.values
            .get(key)
            .map(String::as_str)
            .with_context(|| format!(".h2p に {key} が無い"))
    }

    fn number(&self, key: &str) -> Result<f64> {
        let value = self.value(key)?;
        value
            .parse()
            .ok()
            .filter(|number: &f64| number.is_finite())
            .with_context(|| format!(".h2p の {key} が数でない: {value}"))
    }

    /// `key` が選ぶ変調元の名前。選んでいなければ `None`。
    fn source(&self, key: &str) -> Result<Option<&str>> {
        let value = self.value(key)?;
        let name = value
            .parse::<usize>()
            .ok()
            .and_then(|index| self.sources.get(index))
            .with_context(|| format!(".h2p の {key} が未知の変調元を指す: {value}"))?;
        Ok((name != NO_SOURCE).then_some(name.as_str()))
    }
}

#[cfg(test)]
mod tests;
