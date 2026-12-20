# ADR 0016: UI向けaudio plugin catalog APIをserver共有crateで提供する

- 状態: 採用
- 決定者: user（音源を足して対応表に書き忘れると `cargo test` が落ちること）。表が中身の正しさを確かめないことは
  AI の提案で、user が承認した

## Context

play serverはpluginのロード、patch形式、state変換を既に知っている。一方でclientが同じ
plugin判定を複製すると、対応plugin追加時にclient変更が必須となり、routing規則もずれる。

## Decision

`cmrt-core::audio_plugin`をplugin具象とclientの境界にする。公開APIは`PluginKey`、
`PatchRef`、`AudioPluginInfo`、`AudioPatch`、`AudioPluginCatalog`および抽象metadata型とする。
adapter固有の拡張子、カテゴリ配置、legacy lookup prefix、voicing取得方法はこのmodule内に置く。
用途別patch roleの組み込み既定は`cmrt-server-config`が返す。

serverの`PluginKind`も`PluginKey`を持ち、patch form判定は`audio_plugin`と同じ関数を使う。
同じpatch formを扱うpluginが複数あるとき、順序による選択はせず曖昧エラーを返す。
音色無指定時のdefault indexだけは従来の意味を維持する。

`PluginKey`はplugin IDがあればID、無ければ正規化したplugin pathから作る。これは内部参照と
再生成可能cacheに限定し、MMLやHTTP/IPC wire formatへは現時点で持ち込まない。

## Consequences

clientはplugin IDやpreset形式で分岐せず、server共有crateのcatalog結果を消費できる。
routing・表示名・voicingについては、新しいadapter追加時の具象変更箇所がserver repositoryに閉じる。将来、同形式pluginを
wire越しに明示選択する必要が生じた場合は、別途protocol versionを設けて`PluginKey`を運ぶ。

## 音源 × 機能の対応表

CC1 の接続の判定、Macro 欄、Favorite の比較、F2 のランダム選択は、clap-mml-render-tui・cat-plugin-player・
audio-plugin-keyboard に音源ごとの実装がある。音源を `builtin_plugin_profiles()` に足しても、どの repo のテストも
落ちず、対応の無い機能に user が使って初めて気づく。

そこで `server-config/src/plugin_profile/tests/support_table.rs` に、1 音源 1 行・1 機能 1 列の表を置き、
行の無い音源があると `cargo test` が落ちるようにする。機能の列は struct の field なので、列を足すと全行を埋めるまで
compile が通らない。「対応しない」を選ぶときは、理由か user が受ける症状を書く。

表をこの crate に置くのは、音源の一覧がここにあり、どの client もここに依存するから。

この表で防げない漏れ:

- 「対応済み」と書いて、実は動かない。実装は client の repo にあり、依存の向きが逆なので、この crate からは見えない
- 音源の版が上がって読めなくなる。確かめた版と違えば推測で読まずに劣る側（音の比較・poly とみなす）へ回るだけで、テストは落ちない
- 表に列の無い機能。機能を足したら列も足す
