//! catalog の 1 行が、plugin 同梱の preset か、user が手作業で入れた 3rd party の preset かの判定。
//!
//! 規則は「公式の同梱リストに載っている物だけ Bundled、それ以外は全部 ManuallyInstalled」。
//! リストに無い物を同梱と見せるより手動導入に倒すほうが安全で、user が入れた物は何もしなくても
//! ManuallyInstalled になる。plugin 名で分岐する知識をここへ閉じ込め、TUI は結果だけを使う。
//! Sforzando は sfz library ごとに公式が違うので、同梱/手動導入でなく library 名で分ける。

use std::sync::OnceLock;

use plugin_presets::airwindows_consolidated::AIRWINDOWS_CONSOLIDATED_PLUGIN_ID;
use plugin_presets::dexed::DEXED_PLUGIN_ID;
use plugin_presets::dragonfly::dragonfly_plugin;
use plugin_presets::nakst::{ALTITUDE_PLUGIN_ID, APRICOT_PLUGIN_ID};
use plugin_presets::niner::NINER_PLUGIN_ID;
use plugin_presets::obxf::OBXF_PLUGIN_ID;
use plugin_presets::shu::SHU_PLUGIN_ID;
use plugin_presets::surge_fx::SURGE_FX_PLUGIN_ID;
use plugin_presets::tone3000::TONE3000_PLUGIN_ID;
use plugin_presets::vaporizer2::VAPORIZER2_PLUGIN_ID;
use plugin_presets::voyage_voyage::VOYAGE_VOYAGE_PLUGIN_ID;

use crate::plugin_identity::{
    FLOE_PLUGIN_ID, JC303_PLUGIN_ID, SFORZANDO_PLUGIN_ID, SIX_SINES_PLUGIN_ID, SURGE_XT_PLUGIN_ID,
    TYRELLN6_PLUGIN_ID, ZEBRALETTE3_PLUGIN_ID,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PresetOrigin {
    Bundled,
    /// 3rd party の preset を user が手作業で入れた物。user 自作の置き場は走査しないので入らない。
    ManuallyInstalled,
    /// Sforzando の sfz library 名。
    SfzLibrary(String),
}

/// 置いてある preset を丸ごと同梱と扱う plugin（user 置き場は走査していない）。
const ALL_BUNDLED_PLUGIN_IDS: &[&str] = &[
    ALTITUDE_PLUGIN_ID,
    APRICOT_PLUGIN_ID,
    JC303_PLUGIN_ID,
    NINER_PLUGIN_ID,
    OBXF_PLUGIN_ID,
    SIX_SINES_PLUGIN_ID,
    TYRELLN6_PLUGIN_ID,
    ZEBRALETTE3_PLUGIN_ID,
    FLOE_PLUGIN_ID,
    SURGE_FX_PLUGIN_ID,
    VOYAGE_VOYAGE_PLUGIN_ID,
    SHU_PLUGIN_ID,
    AIRWINDOWS_CONSOLIDATED_PLUGIN_ID,
];

/// Dexed の `assets/builtin_pgm.zip` が Cartridges へ展開する物。
const DEXED_BUNDLED_TOP: &[&str] = &["Dexed_01.syx", "SynprezFM"];

const SURGE_FACTORY_DIR: &str = "patches_factory";
const SURGE_THIRD_PARTY_DIR: &str = "patches_3rdparty";
/// Surge XT 1.3.4 の `resources/data/patches_3rdparty` にある作者 dir。
const SURGE_BUNDLED_THIRD_PARTY_AUTHORS: &[&str] = &[
    "A.Liv",
    "Altenberg",
    "Argitoth",
    "Bluelight",
    "Cybersoda",
    "Damon Armani",
    "Dan Maurer",
    "Databroth",
    "Emu",
    "Giana Brotherz",
    "Inigo Kennedy",
    "Jacky Ligon",
    "John Valentine",
    "Kinsey Dulcet",
    "Kuniklo",
    "Kyurumi",
    "Landosonic",
    "LinnStrument MPE",
    "Luna",
    "Malfunction",
    "Nick Moritz",
    "Noisegeek",
    "Psiome Send Sound",
    "Rare Earth",
    "Rozzer",
    "Slowboat",
    "Stefan Singer",
    "TNMG",
    "Vincent Zauhar",
    "Vospi",
    "Xenofish",
    "Zoozither",
];

/// TONE3000 の installer が置く dir（preset 置き場からの相対）。
const TONE3000_BUNDLED_TOP: &str = "Factory";

/// Sforzando の置き場のうち、中の 1 段目が library になる置き場（user bank）のラベル。
const SFZ_LIBRARIES_DIR: &str = plugin_presets::sforzando::USER_BANK_LABEL;

/// Vaporizer2 3.5.0 の repo `VASTvaporizer/Presets/` 直下の file 名（1 行 1 件）。
const VAPORIZER2_BUNDLED_LIST: &str = include_str!("preset_origin/vaporizer2_bundled.txt");

/// `display` は preset 置き場からの相対パス（instrument は catalog の `audio.reference.display`、
/// effect は preset root からの相対パス）。区切りは `/` と `\` の両方を受ける。
pub fn preset_origin(plugin_id: &str, display: &str) -> PresetOrigin {
    let parts: Vec<&str> = display
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .collect();
    let first = parts.first().copied().unwrap_or_default();
    let bundled = match plugin_id {
        SFORZANDO_PLUGIN_ID => return PresetOrigin::SfzLibrary(sfz_library(&parts).to_string()),
        DEXED_PLUGIN_ID => DEXED_BUNDLED_TOP.contains(&first),
        SURGE_XT_PLUGIN_ID => surge_is_bundled(&parts),
        VAPORIZER2_PLUGIN_ID => parts.len() == 1 && vaporizer2_bundled().contains(&first),
        TONE3000_PLUGIN_ID => parts.len() > 1 && first == TONE3000_BUNDLED_TOP,
        id => ALL_BUNDLED_PLUGIN_IDS.contains(&id) || dragonfly_plugin(id).is_some(),
    };
    if bundled {
        PresetOrigin::Bundled
    } else {
        PresetOrigin::ManuallyInstalled
    }
}

fn surge_is_bundled(parts: &[&str]) -> bool {
    match parts {
        [SURGE_FACTORY_DIR, _, ..] => true,
        [SURGE_THIRD_PARTY_DIR, author, _, ..] => {
            SURGE_BUNDLED_THIRD_PARTY_AUTHORS.contains(author)
        }
        _ => false,
    }
}

/// `sfz/<library>/…` は 2 段目、それ以外（`Free Sounds/…` など）は 1 段目が library。
fn sfz_library<'a>(parts: &[&'a str]) -> &'a str {
    match parts {
        [SFZ_LIBRARIES_DIR, library, _, ..] => library,
        [first, ..] => first,
        [] => "",
    }
}

fn vaporizer2_bundled() -> &'static [&'static str] {
    static NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        VAPORIZER2_BUNDLED_LIST
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect()
    })
}

#[cfg(test)]
mod tests;
