# 喫茶ひだまり ～emuera-rs LLM 連携デモ～

emuera-rs 独自の **LLM 連携機能**（ERB スクリプトから LLM を呼び出す機能）を紹介するための、小さなデモ用バリアントです。
商店街の喫茶店「ひだまり」で、二代目店主の **日向灯（ひなた あかり）** と会話します。

- 灯の返答、気分、好感度の変化は、LLM がその場で生成します。プレイヤーは自由に文章を入力して話しかけられます。
- 会話の中で灯が覚えたことは長期記憶に保存されます。後日の会話や思い出話に出てきて、セーブデータと一緒に保存されます。
- LLM 接続が無効なときは、定型文で遊べます（すべてのメニューが動きます）。

LLM 機能全体の仕様は [docs/LLM_GUIDE.md](../../docs/LLM_GUIDE.md) を参照してください。

## 遊び方

1. emuera-rs の GUI で、このフォルダ（`examples/llm-demo`）をゲームフォルダとして開きます。
2. LLM を使う場合は、メニュー **「設定 → LLM 接続設定」** を開いて次のように設定し、保存します。
   - 接続先とモデルを指定する（LM Studio などのローカル LLM サーバーがおすすめ）
   - **「LLM 接続機能を有効にする」** をオンにする
3. 「最初からはじめる」を選びます。メニューの番号を入力して進めます。

| 番号 | 内容 | 使っている LLM 機能 |
|---|---|---|
| 101 | 話しかける（自由入力） | `LLM_MEM_SEARCH` で関連する思い出を探し、`LLM_JSON` で返答・気分・好感度の変化・覚えることを受け取る。覚えることは `LLM_MEM_ADD` で保存 |
| 102 | 話題をふる | `LLM_STREAM`（返答を受信した端から表示する） |
| 103 | 思い出話をする | `LLM_MEM_SEARCH` で思い出を検索し、`LLM_CHAT` で語ってもらう |
| 104 | 灯のことを知る | `LLM_CHARA_BRIEF` が LLM に渡している内容を表示（`#LLM_EXPOSE` の効果がわかる） |
| 105 | AI 接続状態 | `LLM_READY()`、`LLM_LAST_ERROR()`、接続テスト |
| 106 | 店を出る（一日を終える） | 今日の会話から `LLM_STREAM` で灯の日記を生成し、思い出として保存 |
| 108 / 109 | セーブ / ロード | 思い出（長期記憶）は `save00.sav.llm_mem.json` のようにセーブと一緒に保存される |

GUI の「表示 → AI アシストパネル」（選択した語句の解説や翻訳など）も、このデモでそのまま試せます。

## ファイル構成

| ファイル | 内容 |
|---|---|
| `ERB/00_LLM.ERH` | `#LLM_ENABLE`（LLM 機能のオプトイン）と `#LLM_EXPOSE`（LLM に渡してよい変数）の宣言。定数と、セーブされる変数 |
| `ERB/SYSTEM.ERB` | 開店（オープニング）とメニュー |
| `ERB/TALK.ERB` | 会話の本体（各メニューの処理） |
| `ERB/UTIL.ERB` | 灯のシステムプロンプト、台詞の表示（`LLM_ESCAPE_HTML`）、エラー表示（`RESULT` のステータスコード）、定型返答 |
| `CSV/` | ゲーム情報、キャラ（あなた・灯）、`CFLAG`（好感度・会話回数・来店日数）、`CSTR`（気分・口調・関係） |
| `mock_playtest.json` | LLM サーバーなしで動作確認するための、入力と LLM 応答の台本 |

## スクリプトを書くときのポイント

- **オフライン時の代替**：LLM を呼ぶ前に `IF LLM_READY()` で確認し、無効なら定型文にしています。
- **結果の確認**：LLM 命令の後は必ず `RESULT` を確認しています（`0` が成功）。失敗時の表示は `UTIL.ERB` の `@AI失敗表示` にまとめています。
- **構造化出力**：`LLM_JSON` のスキーマは `reply:str(160); mood:enum(...); affection_delta:int(-2..3); ...` のような簡易記法です。範囲外の値は自動で丸められるので、好感度を増やしすぎることはありません。
- **安全な表示**：LLM の出力を `HTML_PRINT` で表示するときは、必ず `LLM_ESCAPE_HTML()` を通しています。`<` や `&` がタグとして解釈されるのを防ぐためです。
- **渡す情報の制限**：キャラの状態は `LLM_CHARA_BRIEF()` で渡しています。`#LLM_EXPOSE` に書いた変数だけが含まれます。
- **命令名の衝突**：`LLM_*` 命令は `#FUNCTION`/`#FUNCTIONS` の中では使えません。また、CSV の名前（例：`CSTR` の `気分`）と同じ名前のローカル変数を作ると、`CSTR:灯:気分` の添字がローカル変数の値として解釈されてしまうので注意してください。

## CLI での動作確認

```powershell
# LLM なし（定型文で動作。LLM_READY() は 0）
emuera-cli run examples/llm-demo --auto-wait --inputs "0,101,こんにちは,102,1,104,106"

# モック応答で、LLM が有効なときの流れ（13 回の LLM 呼び出し、セーブとロードを含む）を確認
emuera-cli ai-playtest examples/llm-demo --mock-script examples/llm-demo/mock_playtest.json --save-dir <作業用フォルダ>

# 実際の LLM（GUI と同じ llm_config.json）で、LLM が入力を選びながら自動プレイ
emuera-cli ai-playtest examples/llm-demo --llm-config "%APPDATA%\org.emuera.desktop\llm_config.json" --goal "灯と仲良くなる" --max-turns 16 --save-dir <作業用フォルダ>
```

登場人物・店名・設定はすべてこのデモのための創作です。
