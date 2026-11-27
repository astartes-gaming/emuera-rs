# Emuera.NET EM+EE 互換実装計画（6フェーズ設計）

- **対象リポジトリ**: `E:\AI_temp\emuera-rs`
- **互換ターゲット**: `Emuera.NET 1824+v24+EMv18+EEv56+Rikaichan`
- **公式リファレンス**: <https://evilmask.gitlab.io/emuera.em.doc/index.html>
- **参照環境（厳格に読み取り専用）**:
  - `E:\AI_temp\Emuera1824+v24`（`era紅魔館protoNTR` を含む 1824+v24 基準）
  - `E:\AI_temp\Emuera.NET 1824+v24+EMv18+EEv56+Rikaichan`

---

## 1. 方針・スコープ・制約

### 1.1 基本方針
1. **後方互換性 100% 維持**: EM+EE 拡張機能を使用しない既存の Emuera 1824+v24 バリアント（`era紅魔館protoNTR` 等）および 1808 形式バイナリ `.sav` 互換性を一切損なわない。
2. **実測ベースの仕様準拠**: CLR メタデータ・同梱ドキュメント・公式オンラインドキュメント（`search_index.json`）・サンプルスクリプトの仕様に沿って、命令・式中関数・コンフィグ・ERD・保存形式を順次実装する。

### 1.2 スコープ外機能と互換ポリシー
以下はスコープ外とするが、`emuera.config` 等にキーが含まれていてもパースエラー・警告を出さずに読み飛ばす。
- **Rikaichan**: リアルタイム翻訳辞書・辞書検索命令・`RIKAICHAN*` 設定。
- **Emuera-Anchor クリップボード監視**: 自動コピー系機能・クリップボード関連設定。
- **多言語 UI XML (`lang/*.xml`) / `Ctrl-Z` Undo**: UI 多言語切り替え・取り消し機能。
- **`UPDATECHECK` ネットワーク更新確認**: 通信による更新確認は行わない（`ForbidUpdateCheck` 設定を保持し、`UPDATECHECK` 命令実行時は安全なオフライン応答／スタブで処理）。
- **`CALLSHARP`**: .NET プラグイン実行は構文として解釈可能にしつつ、実行時は未サポートエラーを明示的に返すスタブとして扱う。

### 1.3 サウンド再生ポリシー
- `PLAYSOUND` / `PLAYBGM` / `STOPSOUND` / `STOPBGM` / `SETSOUNDVOLUME` / `SETBGMVOLUME` / `EXISTSOUND`:
  - **対応形式**: MP3 / WAV / OGG（Tauri フロントエンド WebAudio 10 チャンネル同時 SE 再生 + ループ BGM）。
  - **MIDI (`.mid`)**: クラッシュさせずログ出力のみでクリーンに無視する。ただし `EXISTSOUND` はファイル自体が `sound/` 配下に存在すれば `1` を返す。

---

## 2. 全6フェーズ構成

| Phase | テーマ | 主な対象機能 |
|---|---|---|
| **Phase 1** | 設定・前処理・文字コード・GameBase・CSV Alias・ERD 基盤 | `emuera.config` 拡張 7 項目、`setting.json`、`;^;`・`ReplaceContinuationBR`・`#` フォルダ優先読込、BOM無し UTF-8/Shift-JIS 混在読込、`バージョン名`/`バージョン情報URL`、`DAY`/`TIME`/`MONEY` CSV、`.als` エイリアス、ERD（1D〜3D/`CHARADATA`）、`GETNUM` 次元引数、`VARSIZE` `VarsizeDimConfig`、`ERDNAME`、`GETCONFIG`/`GETCONFIGS` 同期、`COUNT,-1` 禁止対応、Tauri `ConfigDialog` 同期 |
| **Phase 2** | フロー制御・リフレクション・動的変数・テキスト I/O 拡張 | `QUIT_AND_RESTART`, `FORCE_QUIT`, `FORCE_QUIT_AND_RESTART`, `FORCE_BEGIN`, `TRYCALLF`, `TRYCALLFORMF`, `VARI`, `VARS`, `EXISTFUNCTION`, `GETDOINGFUNCTION`, `GETDISPLAYLINE`, `SAVETEXT`/`LOADTEXT` 相対パス+`ValidExtension` 制限, `OUTPUTLOG` ファイル名指定, 正規表現・ビット/文字列/メモリ系補助命令・関数 |
| **Phase 3** | EM データ構造・拡張永続化 | `XML_*`、`MAP_*`、`DT_*`（DataTable / `DT_SELECT` / シリアライズ）、`VarExt.csv`、EM セーブ拡張・`ZipSaveData` 圧縮セーブ対応（非使用時は 1808 形式完全維持） |
| **Phase 4** | 入力拡張・HTML `<div>`/Island・ツールチップ・背景画像 | `BINPUT`/`BINPUTS`/`ONEBINPUT`/`ONEBINPUTS`/`INPUTANY`/`FLOWINPUT`/`FLOWINPUTS`/`MOUSEB`/`SKIPLOG`/`GETTEXTBOX`/`SETTEXTBOX`、`AWAIT`+`INPUTMOUSEKEY` ボタン対応、`PRINTN` 系、`HTML_PRINT_ISLAND`/`HTML_PRINT_ISLAND_CLEAR`、`<div>` レイアウト、`TOOLTIP_IMG` 等ツールチップ拡張、`SETBGIMAGE`/`REMOVEBGIMAGE`/`CLEARBGIMAGE` |
| **Phase 5** | グラフィックス・カスタムフォント・WebAudio | `GDRAWTEXT`, `GDRAWLINE`, `GDASHSTYLE`, `GDRAWGWITHROTATE`, `GGETFONT`/`GGETFONTSIZE`/`GGETFONTSTYLE`/`GGETTEXTSIZE`, `SPRITEDISPOSEALL`, `GCREATEFROMFILE` 相対パス拡張、`font/*.ttf`/`otf` 読み込み、WebAudio 10ch SE + BGM |
| **Phase 6** | 統合監査・実機互換検証 | `era紅魔館protoNTR` 完全回帰確認、EM+EE サンプルスクリプト群（`ERB/サンプルコード.ERB`、`ERB/カラム機能(div).ERB` 等）の包括検証・品質監査 |

