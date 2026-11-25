# emuera-rs Architecture

`emuera-rs` is a clean-room Rust refactoring of **Emuera 1824 + 私家改造版 v24** (`MinorShift` / `妊）|дﾟ)の中の人`), targeting full compatibility with existing CSV/ERH/ERB/SAV/resource variants while eliminating global mutable singletons and coupling to WinForms.

## 1. C# to Rust Crate Mapping

| Original C# Namespace / Directory | Rust Crate | Responsibility |
|---|---|---|
| `_Library/`, `Config/`, `Sub/EraStreamReader.cs`, `Sub/StringStream.cs`, `Sub/Word*.cs`, `Sub/LexicalAnalyzer.cs`, `GameData/ParserMediator.cs`, `GameData/DefineMacro.cs`, `GameData/Expression/OperatorCode.cs` | `emuera-core` | Encoding (`Shift_JIS`/`UTF-8`/`UTF-16`), SFMT-19937 RNG, `emuera.config` / `_Replace.csv` / `debug.config`, `_Rename.csv`, stream/line-continuation reader, file discovery, diagnostic sink, lexical analyzer (`LexicalAnalyzer`, `StrForm`, macros). |
| `GameData/GameBase.cs`, `GameData/ConstantData.cs`, `GameData/Variable/VariableCode.cs`, `GameData/Variable/VariableIdentifier.cs`, `GameData/Variable/VariableData.cs`, `GameData/Variable/CharacterData.cs` | `emuera-data` | `GAMEBASE.CSV`, `VariableCode` bitflags, `ConstantData` (`VariableSize.CSV`, 26 `*NAME.CSV` tables, `CHARA*.CSV`), `CharacterData`, and `VariableData` storage. |
| `GameData/Expression/`, `GameData/Function/`, `GameData/StrForm.cs`, `GameProc/HeaderFileLoader.cs`, `GameProc/ErbLoader.cs`, `GameProc/LogicalLine*.cs`, `GameProc/UserDefined*.cs`, `GameProc/LabelDictionary.cs`, `GameProc/Function/` | `emuera-script` *(Phase 2-3)* | Expression AST/evaluator, built-in expression methods (`Creator.Method.cs`), `#DIM`/`#DIMS`/`#FUNCTION` header loader, ERB parser & CFG linker, built-in instructions (`Instraction.Child.cs`). |
| `GameView/` | `emuera-console` *(Phase 4-5)* | Virtual console line buffer, `PRINT*` formatting, `BAR`, `DRAWLINE`, button metadata, `HtmlManager` parser/renderer model, style & `StringMeasure` abstraction. |
| `Content/` | `emuera-content` *(Phase 7)* | Resource CSV sprites (`ConstImage`, `CroppedImage`) and `G*` offscreen graphics (`GraphicsImage`). |
| `GameProc/Process*.cs`, `Sub/EraDataStream.cs`, `Sub/EraBinaryData*.cs` | `emuera-engine` *(Phase 4-6)* | Step/Yield VM (`Process`, `SystemStateCode`), call stack, input request/response protocol, legacy text & binary save/load. |
| `Program.cs` (CLI / Analysis) | `emuera-cli` | Headless inspection, script verification, and automated test runner CLI. |
| `Forms/` | `apps/tauri` *(Phase 8)* | Tauri 2 + WebView2/HTML desktop application with IME, HTML_PRINT rendering, config/debug dialogs, and custom fonts/images. |

## 2. Eliminating `GlobalStatic`

In the C# source, `GlobalStatic.cs` held static mutable references (`MainWindow`, `Console`, `Process`, `GameBaseData`, `ConstantData`, `VariableData`, `VEvaluator`, `IdentifierDictionary`, `EMediator`, `LabelDictionary`) accessed from anywhere—including inside parsers, config loaders, and variable tokens. This made isolated unit testing, clean reboots, and headless embedding brittle.

In `emuera-rs`:
- **No process-wide mutable statics.**
- Configuration (`Config`, `ReplaceConfig`, `DebugConfig`), diagnostics (`DiagnosticSink`), RNG (`Sfmt19937`), macro providers (`MacroProvider` trait), and variable storage (`VariableData`) are explicit structs passed by reference (`&` / `&mut`).
- Reboot (`RESETDATA` / `Reboot`) simply drops or reconstructs the `Engine` state cleanly without lingering global state.

## 3. Step/Yield VM & Tauri 2 IPC Design

