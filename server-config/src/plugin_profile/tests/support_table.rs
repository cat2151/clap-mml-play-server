//! 音源 × 機能の対応表。音源を足したら 1 行足し、機能を足したら [`PluginSupport`] の列を足す。
//!
//! 機能の実装は複数の repo に散っていて、この crate からは見えない。だから確かめるのは
//! 「全音源に行があること」だけで、書いた値が正しいことは保証しない。

use super::super::builtin_plugin_profiles;
use super::*;
use crate::{NINER_PLUGIN_ID, OBXF_PLUGIN_ID};
use plugin_presets::nakst::{ALTITUDE_PLUGIN_ID, APRICOT_PLUGIN_ID};
use Support::*;

#[allow(dead_code)] // 理由と症状は、表を読む人のための物でテストは読まない。
enum Support {
    Done,
    /// 対応しなくてよい理由。
    NotNeeded(&'static str),
    /// 対応が無いために user が受ける症状。
    Missing(&'static str),
}

#[allow(dead_code)] // テストが読むのは `plugin_id` だけ。
struct PluginSupport {
    plugin_id: &'static str,
    /// CC1 で音程が変わる音色かを、音色の中の接続から読む（clap-mml-render-tui の `cc1/routing.rs`）。
    cc1_routing: Support,
    /// 音色の主なつまみを Macro 欄に出す（cat-plugin-player の `src/plugin_specific/`）。
    macro_controls: Support,
    /// 音を鳴らしただけの音色を、別の Favorite・History と数えない（同 `src/plugin_specific/`）。
    favorite_comparison: Support,
    /// mono の音色を見分ける（この repo の `core-lib/src/audio_plugin.rs` の `describe_patch`）。
    voicing: Support,
    /// 音色名から拡張子とタグを落とす（この repo の `core-lib/src/patch_tag.rs` の `patch_stem`）。
    patch_name: Support,
    /// F2 のランダム選択の候補に入る（audio-plugin-keyboard の `src/catalog.rs`）。
    keyboard_random: Support,
}

const NO_MACRO_CONTROLS: Support = NotNeeded("Macro 欄に出す対象が無い");
const STATE_IS_STABLE: Support = NotNeeded("音を鳴らしても CC1 を送っても state が変わらない");

const SUPPORT_TABLE: &[PluginSupport] = &[
    PluginSupport {
        plugin_id: SURGE_XT_PLUGIN_ID,
        // Formula のある音色など、接続を読めない一部は音の比較で判定する。
        cc1_routing: Done,
        macro_controls: Done,
        favorite_comparison: Done,
        voicing: Done,
        patch_name: Done,
        keyboard_random: Done,
    },
    PluginSupport {
        plugin_id: DEXED_PLUGIN_ID,
        cc1_routing: Done,
        macro_controls: NO_MACRO_CONTROLS,
        favorite_comparison: STATE_IS_STABLE,
        // 全音色を poly と決めている（docs/adr/0005-dexed-mono-mode-is-poly.md）。
        voicing: Done,
        patch_name: Done,
        keyboard_random: Done,
    },
    PluginSupport {
        plugin_id: OBXF_PLUGIN_ID,
        cc1_routing: Done,
        macro_controls: NO_MACRO_CONTROLS,
        favorite_comparison: STATE_IS_STABLE,
        voicing: Done,
        patch_name: Done,
        keyboard_random: Done,
    },
    PluginSupport {
        plugin_id: JC303_PLUGIN_ID,
        cc1_routing: Done,
        macro_controls: Done,
        favorite_comparison: STATE_IS_STABLE,
        voicing: Done,
        patch_name: Done,
        keyboard_random: Done,
    },
    PluginSupport {
        plugin_id: SFORZANDO_PLUGIN_ID,
        // 接続を読めない `.sfz` は音の比較で判定する。
        cc1_routing: Done,
        macro_controls: NO_MACRO_CONTROLS,
        favorite_comparison: Done,
        voicing: NotNeeded("mono の音色はあるが、どれも和音の行に入る分類ではない"),
        patch_name: Done,
        keyboard_random: Done,
    },
    PluginSupport {
        plugin_id: ALTITUDE_PLUGIN_ID,
        cc1_routing: Done,
        macro_controls: Done,
        favorite_comparison: Done,
        voicing: Done,
        patch_name: Done,
        keyboard_random: Done,
    },
    PluginSupport {
        plugin_id: APRICOT_PLUGIN_ID,
        cc1_routing: Done,
        macro_controls: NO_MACRO_CONTROLS,
        favorite_comparison: STATE_IS_STABLE,
        voicing: Done,
        patch_name: Done,
        keyboard_random: Done,
    },
    PluginSupport {
        plugin_id: NINER_PLUGIN_ID,
        cc1_routing: NotNeeded("音の比較で「音程が変わる」になる音色が無く、sweep は止まらない"),
        macro_controls: NO_MACRO_CONTROLS,
        favorite_comparison: STATE_IS_STABLE,
        voicing: NotNeeded("全部が打楽器の音色で、和音の行に入らない"),
        patch_name: Done,
        keyboard_random: Done,
    },
    PluginSupport {
        plugin_id: TYRELLN6_PLUGIN_ID,
        cc1_routing: Done,
        macro_controls: Done,
        favorite_comparison: Done,
        voicing: Done,
        patch_name: Done,
        keyboard_random: Done,
    },
    PluginSupport {
        plugin_id: ZEBRALETTE3_PLUGIN_ID,
        cc1_routing: Done,
        macro_controls: Done,
        favorite_comparison: Done,
        voicing: Done,
        patch_name: Done,
        keyboard_random: Done,
    },
    PluginSupport {
        plugin_id: VAPORIZER2_PLUGIN_ID,
        cc1_routing: Done,
        macro_controls: Done,
        favorite_comparison: Done,
        voicing: Done,
        patch_name: Done,
        keyboard_random: Done,
    },
    PluginSupport {
        plugin_id: SIX_SINES_PLUGIN_ID,
        cc1_routing: Done,
        macro_controls: Done,
        favorite_comparison: Done,
        voicing: Done,
        patch_name: Done,
        keyboard_random: Done,
    },
    PluginSupport {
        plugin_id: FLOE_PLUGIN_ID,
        cc1_routing: NotNeeded("音の比較で「音程が変わる」になる音色が無く、sweep は止まらない"),
        macro_controls: Done,
        favorite_comparison: Done,
        voicing: NotNeeded("mono の音色はあるが、どれも和音の行に入る分類ではない"),
        patch_name: Done,
        keyboard_random: Done,
    },
];

#[test]
fn every_builtin_plugin_has_a_row_in_the_support_table() {
    let unlisted: Vec<String> = builtin_plugin_profiles()
        .into_iter()
        .filter(|(_, profile)| {
            !SUPPORT_TABLE
                .iter()
                .any(|row| Some(row.plugin_id) == profile.plugin_id.as_deref())
        })
        .map(|(name, profile)| {
            let id = profile.plugin_id.as_deref().unwrap_or("plugin_id なし");
            format!("  {name} ({id})")
        })
        .collect();

    assert!(
        unlisted.is_empty(),
        "対応表に行の無い音源があります:\n{}\n\
         {} の SUPPORT_TABLE に、この音源の `PluginSupport {{ plugin_id: ..., .. }}` を 1 つ足し、\n\
         全部の列（機能）に次のどれかを書いてください。各列の意味と実装の場所は struct の comment にあります。\n\
         - Done: 対応済み\n\
         - NotNeeded(\"対応しなくてよい理由\")\n\
         - Missing(\"対応が無いために user が受ける症状\")",
        unlisted.join("\n"),
        file!(),
    );
}