---

## 3. Phase 1 詳細チェックリスト & 完了条件

### 3.1 `emuera-core` (`config.rs`, `setting.json`, `encoding.rs`, `stream.rs`)
- [x] `ConfigCode` / `Config` に EM+EE 拡張 7 項目を追加:
  - `ForbidUpdateCheck` (`UPDATECHECKを許可しない`, `bool`, 既定 `false`)
  - `UseERD` (`ERD機能を利用する`, `bool`, 既定 `true`)
  - `VarsizeDimConfig` (`VARSIZEの次元指定をERD機能に合わせる`, `bool`, 既定 `false`)
  - `CheckDuplicateIdentifier` (`ERDで定義した識別子とローカル変数の重複を確認する`, `bool`, 既定 `false`、ドキュメント表記 `"ERDの識別子とローカル変数の重複を確認する"` も受理)
  - `ReplaceContinuationBR` (`行連結の改行コードの置換文字列`, `String`, 既定 `" "`、設定ファイルでは `"..."` クォートを剥がし保存時はクォート付で書き戻す)
  - `ValidExtension` (`LOADTEXTとSAVETEXTで使える拡張子`, `String`, 既定 `"txt"` + `valid_extensions()` ヘルパー)
  - `ZipSaveData` (`セーブデータを圧縮して保存する`, `bool`, 既定 `false`)
- [x] `ConfigCode::from_key` を ASCII 大文字・小文字非区別化し、EM+EE 大文字混在キー（例: `ERAMAKER互換性に関する警告を表示する`, `セーブデータをSAVフォルダ内に作成する`）を正しく認識する。
- [x] スコープ外 `emuera.config` キー（Rikaichan / クリップボード / 表示言語 / Ctrl-Z / BOM無しUTF-8設定等）で警告やエラーを出さない。
- [x] `GETCONFIG` / `GETCONFIGS` に上記 7 項目を追加。
- [x] `SettingJson`（`UseButtonFocusBackgroundColor`, `UseNewRandom`, `UseScopedVariableInstruction`）を `setting.json` から読み込み可能にする。
- [x] `decode_era_bytes`: BOM 無しファイルで有効な UTF-8（かつ C1 制御文字 `U+0080..=U+009F` を含まない）場合は UTF-8 として復号し、それ以外は `default_encoding(lang)`（Shift-JIS 等）を維持。
- [x] `EraStreamReader`: `;^;` 行を有効行として展開し、`{ ... }` 行連結に `replace_continuation_br` を使用、`#` を含むフォルダを優先する `discover_files_prioritized` を提供。

### 3.2 `apps/tauri/frontend` (`dialogs.mjs`, `frontend.test.mjs`)
- [x] 既存の 4 タブ構成を維持し、`CONFIG_TABS` / `CONFIG_DESCRIPTIONS` / `RUST_CONFIG_EDITABLE_KEYS` に 7 項目を 1 対 1 同期。
- [x] `node --test apps/tauri/frontend/frontend.test.mjs` が全件成功する。

### 3.3 `emuera-data` (`var_code.rs`, `game_base.rs`, `constant.rs`)
- [x] `GameBase`: `バージョン名` (`version_name`), `バージョン情報URL` (`url`) を読み込み。
- [x] `VariableCode`: `DAYNAME`, `TIMENAME`, `MONEYNAME`, `GAMEBASE_VERSIONNAME`, `GAMEBASE_URL` を追加し、`COUNT` に `CAN_FORBID` フラグを設定。
- [x] `CsvNameTable`: `DAY.CSV`, `TIME.CSV`, `MONEY.CSV` を追加。
- [x] `.als` エイリアスファイルを各 CSV テーブルに対応づけ、`names` の正規名称を上書きせずに `name_to_int_dics` に追加登録。
- [x] `ErdStore`: `CSV/<Var>.csv`, `ERB/<Var>.ERD`, `<Var>@1..3.ERD` を読み込むデータモデルを構築し、同一インデックスの複数エイリアス許可・同一識別子の重複定義エラー検出・範囲外警告を実装。

