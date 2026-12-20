# ADR 0028: preset が同梱か手動導入かは、公式の同梱リストだけで決める

- 状態: 採用
- 決定者: user（同梱と手動導入（3rd party を user が手作業で入れた物）を分ける、Dexed の同梱は `Dexed_01.syx` と `SynprezFM`、Surge XT の `ironcross32` は
  手動導入、Floe library・Plogue の配布物は同梱扱い、Sforzando は sfz library ごとに 1 公式で手動導入を持たない、
  Documents 等の user 置き場は走査しない、Dexed の重複整理で `Dexed_cart_1.0` の優先度を最低にする）。
  判定の置き場・関数の形・「リストに無い物は手動導入」の規則は AI の設計
- 関連: TUI `docs/adr/0032-per-plugin-catalog-files.md`（判定結果で file を分ける側）/
  [0004](0004-syx-format-and-persistent-ids.md) / [0015](0015-sforzando-sfz-preset-load.md)

## 決定

1. 判定は I/O の無い純関数 `server_config::preset_origin(plugin_id, display) -> PresetOrigin`
   （`Bundled` / `ManuallyInstalled` / `SfzLibrary(名前)`）。`display` は preset 置き場からの相対パスで、`/` と `\` の両方を受ける
2. 公式の同梱リストに載っている物だけ `Bundled`、それ以外は全部 `ManuallyInstalled`。リストの粒度は plugin ごとに最小にする
   - 置いてある物を丸ごと同梱: Altitude・Apricot・JC303・OB-Xf・Six Sines・TyrellN6・Zebralette3・Floe・Surge XT Effects・Voyage Voyage・Shu・Dragonfly
   - Dexed: 先頭要素が `Dexed_01.syx` か `SynprezFM`（`assets/builtin_pgm.zip` が展開する物）
   - Surge XT: `patches_factory/…` と、`patches_3rdparty/<作者>/…` のうち入っている版（1.3.4）の repo にある作者
   - Vaporizer2: 置き場の直下で、repo の `VASTvaporizer/Presets/` 直下にある file 名（`preset_origin/vaporizer2_bundled.txt`）
   - TONE3000: `Factory/` の下
3. Sforzando は `sfz/<library>/…` なら `<library>`、それ以外は先頭要素（`Free Sounds`・`TableWarp2`）を library 名にする
4. 置き場は `server-config`。`plugin-presets` は `server-config` に依存できず、Surge XT・Sforzando などの plugin id 定数が
   `server-config::plugin_identity` にしか無いため
5. Dexed の一覧で同じ音の program をまとめるとき、`dexed::MERGE_FALLBACK_CARTRIDGE_DIRS`（`Dexed_cart_1.0`）の下の
   program は、他の置き場に同じ音が無いときだけ残す。それ以外の置き場どうしは path 順で先頭が残る

## 理由

- リストに無い物を同梱と見せるより、手動導入に倒すほうが安全。user が後から入れた物は何もしなくても手動導入になる
- 名前を user 追加でなく手動導入にしたのは、user 自作か 3rd party かを名前が区別できないため。user 自作の置き場は走査しないので、入るのは 3rd party だけ（user の判断）
- 更新日時などの file system の状態でなく公式の一覧で決めるので、同じ入力に同じ答えを返し、file system 無しでテストできる
- plugin 名で分岐する知識を server に閉じ込め、TUI は結果だけを使う（TUI ADR 0013）
- `Dexed_cart_1.0` は件数が膨大で玉石混交なので、選集（`Finetales`・`SynprezFM`）の program を残すことが重要（user の判断）。
  path 順のままだと "D" が先に来て、選集の program が archive の中へ吸収されていた

## 却下した案

| 案 | 却下理由 |
|---|---|
| dir の更新日時で後から足した物を見分ける | install 時刻と追加時刻が近いと分けられず、コピーし直すと変わる |
| 同梱でない物の一覧を持つ | user が足した物は事前に分からない |
| `plugin-presets` に置く | plugin id 定数の依存が逆向きになる |
| `.sf2` だけの sfz 置き場も catalog に載せる | Sforzando の state load で無音（GUI へ drop して `.sfz` へ変換したときだけ鳴る） |

## 番人テスト

- `server-config/src/preset_origin/tests.rs`（plugin ごとの Bundled・ManuallyInstalled・SfzLibrary の代表例と、リストに無い物が ManuallyInstalled になる例）
- `plugin-presets/src/patch_list/tests/listing.rs::listing_keeps_the_selection_instead_of_the_fallback_archive`