Because Tauri 2 runs the Rust backend asynchronously relative to the WebView2 UI:
- The VM executes in explicit steps (`Engine::step()`), yielding `EngineYield::NeedsInput(InputRequest)` / `EngineYield::Finished` / `EngineYield::Error(...)` rather than blocking a WinForms message loop with `Application.DoEvents()`.
- All boundary types (`ScriptPosition`, `Warning`, `Config`, `GameBase`, `InputRequest`, `DisplayLine`, `DisplayPart`, `FrontendEvent`, `FrontendCommand`) derive `serde::Serialize` and `serde::Deserialize`.
- Proposed IPC contract:
  - **Rust -> Frontend (`FrontendEvent`)**: `PrintLines(Vec<DisplayLine>)`, `ClearLines(usize)`, `ReuseLastLine(DisplayLine)`, `RequestInput(InputRequest)`, `SetTitle(String)`, `Diagnostics(Vec<Warning>)`, `PlaySound(...)`.
  - **Frontend -> Rust (`FrontendCommand`)**: `SubmitInput { request_id, value }`, `SkipMessage`, `CancelWait`, `ReloadConfig`, `RunDebugCommand(String)`.

## 4. Phased Roadmap & Private Mod (v1–v24) Coverage

- **Phase 1 (Current)**: Workspace, `emuera-core`, `emuera-data`, `emuera-cli inspect`.
  - Includes **v2.1** (`Config::reload` clears `fixed` flags), **v3** (line continuation `{VAR}` false positive), **v4** (`analysis_mode` `MaxLog = 10000`), **v8** (user-defined chara var copy in `CharacterData`), **v13** (`[SKIPSTART]..[SKIPEND]` ignores `{`/`}`), **v14** (`.csvX` extension filter `<= 4`), **v16** (ignore `ISASSI`/`助手` in `Chara*.csv`), **v23** (`NICKNAME`/`MASTERNAME` lookup), **v24** (`numeric_check` error isolation).
- **Phase 2**: `emuera-script` expressions, built-in functions (`Creator.Method.cs`), `StrForm`, `#DEFINE`/`#DIM`/`#DIMS`.
  - Includes **v5/v5.1** (`STRFORM`), **v6/v6.1/v6.2** (`UNICODE` control chars), **v7.2/v10/v1+v5** (`STRJOIN`), **v9** (`ARRAYMSORT` i64), **v11** (`#REF`), **v15** (`LOADTEXT` `\r`), **v16** (`NOSAMES`), **v19** (`ARRAYSORT` bounds).
- **Phase 3**: ERB loader, control flow (`IF`/`SELECTCASE`/`REPEAT`/`FOR`/`WHILE`/`DO`), `#FUNCTION`/`#FUNCTIONS`.
  - Includes **v9/v9.1/v11** (`REPEAT`/`FOR` `COUNT` nesting warnings), **v12** (lazy source reading on error).
- **Phase 4**: VM execution engine (`Process`, `SystemProc`, `ScriptProc`, `InputRequest`, `CALLTRAIN`).
  - Includes **v1/v2** (`SKIPDISP`), **v5.2** (`REUSELASTLINE`), **v12** (`ADDSPCHARA`), **v20** (`INPUTS` single `@`), **v22** (`CALLNAME`).
- **Phase 5**: `emuera-console` (`PRINT*`, `HTML_PRINT`, `HTML_GETPRINTEDSTR`, `BAR`, `DRAWLINE`, tooltips).
  - Includes **v2** (`HTML_GETPRINTEDSTR`), **v3/v3.1/v5.1/v10/v11** (`TOOLTIP_*`), **v4** (64-bit button value), **v9** (`SETCOLOR` on `PRINTBUTTON`/`PRINTPLAIN`), **v18** (`CUSTOMDRAWLINE`).
- **Phase 6**: Text/UTF-8 & Binary save/load (`SAVEGAME`, `LOADGAME`, `SAVEDATA`, `LOADDATA`, `SAVEGLOBAL`, `SAVEVAR`, `SAVECHARA`).
- **Phase 7**: `emuera-content` (`resources/` CSV sprites, `GCREATE`/`GDRAWSPRITE`/etc., `v8` resource clear on reboot, `v17` BMP scaling).
- **Phase 8**: Tauri 2 desktop GUI (`apps/tauri`) with HTML/CSS console view, config & debug dialogs, and keyboard macros.