### 3.4 `emuera-script` / `emuera-runtime`
- [x] `;^;`・`ReplaceContinuationBR`・`#` フォルダ優先順を `HeaderFileLoader` / `ErbLoader` へ配線。
- [x] `var_eval.rs`: `GAMEBASE_VERSIONNAME`, `GAMEBASE_URL`, `DAYNAME`, `TIMENAME`, `MONEYNAME` の評価に対応。
- [x] `Expr::ErdStrArg`: `USERGLOBAL` / `USERCHARA`（1D〜3D / `CHARADATA`）の文字列添字および `CVARSET` の解決に対応。
- [x] `GETNUM` / `GETNUMB` 第 3 引数（1 始まり次元指定）と ERD 対応、`ERDNAME`（式・命令両対応）追加、`VARSIZE` の `VarsizeDimConfig` 対応。
- [x] `CheckDuplicateIdentifier` 有効時のローカル変数・仮引数重複警告、および `COUNT,-1` 時の `REPEAT` ロード時警告＋実行時エラー。
- [x] `RuntimeGame` で `SettingJson` と ERD データをロードし、`debug_cmd.rs::preserve_fixed_fields` に 7 コンフィグを追加。

### 3.5 Phase 1 完了基準
- `cargo test --workspace` 全テスト合格（`lm_studio_live_connection_test` 等の明示 ignore 除く）
- `cargo clippy --workspace --all-targets -- -D warnings` 警告ゼロ
- `node --test apps/tauri/frontend/frontend.test.mjs` 全合格
- `cargo build -p emuera-tauri` 成功
- `E:\AI_temp\Emuera1824+v24\era紅魔館protoNTR` および `E:\AI_temp\Emuera.NET 1824+v24+EMv18+EEv56+Rikaichan` への書き込みゼロ・回帰ゼロ

---

## 4. Phase 2 実施結果

### 4.1 式中関数（`crates/emuera-script/src/methods/reflect.rs`、命令としても使用可）
| 区分 | 関数 |
|---|---|
| 関数リフレクション | `EXISTFUNCTION`（0=なし/組込, 1=通常, 2=`#FUNCTION`, 3=`#FUNCTIONS`、第2引数非0で大文字小文字無視）, `EXISTMETH`, `GETMETH`, `GETMETHS`, `ENUMFUNCBEGINSWITH/ENDSWITH/WITH`, `GETDOINGFUNCTION` |
| 変数・マクロ | `EXISTVAR`（整数1/文字列2/定数4/2次元8/3次元16 の OR）, `ENUMVAR*`, `ENUMMACRO*`, `ISDEFINED`, `GETVAR`, `GETVARS`, `SETVAR`, `VARSETEX` |
| 文字列・ファイル | `REGEXPMATCH`（2/3/4 引数形式）, `ENUMFILES`, `EXISTFILE`（Emuera.exe 基準・`..` 拒否・`\` 区切り正規化・シンボリックリンク非追跡） |
| 画面・メモリ | `GETDISPLAYLINE`, `HTML_STRINGLEN`, `HTML_STRINGLINES`, `HTML_SUBSTRING`（RESULTS:0/1）, `GETMEMORYUSAGE`（Windows はワーキングセット）, `CLEARMEMORY`（GC が無いため常に 0） |

### 4.2 命令
- `QUIT_AND_RESTART` / `FORCE_QUIT_AND_RESTART`: `Process::restart_requested()` を立てて終了し、Tauri セッションがゲームを再起動する。`FORCE_QUIT`: `QUIT` と同じ。
- `FORCE_BEGIN`: `BEGIN` の実行可否チェックを省略。
- `TRYCALLF` / `TRYCALLFORMF`: 呼び出し先が無ければ何もしない。
- `VARI` / `VARS`: 読み込み時に関数ローカルの `#DIM(S) DYNAMIC` として登録（`VARI X, n` は公式サンプルに合わせ要素数 n+1）。実行時は何もしない。
- `UPDATECHECK`: 通信しない。`ForbidUpdateCheck` なら 4、それ以外は 3。`CALLSHARP`: 実行時に未対応エラー。

### 4.3 テキスト I/O 拡張
- `SAVETEXT` / `LOADTEXT`: ファイル番号の位置に文字列を渡すと Emuera.exe 基準の相対パス。`..`・絶対パス・`ValidExtension` 外の拡張子は失敗（0 / 空文字列）。
- `OUTPUTLOG [file][, hideInfo]`: サブフォルダ付きファイル名を許可（`..` は拒否）、第2引数非0でバージョン情報を省略。

### 4.4 未対応・近似
- `ARRAYMSORTEX`: 未実装（次フェーズ以降）。
- `HTML_STRING*` は HTML をプレーンテキスト化した半角換算の近似（太字等の幅補正なし）。
- `VARI`/`VARS` を同じ関数内で再実行しても値はリセットされない（関数呼び出し時のみ初期化）。
