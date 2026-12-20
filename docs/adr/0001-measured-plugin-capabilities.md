# ADR 0001: プラグインの実測仕様（descriptor と capability）

- 状態: 記録
- 関連: [0002](0002-capability-driven-ports-and-dialects.md) /
  [0006](0006-no-generic-clap-preset-api.md) / [0013](0013-serial-instantiation.md)

## 測り方

**バイナリの文字列検索ではなく実 probe。** サブコマンドが 1 本ある:

```
clap-mml-realtime-play-server probe-capabilities --plugin-path "C:\Program Files\Common Files\CLAP\VASTvaporizer2.clap"
```

`--plugin-path` を省略すると config から引ける全プラグインを 1 回で測る。
実装は `core-lib/src/render/capability_probe.rs` と `realtime-play-server/src/probe.rs`。

**文字列検索で判定してはならない理由**は [0006](0006-no-generic-clap-preset-api.md) の落とし穴を参照。

## 実測値（設計判断に効く行だけ）

| | Dexed 1.0.1 | Surge XT 1.3.4 | Vaporizer2 3.5.0 | Sforzando 2.1.2.4 | Six Sines 1.2.0 |
|---|---|---|---|---|---|
| plugin ID | `com.digital-suburban.dexed` | `org.surge-synth-team.surge-xt` | `com.vastdynamics.VAST2` | `com.Plogue Art et Technologie, Inc.sforzando` | `org.baconpaul.six-sines` |
| descriptor 数 | 1 | 1 | 1 | 1 | **2**（`.seven-outs` 版） |
| audio input port | **0** | 1 | 1 | **0** | 1 |
| audio output port | 1 | **3** | 1 | 1 | 1 |
| note dialect | **MIDI のみ** | CLAP \| MIDI \| MIDI_MPE | **MIDI のみ** | **MIDI のみ** | CLAP \| MIDI \| MIDI_MPE |
| voice-info | **なし** | あり | **なし** | あり | **なし** |
| preset-discovery factory | **NULL** | `/2` あり | **NULL** | `/2` あり | **NULL** |
| preset-load | **NULL** | `/2` と `.draft/2` あり | **NULL** | `/2` と `.draft/2` あり（実 `.sfz` は `false`） | `/2` と `.draft/2` あり（使わない。[0022](0022-six-sines-sxsnp-state-and-github-factory.md)） |

main output（port 0）はいずれも stereo `IS_MAIN`、note input port はいずれも 1 本。
name / vendor / features / params 数のような判断に効かない値は `probe-capabilities` で取る。

## いちばんの落とし穴: Surge の output は 3 本

受け入れ条件を「port の本数」で書くと **Surge が起動しなくなる。** 現行の受け入れ条件:

- output port 0 本 → エラー
- 先頭 output port が `IS_MAIN` でない → エラー
- main output が 2ch でない → エラー
- note input port 0 本 → エラー
- dialect が CLAP でも MIDI でもない → エラー

descriptor が 1 件のプラグインでは `plugin_id` の指定は必須ではないが、config には書く
（将来 descriptor が増えたときに黙って別物を掴まないため）。
**Six Sines は descriptor が 2 件あり、`plugin_id` が無いと instance を作れない。**

## note dialect が MIDI だけのプラグインは voicing probe が成立しない

MIDI dialect には `note_id` が無いので `NOTE_END` が返らない。**Dexed と Vaporizer2 が
これに当たる。** mono/poly の決め方は、プラグインごとに別の材料を使う:

| | mono/poly の材料 |
|---|---|
| Surge XT | CLAP note の `NOTE_END` を数える probe（本来の方法） |
| Dexed | インスタンス設定 `MonoMode` の既定が POLY という実測（[0005](0005-dexed-mono-mode-is-poly.md)） |
| Vaporizer2 | **音色ファイル `.vvp` の `m_uPolyMode`**（[0014](0014-vvp-as-clap-state.md)） |
| Six Sines | 音色ファイル `.sxsnp` の param `523`（[0022](0022-six-sines-sxsnp-state-and-github-factory.md)） |

ほかのプラグインの材料は `core-lib/src/audio_plugin/voicing.rs` と TUI 側 `docs/adr/0008-voicing-per-patch.md`。

## 残っている契約違反（承知のうえ）

host は広告された本数ぶんの buffer を渡すべきだが、このコードは
**Surge の 3 本のうち port 0 だけを渡して動いてきた**。直すと Surge の出音が変わりうるので
現行動作を維持している。

## 壊れたら気づく場所

- `core-lib/src/render/tests/surge.rs::surge_still_advertises_a_stereo_main_output_and_the_clap_note_dialect`
  — 落ちたら Surge が MIDI dialect 経路へ落ちている（出音が変わりうる）
- `core-lib/src/render/tests/vaporizer2.rs::vaporizer2_advertises_a_stereo_main_output_and_only_the_midi_note_dialect`
  — 落ちたら Vaporizer2 の受け入れ条件・dialect が変わった（voicing の材料の前提が崩れる）
