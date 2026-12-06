//! patch 文字列（display）と音色ファイルの絶対パスを行き来するときの基点。
//!
//! display は保存済みの MML 先頭 JSON / history / DAW セルが指す永続 ID なので、
//! display ⇄ 絶対パスの規則はここ 1 か所に置く。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::shared_patch_root_dir;

/// 1 プラグインぶんの音色の基点。
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum PatchBase {
    /// 相対化しない。display は絶対パスそのもの。
    #[default]
    None,
    /// 全置き場を含む 1 本の親ディレクトリ。display はここからの相対。
    Shared(String),
    /// 置き場ごとに基点を持つ。display の先頭要素は置き場のラベルで、残りは置き場からの相対
    /// （例 `Free Sounds/Programs/Piano.sfz`）。
    ///
    /// 置き場の決まり方が互いに独立していて、共通の親に意味が無いプラグイン（Sforzando）用。
    /// 置き場どうしが別ドライブにあっても相対化できる。ラベルが実フォルダ名と別なので、
    /// 別の PC で置き場のフォルダ名が違っても display は変わらない。
    PerRoot(Vec<PatchRoot>),
}

/// [`PatchBase::PerRoot`] の置き場 1 つ。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PatchRoot {
    /// display の先頭要素。置き場どうしで重複させない。
    pub label: String,
    pub dir: String,
}

impl PatchRoot {
    /// 置き場のフォルダ名をラベルにする。
    pub fn named_by_folder(dir: &str) -> Self {
        let label = Path::new(dir).file_name().map_or_else(
            || dir.to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        Self {
            label,
            dir: dir.to_string(),
        }
    }
}

impl PatchBase {
    /// 置き場群の共通の親を基点にする。共通の親が無ければ [`PatchBase::None`]。
    pub fn shared(dirs: &[String]) -> Self {
        shared_patch_root_dir(dirs).map_or(Self::None, Self::Shared)
    }

    /// 置き場ごとに基点を持つ。置き場が無ければ [`PatchBase::None`]。
    pub fn per_root(roots: Vec<PatchRoot>) -> Self {
        if roots.is_empty() {
            Self::None
        } else {
            Self::PerRoot(roots)
        }
    }

    /// display を絶対パスへ直す。絶対パスはそのまま返す。
    ///
    /// [`PatchBase::PerRoot`] では、先頭要素とラベルが一致する置き場へ残りを繋ぐ。
    /// どの置き場とも一致しなければ入力のまま返す（別の置き場を推測しない）。
    pub fn resolve(&self, patch: &str) -> String {
        if Path::new(patch).is_absolute() {
            return patch.to_string();
        }
        match self {
            Self::None => patch.to_string(),
            Self::Shared(base) => Path::new(base).join(patch).to_string_lossy().into_owned(),
            Self::PerRoot(roots) => {
                resolve_per_root(roots, patch).unwrap_or_else(|| patch.to_string())
            }
        }
    }

    /// 絶対パスを display へ直す。区切りは `/`。基点の外なら絶対パスのまま返す。
    ///
    /// 基点と path の片方だけに `\\?\` が付いていても一致させる。保存済みの catalog cache の基点は
    /// `\\?\` 付きのまま残っている。
    pub fn display(&self, path: &Path) -> String {
        let path = dunce::simplified(path);
        let relative = match self {
            Self::None => None,
            Self::Shared(base) => path
                .strip_prefix(dunce::simplified(Path::new(base)))
                .ok()
                .map(Path::to_path_buf),
            Self::PerRoot(roots) => roots.iter().find_map(|root| {
                let relative = path
                    .strip_prefix(dunce::simplified(Path::new(&root.dir)))
                    .ok()?;
                let mut labeled = PathBuf::from(&root.label);
                // 空を push すると末尾に区切りが付く。置き場そのものはラベルだけにする。
                if !relative.as_os_str().is_empty() {
                    labeled.push(relative);
                }
                Some(labeled)
            }),
        };
        match relative {
            Some(relative) => relative.to_string_lossy().replace('\\', "/"),
            None => path.to_string_lossy().into_owned(),
        }
    }

    /// 置き場を 1 本のディレクトリとして走査できるならそのディレクトリ（ランダム選択用）。
    pub fn scan_dir(&self) -> Option<&str> {
        match self {
            Self::Shared(base) => Some(base),
            Self::None | Self::PerRoot(_) => None,
        }
    }
}

impl From<Option<String>> for PatchBase {
    /// 1 本のディレクトリ（または無し）を基点にする。
    fn from(dir: Option<String>) -> Self {
        dir.map_or(Self::None, Self::Shared)
    }
}

fn resolve_per_root(roots: &[PatchRoot], patch: &str) -> Option<String> {
    let mut parts = patch.split(['/', '\\']).filter(|part| !part.is_empty());
    let first = parts.next()?;
    let root = roots.iter().find(|root| root.label == first)?;
    let mut path = PathBuf::from(&root.dir);
    path.extend(parts);
    Some(path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests;
