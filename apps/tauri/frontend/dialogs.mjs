// dialogs.mjs — Config / Debug / Clipboard / Macro dialogs.
// Each dialog = a pure model (testable in Node with a mocked `invoke`) + a DOM builder taking `doc`.

import { callWithRemoteConfirm, isLoopbackUrl, nextRequestId, LLM_PROFILE_KEYS, LLM_PROFILE_LABELS, LLM_TRANSLATE_LANGS } from "./ui.mjs";
import { MAX_GROUP, MAX_FKEY } from "./macros.mjs";

// ------------------------------------------------------------------ Config schema

const ENUMS = {
  text_drawing_mode: ["Graphics", "TextRenderer", "WinApi"],
  reduce_argument_on_load: ["Yes", "Once", "No"],
  function_not_found_warning: ["Ignore", "Later", "Once", "Display"],
  function_not_called_warning: ["Ignore", "Later", "Once", "Display"],
  use_language: ["Japanese", "Korean", "ChineseHans", "ChineseHant"],
  editor_type: ["Sakura", "TeraPad", "EmEditor", "UserSetting"],
};

/** Short explanations shown under the label (only where the label alone is not enough). */
export const CONFIG_DESCRIPTIONS = {
  use_erd: "ERHで定義した変数にCSVまたはERDファイルで識別名を付けられるようにします。",
  varsize_dim_config: "VARSIZE()の第2引数の次元番号をERDと同じ1始まり（1, 2, 3）にします。",
  check_duplicate_identifier: "ERDの識別子とローカル変数の名前が重複している場合に起動時警告を出します。",
  replace_continuation_br: "{ } による行連結で改行の代わりに挿入する文字列。",
  valid_extension: "LOADTEXT / SAVETEXT でファイルパス指定時に許可する拡張子（カンマ区切り）。",
  forbid_update_check: "UPDATECHECK命令を実行せず無効化します。",
  zip_save_data: "バイナリ形式のセーブデータを圧縮して保存します。",
  allow_multiple_instances: "同じゲームを複数同時に起動できるようにします。",
  allow_long_input_by_mouse: "1文字入力の待ちでも、ボタンのクリックなら2文字以上を入力できるようにします。",
  window_x: "ゲーム画面の幅（ピクセル）。",
  window_y: "ゲーム画面の高さ（ピクセル）。",
  max_log: "保持する履歴（バックログ）の最大行数。",
  scroll_height: "マウスホイール1回でスクロールする行数。",
  skip_frame: "処理が重いときに描画を省略してよい最大フレーム数。",
  font_name: "ゲーム画面のフォント。レイアウトが崩れないよう等幅フォントを推奨します。",
  line_height: "1行の高さ（ピクセル）。フォントサイズより小さいと文字が重なります。",
  focus_color: "マウスが乗っているボタンの文字色。",
  log_color: "履歴を遡って表示している間の文字色。",
  button_wrap: "ボタンの文字列が行末で途中改行されないようにします。",
  print_c_per_line: "PRINTC 系で1行に並べる項目数。",
  print_c_length: "PRINTC 系で揃える1項目の幅（半角文字数）。",
  search_subdirectory: "ERB / CSV フォルダのサブフォルダも読み込みます。",
  sort_with_filename: "ERB をファイル名順に読み込みます。",
  infinite_loop_alert_time: "処理がこの時間（ミリ秒）続いたら無限ループの可能性を警告します。",
  display_warning_level: "このレベル以上の警告だけを表示します（0 = すべて、1 = 通常以上、2 = エラー以上）。",
  reduce_argument_on_load: "命令の引数を読み込み時に解析しておくかどうか。",
  ignore_uncalled_function: "どこからも呼ばれない関数の解析を省きます。",
  function_not_found_warning: "存在しない関数を呼ぶ処理を見つけたときの警告の出し方。",
  function_not_called_warning: "どこからも呼ばれない関数があるときの警告の出し方。",
  last_key: "セーブデータの互換性チェックに使う値。通常は変更しません。",
  save_data_nos: "セーブ・ロード画面に一度に表示するセーブデータの数。",
  text_editor: "エラー行を開くときに使うテキストエディタのパス。",
  editor_argument: "エディタに行番号を渡す引数の書式。",
  compati_error_line: "解釈できない行があっても起動を続けます（その行は実行時にエラーになります）。",
  use_save_folder: "セーブデータをゲームフォルダ直下ではなく sav フォルダに保存します。",
  system_save_in_binary: "セーブデータをバイナリ形式で保存します。",
};

// [key, ConfigCode::code_name(), japanese label, type]
const F = (key, code, label, type = "bool") => ({ key, code, label, type, options: ENUMS[key], desc: CONFIG_DESCRIPTIONS[key] ?? "" });

export const CONFIG_TABS = [
  {
    id: "env",
    title: "環境 / 表示",
    fields: [
      F("use_mouse", "UseMouse", "マウスを使用する"),
      F("use_menu", "UseMenu", "メニューを使用する"),
      F("use_debug_command", "UseDebugCommand", "デバッグコマンドを使用する"),
      F("allow_multiple_instances", "AllowMultipleInstances", "多重起動を許可する"),
      F("auto_save", "AutoSave", "オートセーブを行なう"),
      F("use_key_macro", "UseKeyMacro", "キーボードマクロを使用する"),
      F("allow_long_input_by_mouse", "AllowLongInputByMouse", "ONEINPUT系命令でマウスによる2文字以上の入力を許可する"),
      F("sizable_window", "SizableWindow", "ウィンドウの高さを可変にする"),
      F("text_drawing_mode", "TextDrawingMode", "描画インターフェース", "enum"),
      F("window_x", "WindowX", "ウィンドウ幅", "int"),
      F("window_y", "WindowY", "ウィンドウ高さ", "int"),
      F("set_window_pos", "SetWindowPos", "起動時のウィンドウ位置を指定する"),
      F("window_pos_x", "WindowPosX", "ウィンドウ位置X", "int"),
      F("window_pos_y", "WindowPosY", "ウィンドウ位置Y", "int"),
      F("window_maximized", "WindowMaximixed", "起動時にウィンドウを最大化する"),
      F("max_log", "MaxLog", "履歴ログの行数", "int"),
      F("scroll_height", "ScrollHeight", "スクロール行数", "int"),
      F("fps", "FPS", "フレーム毎秒", "int"),
      F("skip_frame", "SkipFrame", "最大スキップフレーム数", "int"),
    ],
  },
  {
    id: "text",
    title: "テキスト / 色",
    fields: [
      F("font_name", "FontName", "フォント名", "string"),
      F("font_size", "FontSize", "フォントサイズ", "int"),
      F("line_height", "LineHeight", "一行の高さ", "int"),
      F("fore_color", "ForeColor", "文字色", "color"),
      F("back_color", "BackColor", "背景色", "color"),
      F("focus_color", "FocusColor", "選択中文字色", "color"),
      F("log_color", "LogColor", "履歴文字色", "color"),
      F("button_wrap", "ButtonWrap", "ボタンの途中で行を折りかえさない"),
      F("print_c_per_line", "PrintCPerLine", "PRINTCを並べる数", "int"),
      F("print_c_length", "PrintCLength", "PRINTCの文字数", "int"),
    ],
  },
  {
    id: "system",
    title: "システム / 解析",
    fields: [
      F("ignore_case", "IgnoreCase", "大文字小文字の違いを無視する"),
      F("use_rename_file", "UseRenameFile", "_Rename.csvを利用する"),
      F("use_replace_file", "UseReplaceFile", "_Replace.csvを利用する"),
      F("search_subdirectory", "SearchSubdirectory", "サブディレクトリを検索する"),
      F("sort_with_filename", "SortWithFilename", "読み込み順をファイル名順にソートする"),
      F("infinite_loop_alert_time", "InfiniteLoopAlertTime", "無限ループ警告までのミリ秒数", "int"),
      F("display_warning_level", "DisplayWarningLevel", "表示する最低警告レベル", "int"),
      F("display_report", "DisplayReport", "ロード時にレポートを表示する"),
      F("reduce_argument_on_load", "ReduceArgumentOnLoad", "ロード時に引数を解析する", "enum"),
      F("ignore_uncalled_function", "IgnoreUncalledFunction", "呼び出されなかった関数を無視する"),
      F("function_not_found_warning", "FunctionNotFoundWarning", "関数が見つからない警告の扱い", "enum"),
      F("function_not_called_warning", "FunctionNotCalledWarning", "関数が呼び出されなかった警告の扱い", "enum"),
      F("change_master_name_if_debug", "ChangeMasterNameIfDebug", "デバッグコマンドを使用した時にMASTERの名前を変更する"),
      F("last_key", "LastKey", "最終更新コード", "int"),
      F("save_data_nos", "SaveDataNos", "表示するセーブデータ数", "int"),
      F("warn_back_compatibility", "WarnBackCompatibility", "eramaker互換性に関する警告を表示する"),
      F("allow_function_overloading", "AllowFunctionOverloading", "システム関数の上書きを許可する"),
      F("warn_function_overloading", "WarnFunctionOverloading", "システム関数が上書きされたとき警告を表示する"),
      F("warn_normal_function_overloading", "WarnNormalFunctionOverloading", "同名の非イベント関数が複数定義されたとき警告する"),
      F("text_editor", "TextEditor", "関連づけるテキストエディタ", "string"),
      F("editor_type", "EditorType", "テキストエディタコマンドライン指定", "enum"),
      F("editor_argument", "EditorArgument", "エディタに渡す行指定引数", "string"),
      F("use_erd", "UseERD", "ERD機能を利用する"),
      F("varsize_dim_config", "VarsizeDimConfig", "VARSIZEの次元指定をERD機能に合わせる"),
      F("check_duplicate_identifier", "CheckDuplicateIdentifier", "ERDで定義した識別子とローカル変数の重複を確認する"),
      F("replace_continuation_br", "ReplaceContinuationBR", "行連結の改行コードの置換文字列", "string"),
      F("valid_extension", "ValidExtension", "LOADTEXTとSAVETEXTで使える拡張子", "string"),
      F("forbid_update_check", "ForbidUpdateCheck", "UPDATECHECKを許可しない"),
    ],
  },
  {
    id: "compat",
    title: "互換オプション",
    fields: [
      F("compati_error_line", "CompatiErrorLine", "解釈不可能な行があっても実行する"),
      F("compati_callname", "CompatiCALLNAME", "CALLNAMEが空文字列の時にNAMEを代入する"),
      F("use_save_folder", "UseSaveFolder", "セーブデータをsavフォルダ内に作成する"),
      F("compati_rand", "CompatiRAND", "擬似変数RANDの仕様をeramakerに合わせる"),
      F("compati_function_noignore_case", "CompatiFunctionNoignoreCase", "関数・属性については大文字小文字を無視しない"),
      F("system_allow_full_space", "SystemAllowFullSpace", "全角スペースをホワイトスペースに含める"),
      F("system_save_in_utf8", "SystemSaveInUTF8", "セーブデータをUTF-8で保存する"),
      F("system_save_in_binary", "SystemSaveInBinary", "セーブデータをバイナリ形式で保存する"),
      F("zip_save_data", "ZipSaveData", "セーブデータを圧縮して保存する"),
      F("compati_linefeed_as_1739", "CompatiLinefeedAs1739", "ver1739以前の非ボタン折り返しを再現する"),
      F("use_language", "useLanguage", "内部で使用する東アジア言語", "enum"),
      F("compati_call_event", "CompatiCallEvent", "イベント関数のCALLを許可する"),
      F("compati_sp_chara", "CompatiSPChara", "SPキャラを使用する"),
      F("compati_func_arg_optional", "CompatiFuncArgOptional", "ユーザー関数の全ての引数の省略を許可する"),
      F("compati_func_arg_auto_convert", "CompatiFuncArgAutoConvert", "ユーザー関数の引数に自動的にTOSTRを補完する"),
      F("system_ignore_triple_symbol", "SystemIgnoreTripleSymbol", "FORM中の三連記号を展開しない"),
      F("times_not_rigorous_calculation", "TimesNotRigorousCalculation", "TIMESの計算をeramakerにあわせる"),
      F("system_no_target", "SystemNoTarget", "キャラクタ変数の引数を補完しない"),
      F("system_ignore_string_set", "SystemIgnoreStringSet", "文字列変数の代入に文字列式を強制する"),
    ],
  },
];

export const CONFIG_FIELDS = CONFIG_TABS.flatMap((t) => t.fields);

export function colorToHex(c) {
  const h = (n) => Math.max(0, Math.min(255, n | 0)).toString(16).padStart(2, "0");
  return `#${h(c?.r ?? 0)}${h(c?.g ?? 0)}${h(c?.b ?? 0)}`;
}

export function hexToColor(s) {
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(String(s).trim());
  if (!m) return null;
  return { r: parseInt(m[1], 16), g: parseInt(m[2], 16), b: parseInt(m[3], 16) };
}

/** Coerce a raw UI value to the field's JSON type; returns `undefined` when invalid. */
export function coerceFieldValue(field, raw) {
  switch (field.type) {
    case "bool":
      return !!raw;
    case "int": {
      const n = typeof raw === "number" ? raw : Number(String(raw).trim());
      return Number.isFinite(n) && String(raw).trim() !== "" ? Math.trunc(n) : undefined;
    }
    case "color":
      return typeof raw === "object" && raw ? raw : (hexToColor(raw) ?? undefined);
    case "enum":
      return field.options.includes(raw) ? raw : undefined;
    default:
      return String(raw ?? "");
  }
}

const sameValue = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/** Case-insensitive match of a search query against a field's label, code name and description. */
export function fieldMatches(field, query) {
  const q = String(query ?? "").trim().toLowerCase();
  if (!q) return true;
  return [field.label, field.code, field.key, field.desc].some((t) => String(t ?? "").toLowerCase().includes(q));
}

export function createConfigModel(invoke) {
  let original = null;
  let draft = null;
  let defaults = null;
  let fixed = new Set();
  const model = {
    get config() { return draft; },
    get fixedKeys() { return [...fixed]; },
    get dirty() { return JSON.stringify(original) !== JSON.stringify(draft); },
    get hasDefaults() { return !!defaults; },
    async load() {
      const res = await invoke("get_config", {});
      original = res.config;
      draft = JSON.parse(JSON.stringify(res.config));
      defaults = res.defaults ? JSON.parse(JSON.stringify(res.defaults)) : null;
      fixed = new Set(res.fixed_keys ?? []);
      return model;
    },
    /** Value differs from what was loaded (unsaved edit). */
    isChanged(key) { return !!draft && !sameValue(draft[key], original?.[key]); },
    /** Value differs from the built-in default (false when defaults are unknown). */
    differsFromDefault(key) { return !!defaults && !!draft && key in defaults && !sameValue(draft[key], defaults[key]); },
    defaultOf(key) { return defaults?.[key]; },
    /** Resets one field to its default; false if locked or no default is known. */
    resetToDefault(key) {
      const field = CONFIG_FIELDS.find((f) => f.key === key);
      if (!field || !draft || !defaults || !(key in defaults) || model.isFixed(field)) return false;
      draft[key] = JSON.parse(JSON.stringify(defaults[key]));
      return true;
    },
    /** Resets every editable (non-fixed) field; returns the keys that changed. */
    resetAllToDefault() {
      const changed = [];
      for (const f of CONFIG_FIELDS) if (model.differsFromDefault(f.key) && model.resetToDefault(f.key)) changed.push(f.key);
      return changed;
    },
    isFixed(field) { return fixed.has(field.code); },
    /** Returns true when applied; false if locked by _fixed.config or invalid. */
    set(key, raw) {
      const field = CONFIG_FIELDS.find((f) => f.key === key);
      if (!field || !draft || model.isFixed(field)) return false;
      const v = coerceFieldValue(field, raw);
      if (v === undefined) return false;
      draft[key] = v;
      return true;
    },
    get(key) { return draft?.[key]; },
    reset() { draft = JSON.parse(JSON.stringify(original)); },
    /** reboot=false → "保存 (適用のみ)", reboot=true → "保存して再起動". */
    async save(reboot) {
      return invoke("save_config", { config: draft, reboot: !!reboot });
    },
  };
  return model;
}

// ------------------------------------------------------------------ Debug model

export function createDebugModel(invoke) {
  const m = {
    enabled: false,
    watches: [], // [{expr, value}]
    trace: "",
    consoleLog: "",
    lastCommand: null,
    async refresh() {
      const res = await invoke("get_debug_state", { watch_exprs: m.watches.map((w) => w.expr) });
      m.enabled = !!res.enabled;
      m.trace = res.trace ?? "";
      m.consoleLog = res.console_log ?? "";
      const byExpr = new Map((res.watches ?? []).map((w) => [w.expr, w.value]));
      m.watches = m.watches.map((w) => ({ expr: w.expr, value: byExpr.get(w.expr) ?? "" }));
      return m;
    },
    addWatch(expr) {
      const e = String(expr).trim();
      if (!e) return false;
      m.watches.push({ expr: e, value: "" });
      return true;
    },
    editWatch(index, expr) {
      const e = String(expr).trim();
      if (!m.watches[index] || !e) return false;
      m.watches[index] = { expr: e, value: "" };
      return true;
    },
    removeWatch(index) {
      if (!m.watches[index]) return false;
      m.watches.splice(index, 1);
      return true;
    },
    async loadWatchList() {
      const exprs = await invoke("load_watch_list", {});
      m.watches = (exprs ?? []).map((expr) => ({ expr, value: "" }));
      return m.watches;
    },
    async saveWatchList() {
      return invoke("save_watch_list", { exprs: m.watches.map((w) => w.expr) });
    },
    async runCommand(command) {
      const res = await invoke("run_debug_command", { command, output_debug_console: true });
      m.lastCommand = res;
      if (res.debug_console_log != null) m.consoleLog = res.debug_console_log;
      return res;
    },
  };
  return m;
}

// ------------------------------------------------------------------ Clipboard / Macro models

export function createClipboardModel(invoke, writeClipboard) {
  const m = {
    text: "",
    async load() { m.text = (await invoke("get_plain_log", {})) ?? ""; return m.text; },
    async copy() { await writeClipboard(m.text); return true; },
  };
  return m;
}

// ------------------------------------------------------------------ DOM helpers

function el(doc, tag, props = {}, ...kids) {
  const e = doc.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === "class") e.className = v;
    else if (k === "text") e.textContent = v;
    else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (v === true) e.setAttribute(k, "");
    else if (v !== false && v != null) e.setAttribute(k, v);
  }
  for (const kid of kids) if (kid) e.appendChild(typeof kid === "string" ? doc.createTextNode(kid) : kid);
  return e;
}

export function openModal(doc, title, { wide = false, onClose } = {}) {
  const overlay = el(doc, "div", { class: "modal-overlay" });
  const box = el(doc, "div", { class: "modal" + (wide ? " wide" : ""), role: "dialog", "aria-modal": "true" });
  const head = el(doc, "div", { class: "modal-head" }, el(doc, "span", { text: title }));
  const body = el(doc, "div", { class: "modal-body" });
  const foot = el(doc, "div", { class: "modal-foot" });
  const close = () => { onClose?.(); overlay.remove(); };
  head.appendChild(el(doc, "button", { class: "x", type: "button", text: "×", onclick: close, "aria-label": "閉じる" }));
  box.append(head, body, foot);
  overlay.appendChild(box);
  overlay.addEventListener("keydown", (e) => { if (e.key === "Escape") { e.stopPropagation(); close(); } });
  doc.body.appendChild(overlay);
  return { overlay, box, body, foot, close };
}

function tabs(doc, defs) {
  const bar = el(doc, "div", { class: "tabs", role: "tablist" });
  const panes = el(doc, "div", { class: "tab-panes" });
  const btns = [];
  const els = [];
  defs.forEach((d, i) => {
    const b = el(doc, "button", { type: "button", class: "tab", role: "tab", text: d.title });
    const p = el(doc, "div", { class: "tab-pane", role: "tabpanel" });
    p.appendChild(d.content);
    const sel = () => {
      btns.forEach((x, j) => { x.classList.toggle("active", j === i); els[j].hidden = j !== i; });
      d.onShow?.();
    };
    b.addEventListener("click", sel);
    btns.push(b); els.push(p);
    bar.appendChild(b); panes.appendChild(p);
  });
  const root = el(doc, "div", { class: "tabs-root" }, bar, panes);
  const select = (i) => { btns[i].click(); };
  select(0);
  return { root, select };
}

// ------------------------------------------------------------------ ConfigDialog

export async function showConfigDialog({ doc, invoke, onSaved, onError }) {
  const model = createConfigModel(invoke);
  await model.load();
  const m = openModal(doc, "コンフィグ", { wide: true });
  m.box.classList.add("config-modal");
  const inputs = new Map();
  const rows = new Map(); // key -> { row, reset, locked }

  const readInput = (f, input) => (f.type === "bool" ? input.checked : input.value);
  const writeInput = (f, input, v) => {
    if (f.type === "bool") input.checked = !!v;
    else if (f.type === "color") input.value = colorToHex(v);
    else input.value = v ?? "";
  };
  const refreshRow = (key) => {
    const r = rows.get(key);
    if (!r) return;
    r.row.classList.toggle("changed", model.isChanged(key));
    r.reset.hidden = r.locked || !model.differsFromDefault(key);
  };
  const defaultText = (f) => {
    const def = model.defaultOf(f.key);
    if (def === undefined) return "";
    if (f.type === "color") return colorToHex(def);
    if (f.type === "bool") return def ? "ON" : "OFF";
    return String(def);
  };

  const buildRow = (f) => {
    const locked = model.isFixed(f);
    const id = `cfg-${f.key}`;
    let input;
    if (f.type === "bool") input = el(doc, "input", { type: "checkbox", id });
    else if (f.type === "int") input = el(doc, "input", { type: "number", id });
    else if (f.type === "color") input = el(doc, "input", { type: "color", id });
    else if (f.type === "enum") {
      input = el(doc, "select", { id });
      for (const o of f.options) input.appendChild(el(doc, "option", { value: o, text: o }));
    } else input = el(doc, "input", { type: "text", id });
    writeInput(f, input, model.get(f.key));
    if (locked) { input.disabled = true; input.title = "_fixed.config で固定されています"; }
    input.addEventListener("change", () => {
      if (!model.set(f.key, readInput(f, input))) input.classList.add("invalid"); else input.classList.remove("invalid");
      refreshRow(f.key);
    });
    inputs.set(f.key, input);
    const title = el(doc, "label", { for: id, class: "cfg-label" + (locked ? " locked" : "") }, f.label);
    if (locked) title.appendChild(el(doc, "span", { class: "lock", text: " 🔒", title: "_fixed.config で固定されています" }));
    const meta = el(doc, "div", { class: "cfg-meta" }, el(doc, "code", { class: "cfg-code", text: f.code }));
    if (f.desc) meta.appendChild(el(doc, "span", { class: "cfg-desc", text: f.desc }));
    const reset = el(doc, "button", {
      type: "button", class: "cfg-reset", text: "↺", title: `既定値に戻す（${defaultText(f)}）`, "aria-label": `${f.label}を既定値に戻す`,
      onclick: () => {
        if (model.resetToDefault(f.key)) { writeInput(f, input, model.get(f.key)); input.classList.remove("invalid"); refreshRow(f.key); }
      },
    });
    const row = el(doc, "div", { class: "cfg-row" + (f.type === "bool" ? " bool" : "") },
      el(doc, "div", { class: "cfg-text" }, title, meta), el(doc, "div", { class: "cfg-control" }, input, reset));
    rows.set(f.key, { row, reset, locked });
    refreshRow(f.key);
    return row;
  };

  const defs = CONFIG_TABS.map((tab) => {
    const content = el(doc, "div", { class: "cfg-grid" });
    for (const f of tab.fields) content.appendChild(buildRow(f));
    return { title: tab.title, content };
  });

  const search = el(doc, "input", {
    type: "search", class: "cfg-search", id: "cfg-search", autocomplete: "off", spellcheck: "false",
    placeholder: "設定を検索（名前・説明・emuera.config のキー）",
  });
  const empty = el(doc, "p", { class: "cfg-empty", text: "一致する設定がありません。" });
  empty.hidden = true;
  const tabsUi = tabs(doc, defs);
  const applyFilter = () => {
    const q = search.value;
    const searching = q.trim() !== "";
    // While searching, every tab pane is shown at once so hits from all tabs are visible.
    tabsUi.root.classList.toggle("searching", searching);
    let hits = 0;
    for (const f of CONFIG_FIELDS) {
      const on = fieldMatches(f, q);
      rows.get(f.key).row.hidden = !on;
      if (on) hits++;
    }
    empty.hidden = !searching || hits > 0;
  };
  search.addEventListener("input", applyFilter);
  search.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && search.value) { e.stopPropagation(); search.value = ""; applyFilter(); }
  });
  m.body.append(el(doc, "div", { class: "cfg-toolbar" }, search), tabsUi.root, empty);

  const act = async (reboot) => {
    try {
      const snap = await model.save(reboot);
      m.close();
      onSaved?.(snap, reboot);
    } catch (e) { onError?.(e); }
  };
  const resetAll = el(doc, "button", {
    type: "button", id: "cfg-reset-all", class: "ghost", text: "すべて既定値に戻す",
    onclick: () => {
      for (const key of model.resetAllToDefault()) {
        const f = CONFIG_FIELDS.find((x) => x.key === key);
        writeInput(f, inputs.get(key), model.get(key));
        inputs.get(key).classList.remove("invalid");
        refreshRow(key);
      }
    },
  });
  resetAll.disabled = !model.hasDefaults;
  m.foot.append(
    resetAll,
    el(doc, "span", { class: "spacer" }),
    el(doc, "button", { type: "button", id: "cfg-cancel", text: "キャンセル", onclick: m.close }),
    el(doc, "button", { type: "button", id: "cfg-save", text: "保存 (適用のみ)", onclick: () => act(false) }),
    el(doc, "button", { type: "button", id: "cfg-save-reboot", class: "primary", text: "保存して再起動", onclick: () => act(true) }),
  );
  search.focus?.();
  return { model, modal: m, inputs };
}

// ------------------------------------------------------------------ DebugDialog

function aiPrompt(doc, { id, label, action, request, render, onError }) {
  let active;
  const input = el(doc, "input", { id, type: "text", placeholder: label, "aria-label": label });
  const status = el(doc, "p", { role: "status" });
  const results = el(doc, "div", { class: "ai-details" });
  const cancel = () => {
    if (!active) return;
    active.abort();
    active = undefined;
    stop.disabled = true;
    status.textContent = "中断しました";
  };
  const stop = el(doc, "button", { type: "button", text: "中断", disabled: true, onclick: cancel });
  const run = async () => {
    const goal = input.value.trim();
    if (!goal) return;
    cancel();
    const abort = new AbortController();
    active = abort;
    results.replaceChildren();
    status.textContent = "実行中";
    stop.disabled = false;
    try {
      const result = await request(goal, abort.signal);
      if (abort.signal.aborted) return;
      if (!result || result.cancelled) { status.textContent = "中断しました"; return; }
      if (result.blocked_remote) throw new Error("ローカル限定設定により外部送信をブロックしました");
      if (!result.ok) throw new Error(result.error ?? "AI リクエストに失敗しました");
      render(results, result.data);
      status.textContent = "完了";
    } catch (e) {
      if (!abort.signal.aborted) { status.textContent = String(e.message ?? e); onError?.(e); }
    } finally {
      if (active === abort) { active = undefined; stop.disabled = true; }
    }
  };
  const root = el(doc, "section", {}, el(doc, "div", { class: "row ai-prompt" }, input,
    el(doc, "button", { type: "button", text: action, onclick: run }), stop), status, results);
  return { root, cancel };
}

export function showDebugDialog({ doc, invoke, invokeAi, onError }) {
  const model = createDebugModel(invoke);
  const m = openModal(doc, "デバッグウィンドウ", { wide: true, onClose: () => {
    watchAi.cancel();
    traceAi.cancel();
    traceRead++;
  } });
  const requestAi = invokeAi ?? (async (command, args) => {
    const result = await invoke(command, { ...args, request_id: nextRequestId(command), allow_remote: false });
    return typeof result?.ok === "boolean" ? result : { ok: true, data: result };
  });
  const guard = (f) => async (...a) => { try { await f(...a); } catch (e) { onError?.(e); } };

  const tbody = el(doc, "tbody");
  const drawWatch = () => {
    tbody.replaceChildren();
    model.watches.forEach((w, i) => {
      const exprIn = el(doc, "input", { type: "text", value: w.expr, class: "w-expr" });
      exprIn.addEventListener("change", () => { model.editWatch(i, exprIn.value); drawWatch(); });
      tbody.appendChild(el(doc, "tr", {}, el(doc, "td", {}, exprIn), el(doc, "td", { class: "w-val", text: w.value }),
        el(doc, "td", {}, el(doc, "button", { type: "button", text: "削除", onclick: () => { model.removeWatch(i); drawWatch(); } }))));
    });
  };
  const newExpr = el(doc, "input", { type: "text", placeholder: "式 (例: FLAG:0)", id: "dbg-new-expr" });
  const refresh = guard(async () => { await model.refresh(); drawWatch(); traceEl.textContent = model.trace; consoleEl.textContent = model.consoleLog; });
  const watchPane = el(doc, "div", {},
    el(doc, "div", { class: "row" }, newExpr,
      el(doc, "button", { type: "button", text: "追加", onclick: () => { if (model.addWatch(newExpr.value)) { newExpr.value = ""; drawWatch(); refresh(); } } }),
      el(doc, "button", { type: "button", text: "更新", onclick: refresh }),
      el(doc, "button", { type: "button", text: "ウォッチ読込", onclick: guard(async () => { await model.loadWatchList(); drawWatch(); await refresh(); }) }),
      el(doc, "button", { type: "button", text: "ウォッチ保存", onclick: guard(() => model.saveWatchList()) })),
    el(doc, "table", { class: "watch" }, el(doc, "thead", {}, el(doc, "tr", {}, el(doc, "th", { text: "式" }), el(doc, "th", { text: "値" }), el(doc, "th"))), tbody));
  const traceEl = el(doc, "pre", { class: "logbox", id: "dbg-trace" });
  const consoleEl = el(doc, "pre", { class: "logbox", id: "dbg-console" });
  const cmdIn = el(doc, "input", { type: "text", id: "dbg-cmd", placeholder: "デバッグコマンド" });
  const runCmd = guard(async () => {
    const c = cmdIn.value.trim();
    if (!c) return;
    const res = await model.runCommand(c);
    cmdIn.value = "";
    consoleEl.textContent = model.consoleLog;
    if (res.message) consoleEl.textContent += `\n${res.message}`;
    onError && !res.ok && res.message && onError(new Error(res.message));
  });
  cmdIn.addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.isComposing) runCmd(); });
  const consolePane = el(doc, "div", {}, consoleEl, el(doc, "div", { class: "row" }, cmdIn, el(doc, "button", { type: "button", text: "実行", onclick: runCmd })));
  const watchItem = (w, action) => el(doc, "li", {},
    el(doc, "code", { text: w.expr }),
    w.label && el(doc, "strong", { text: w.label }),
    w.reason && el(doc, "span", { text: w.reason }),
    el(doc, "span", { text: w.valid ? String(w.preview_value ?? "—") : `無効: ${w.validation_error ?? ""}` }),
    el(doc, "button", { type: "button", text: action, disabled: !w.valid,
      onclick: () => { if (w.valid && model.addWatch(w.expr)) { drawWatch(); return refresh(); } } }));
  const watchAi = aiPrompt(doc, {
    id: "dbg-ai-goal", label: "監視したい変数", action: "AI 提案", onError,
    request: (goal, signal) => requestAi("suggest_debug_watches", { goal }, { signal }),
    render: (out, data) => out.append(el(doc, "p", { text: data.summary }),
      el(doc, "ul", {}, ...(data.suggestions ?? []).map((w) => watchItem(w, "追加")))),
  });
  watchPane.prepend(watchAi.root);
  const traceAi = aiPrompt(doc, {
    id: "dbg-trace-question", label: "トレースについての質問", action: "AI 原因分析", onError,
    request: (question, signal) => requestAi("analyze_debug_trace",
      { question, watch_exprs: model.watches.map((w) => w.expr) }, { signal }),
    render: (out, data) => out.append(el(doc, "p", { text: data.summary }),
      el(doc, "ul", {}, ...(data.hypotheses ?? []).map((h) => el(doc, "li", {},
        el(doc, "strong", { text: h.cause }), el(doc, "span", { text: `確信度: ${h.confidence}` }),
        el(doc, "span", { text: h.evidence })))),
      el(doc, "ul", {}, ...(data.cautions ?? []).map((c) => el(doc, "li", { text: c }))),
      el(doc, "ul", {}, ...(data.suggested_watches ?? []).map((w) => watchItem(w, "ウォッチに追加")))),
  });
  const llmRows = el(doc, "ul", { class: "ai-details", role: "status" });
  let traceRead = 0;
  const readTraces = guard(async () => {
    const read = ++traceRead;
    const entries = await invoke("get_llm_traces", {});
    if (read !== traceRead) return;
    llmRows.replaceChildren(...entries.map((t) => el(doc, "li", {},
      el(doc, "strong", { text: [t.feature, t.profile, t.model, `${t.elapsed_ms} ms`].join(" / ") }),
      el(doc, "span", { class: "ai-origin", text: t.is_remote ? "リモート" : "ローカル" }),
      t.fallback_reason && el(doc, "p", { text: t.fallback_reason }),
      t.error && el(doc, "p", { text: t.error }),
      el(doc, "details", {}, el(doc, "summary", { text: "詳細" }),
        ...[["プロンプト要約", t.prompt_summary], ["生の応答", t.raw_snippet], ["検証済みの応答", t.validated_snippet]]
          .map(([label, value]) => el(doc, "div", {}, el(doc, "strong", { text: label }),
            el(doc, "pre", { class: "logbox", text: value ?? "" })))))));
    if (!entries.length) llmRows.textContent = "LLM トレースはありません";
  });
  m.body.appendChild(tabs(doc, [
    { title: "変数ウォッチ", content: watchPane, onShow: refresh },
    { title: "トレース", content: el(doc, "div", {}, traceAi.root, traceEl), onShow: refresh },
    { title: "コンソール", content: consolePane, onShow: refresh },
    { title: "LLM トレース", content: el(doc, "div", {}, el(doc, "button",
      { type: "button", text: "更新", onclick: readTraces }), llmRows), onShow: readTraces },
  ]).root);
  m.foot.append(el(doc, "button", { type: "button", text: "閉じる", onclick: m.close }));
  return { model, modal: m };
}

// ------------------------------------------------------------------ ClipboardDialog

export async function showClipboardDialog({ doc, invoke, writeClipboard, onError }) {
  const model = createClipboardModel(invoke, writeClipboard ?? ((t) => doc.defaultView?.navigator?.clipboard?.writeText(t)));
  await model.load();
  const m = openModal(doc, "ログのコピー", { wide: true });
  const ta = el(doc, "textarea", { readonly: true, class: "clip-text", id: "clip-text" });
  ta.value = model.text;
  m.body.appendChild(ta);
  m.foot.append(
    el(doc, "button", { type: "button", id: "clip-copy", text: "クリップボードにコピー", onclick: async () => { try { await model.copy(); } catch (e) { onError?.(e); } } }),
    el(doc, "button", { type: "button", text: "閉じる", onclick: m.close }),
  );
  ta.scrollTop = ta.scrollHeight;
  return { model, modal: m };
}

// ------------------------------------------------------------------ MacroDialog

export function showMacroDialog({ doc, macros, invokeAi, onError }) {
  const m = openModal(doc, "キーボードマクロ", { onClose: () => draft?.cancel() });
  const sel = el(doc, "select", { id: "macro-group" });
  const rows = el(doc, "div", { class: "macro-rows" });
  const draw = () => {
    sel.replaceChildren();
    for (let g = 0; g < MAX_GROUP; g++) {
      const o = el(doc, "option", { value: String(g), text: `${g}: ${macros.groups[g] ?? ""}` });
      if (g === macros.activeGroup) o.selected = true;
      sel.appendChild(o);
    }
    rows.replaceChildren();
    for (let f = 0; f < MAX_FKEY; f++) {
      const input = el(doc, "input", { type: "text", value: macros.getMacro(f), "data-fkey": String(f) });
      input.addEventListener("change", async () => { try { await macros.setMacro(f, input.value); } catch (e) { onError?.(e); } });
      rows.appendChild(el(doc, "label", { class: "macro-row" }, el(doc, "span", { text: `F${f + 1}` }), input));
    }
  };
  sel.addEventListener("change", () => { macros.setActiveGroup(Number(sel.value)); draw(); });
  draw();
  const draft = invokeAi && aiPrompt(doc, {
    id: "macro-ai-goal", label: "マクロで行いたい操作", action: "AI 下書き", onError,
    request: (goal, signal) => invokeAi("draft_key_macro", { goal }, { signal }),
    render: (out, data) => {
      const key = el(doc, "select", { "aria-label": "反映先のキー" },
        ...Array.from({ length: MAX_FKEY }, (_, f) => el(doc, "option", { value: String(f), text: `F${f + 1}` })));
      const apply = el(doc, "button", { type: "button", text: "キーに反映", onclick: async () => {
        apply.disabled = true;
        try { await macros.setMacro(Number(key.value), data.sequence); draw(); }
        catch (e) { onError?.(e); }
        finally { apply.disabled = false; }
      } });
      out.append(el(doc, "p", { text: data.summary }), el(doc, "pre", { class: "logbox", text: data.sequence }),
        el(doc, "p", { text: data.explanation }),
        el(doc, "ul", {}, ...(data.cautions ?? []).map((c) => el(doc, "li", { text: c }))), key, apply);
    },
  });
  m.body.append(el(doc, "div", { class: "row" }, el(doc, "span", { text: "グループ: " }), sel), rows);
  if (draft) m.body.prepend(draft.root);
  m.foot.append(el(doc, "button", { type: "button", text: "閉じる", onclick: m.close }));
  return { modal: m, redraw: draw };
}

// ------------------------------------------------------------------ LlmDialog

export const LLM_PRESETS = [
  { id: "lmstudio", label: "LM Studio", base_url: "http://localhost:1234/v1", api_key: "", reasoning_effort: "none" },
  { id: "strata", label: "Strata", base_url: "http://127.0.0.1:8080/v1", api_key: "", reasoning_effort: "low" },
  { id: "openai", label: "OpenAI", base_url: "https://api.openai.com/v1", api_key: null, reasoning_effort: null },
];

const PROFILE_FIELDS = ["base_url", "api_key", "model", "reasoning_effort",
  "temperature", "max_tokens", "timeout_secs", "system_prompt"];

function isLlmEndpoint(raw) {
  try {
    return ["http:", "https:"].includes(new URL(raw).protocol);
  } catch {
    return false;
  }
}

function setLlmField(target, key, raw) {
  switch (key) {
    case "remote_policy":
      if (!["local_only", "confirm_remote", "allow_remote"].includes(raw)) return false;
      target.remote_policy = raw;
      return true;
    case "mask_sensitive":
    case "warmup_on_load":
    case "enabled":
      target[key] = !!raw;
      return true;
    case "translate_lang":
      if (!LLM_TRANSLATE_LANGS.some(([code]) => code === raw)) return false;
      target.translate_lang = raw;
      return true;
    case "base_url":
    case "api_key":
    case "model":
    case "system_prompt":
      target[key] = String(raw ?? "");
      return true;
    case "reasoning_effort": {
      const v = raw === "" || raw == null ? null : String(raw);
      if (v !== null && !["none", "low", "medium", "high"].includes(v)) return false;
      target.reasoning_effort = v;
      return true;
    }
    case "temperature": {
      if (raw === "" || raw == null) { target.temperature = null; return true; }
      const n = Number(String(raw).trim());
      if (!Number.isFinite(n) || n < 0 || n > 2) return false;
      target.temperature = n;
      return true;
    }
    case "max_tokens": {
      if (raw === "" || raw == null) { target.max_tokens = null; return true; }
      const n = Number(String(raw).trim());
      if (!Number.isInteger(n) || n < 1) return false;
      target.max_tokens = n;
      return true;
    }
    case "timeout_secs": {
      const n = Number(String(raw).trim());
      if (!Number.isInteger(n) || n < 1 || n > 600) return false;
      target.timeout_secs = n;
      return true;
    }
    default:
      return false;
  }
}

export function showRemoteConfirmDialog({ doc, endpoint, preview, signal }) {
  if (signal?.aborted) return Promise.resolve(false);
  return new Promise((resolve) => {
    const m = openModal(doc, "外部サービスへの送信確認");
    const finish = (allowed) => {
      doc.removeEventListener("keydown", escape, true);
      signal?.removeEventListener("abort", abort);
      m.close();
      resolve(allowed);
    };
    const abort = () => finish(false);
    const escape = (e) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      finish(false);
    };
    doc.addEventListener("keydown", escape, true);
    signal?.addEventListener("abort", abort, { once: true });
    m.box.querySelector(".modal-head button").addEventListener("click", abort);
    m.body.append(
      el(doc, "p", { text: "送信先 " + endpoint }),
      el(doc, "p", { text: "Era のログや警告には個人情報や成人向けの内容が含まれることがあります。送信前に内容を確認してください。" }),
      el(doc, "pre", { class: "ai-result", text: preview }),
    );
    m.foot.append(
      el(doc, "button", { type: "button", text: "キャンセル", onclick: abort }),
      el(doc, "button", { type: "button", text: "今回のみ送信する", onclick: () => finish(true) }),
    );
    m.box.addEventListener("mousedown", (e) => {
      if (e.target.closest("button")) e.preventDefault();
    });
  });
}

function unwrapLlmOutcome(result) {
  if (result?.blocked_remote) throw new Error("ローカル限定設定により外部通信をブロックしました");
  if (result?.needs_confirmation) throw new Error("外部送信の確認が必要です");
  if (result && Object.hasOwn(result, "data")) {
    if (!result.ok) throw new Error(result.error ?? "LLM リクエストが中断されました");
    return result.data;
  }
  return result;
}

export function createLlmModel(invoke, confirmRemote) {
  function connectionRequest(command, args, allowRemote) {
    return callWithRemoteConfirm(
      (payload) => invoke(command, payload),
      (approved, confirm_token) => ({ ...args, ...((approved || allowRemote) && { allow_remote: true }),
        ...(confirm_token && { confirm_token }) }),
      { confirmRemote },
    );
  }

  let original = null;
  let draft = null;
  const model = {
    models: [],
    lastTest: null,
    busy: false,
    get config() { return draft; },
    get dirty() { return JSON.stringify(original) !== JSON.stringify(draft); },
    async load() {
      const cfg = await invoke("get_llm_config", {});
      original = JSON.parse(JSON.stringify(cfg));
      draft = JSON.parse(JSON.stringify(cfg));
      model.lastTest = null;
      return model;
    },
    set(key, raw) {
      if (!draft) return false;
      return setLlmField(draft, key, raw);
    },
    setProfileField(profileKey, field, raw) {
      if (!draft || !LLM_PROFILE_KEYS.includes(profileKey) || !PROFILE_FIELDS.includes(field)) return false;
      const profile = { ...draft.profiles?.[profileKey] };
      if (raw == null || String(raw).trim() === "") {
        delete profile[field];
      } else if (field === "base_url" && !isLlmEndpoint(raw)) {
        return false;
      } else if (!setLlmField(profile, field, raw)) {
        return false;
      }
      if (Object.keys(profile).some((key) => profile[key] != null)) {
        (draft.profiles ??= {})[profileKey] = profile;
      } else {
        model.clearProfile(profileKey);
      }
      return true;
    },
    clearProfile(profileKey) {
      if (!draft || !LLM_PROFILE_KEYS.includes(profileKey)) return false;
      if (draft.profiles) {
        delete draft.profiles[profileKey];
        if (!Object.keys(draft.profiles).length && original.profiles == null) {
          if (Object.hasOwn(original, "profiles")) draft.profiles = original.profiles;
          else delete draft.profiles;
        }
      }
      return true;
    },
    applyPreset(id) {
      const preset = LLM_PRESETS.find((p) => p.id === id);
      if (!preset || !draft) return false;
      draft.base_url = preset.base_url;
      if (preset.api_key != null) draft.api_key = preset.api_key;
      draft.reasoning_effort = preset.reasoning_effort;
      return true;
    },
    reset() {
      if (!original) return;
      draft = JSON.parse(JSON.stringify(original));
      model.lastTest = null;
    },
    async fetchModels(allowRemote = false) {
      if (!draft) throw new Error("LLM設定が読み込まれていません");
      model.busy = true;
      try {
        const list = await connectionRequest("list_llm_models", { config: structuredClone(draft) }, allowRemote);
        if (list === null) return null;
        const data = unwrapLlmOutcome(list);
        model.models = Array.isArray(data) ? data : [];
        return model.models;
      } finally {
        model.busy = false;
      }
    },
    async testConnection(prompt = "", allowRemote = false) {
      if (!draft) throw new Error("LLM設定が読み込まれていません");
      model.busy = true;
      try {
        const res = await connectionRequest("test_llm_connection", {
          config: structuredClone(draft),
          prompt: String(prompt ?? "").trim() || null,
        }, allowRemote);
        if (res === null) return null;
        model.lastTest = unwrapLlmOutcome(res);
        return model.lastTest;
      } finally {
        model.busy = false;
      }
    },
    async save() {
      if (!draft) throw new Error("LLM設定が読み込まれていません");
      const saved = await invoke("save_llm_config", { config: draft });
      original = JSON.parse(JSON.stringify(saved));
      draft = JSON.parse(JSON.stringify(saved));
      return saved;
    },
  };
  return model;
}

export async function showLlmDialog({ doc, invoke, onSaved, onError }) {
  const model = createLlmModel(invoke, async ({ endpoint, preview }) => {
    const before = JSON.stringify(model.config);
    const approved = await showRemoteConfirmDialog({ doc, endpoint, preview });
    return approved && m.overlay.isConnected && before === JSON.stringify(model.config);
  });
  await model.load();
  const m = openModal(doc, "LLM 接続設定（OpenAI 互換）", { wide: true });

  const cfg = () => model.config;
  const enabledIn = el(doc, "input", { type: "checkbox", id: "llm-enabled" });
  const baseUrlIn = el(doc, "input", { type: "text", id: "llm-base-url", placeholder: "http://localhost:1234/v1" });
  const apiKeyIn = el(doc, "input", { type: "password", id: "llm-api-key", autocomplete: "off", placeholder: "ローカル環境では空欄可" });
  const toggleKeyBtn = el(doc, "button", { type: "button", text: "表示" });
  toggleKeyBtn.addEventListener("click", () => {
    const show = apiKeyIn.type === "password";
    apiKeyIn.type = show ? "text" : "password";
    toggleKeyBtn.textContent = show ? "隠す" : "表示";
  });

  const modelList = el(doc, "datalist", { id: "llm-model-list" });
  const modelIn = el(doc, "input", { type: "text", id: "llm-model", list: "llm-model-list", placeholder: "モデル ID (例: gemma4-12b-qat-uncensored-hauhaucs-balanced)" });
  const fetchBtn = el(doc, "button", { type: "button", id: "llm-fetch-models", text: "モデル取得" });
  const effortSel = el(doc, "select", { id: "llm-reasoning" },
    el(doc, "option", { value: "", text: "指定しない（省略）" }),
    el(doc, "option", { value: "none", text: "none" }),
    el(doc, "option", { value: "low", text: "low" }),
    el(doc, "option", { value: "medium", text: "medium" }),
    el(doc, "option", { value: "high", text: "high" }),
  );
  const tempIn = el(doc, "input", { type: "number", id: "llm-temperature", step: "0.1", min: "0", max: "2", placeholder: "0.7" });
  const maxTokIn = el(doc, "input", { type: "number", id: "llm-max-tokens", min: "1", placeholder: "512" });
  const timeoutIn = el(doc, "input", { type: "number", id: "llm-timeout", min: "1", max: "600" });
  const sysPromptIn = el(doc, "textarea", { id: "llm-system-prompt", class: "llm-textarea", rows: "3", placeholder: "任意のシステムプロンプト" });

  const testPromptIn = el(doc, "input", { type: "text", id: "llm-test-prompt", placeholder: "テストメッセージ（空欄時は定型挨拶）" });
  const testBtn = el(doc, "button", { type: "button", id: "llm-test-btn", text: "接続テスト" });
  const resultBox = el(doc, "div", { id: "llm-test-result", class: "llm-test-result hidden" });
  const saveBtn = el(doc, "button", { type: "button", id: "llm-save", class: "primary", text: "保存" });

  const badge = el(doc, "span", { class: "llm-endpoint-badge" });
  const caution = el(doc, "p", { class: "llm-caution", text: "外部サービスに送信されます。送信内容と接続先を確認してください。" });
  const policy = el(doc, "select", { "aria-label": "外部送信ポリシー" },
    el(doc, "option", { value: "local_only", text: "推奨・ローカル限定" }),
    el(doc, "option", { value: "confirm_remote", text: "送信前に確認" }),
    el(doc, "option", { value: "allow_remote", text: "常に許可" }),
  );
  const mask = el(doc, "input", { type: "checkbox" });
  const warmup = el(doc, "input", { type: "checkbox" });
  const translateLang = el(doc, "select", { "aria-label": "翻訳先の言語" },
    ...LLM_TRANSLATE_LANGS.map(([code, label]) => el(doc, "option", { value: code, text: label })),
  );
  const profileSelect = el(doc, "select", { "aria-label": "用途別プロファイル" },
    ...LLM_PROFILE_KEYS.map((key) => el(doc, "option", { value: key, text: LLM_PROFILE_LABELS[key] })),
  );
  const embeddingNote = el(doc, "p", { class: "llm-caution",
    text: "単一 GPU で Strata（VRAM 約 15.6 GB）と Embedding モデルを同時に使うと、VRAM が不足する場合があります。" });
  const profileControls = [
    ["model", "モデル", "text"], ["reasoning_effort", "推論レベル", "select"],
    ["max_tokens", "最大トークン数", "number"], ["temperature", "Temperature", "number"],
    ["base_url", "エンドポイント URL", "text"], ["api_key", "API キー", "password"],
    ["timeout_secs", "タイムアウト（秒）", "number"], ["system_prompt", "システムプロンプト", "text"],
  ].map(([key, label, type]) => {
    const control = type === "select"
      ? el(doc, "select", {}, ...["", "none", "low", "medium", "high"].map((v) =>
        el(doc, "option", { value: v, text: v || "共通設定を使用" })))
      : el(doc, "input", { type, step: key === "temperature" ? "any" : undefined, placeholder: "共通設定を使用" });
    control.addEventListener(type === "select" ? "change" : "input", () => {
      control.classList.toggle("invalid", control.validity.badInput
        || !model.setProfileField(profileSelect.value, key, control.value));
    });
    return { key, control, row: el(doc, "label", { class: "llm-profile-field", text: label }, control) };
  });
  const syncProfile = () => {
    for (const { key, control } of profileControls) {
      control.value = cfg().profiles?.[profileSelect.value]?.[key] ?? "";
      control.classList.remove("invalid");
    }
    embeddingNote.hidden = profileSelect.value !== "embedding";
  };
  profileSelect.addEventListener("change", syncProfile);
  const profiles = el(doc, "details", { class: "llm-profiles" },
    el(doc, "summary", { text: "用途別プロファイル設定" }), profileSelect,
    ...profileControls.map(({ row }) => row), embeddingNote,
    el(doc, "button", { type: "button", text: "上書きをクリア", onclick: () => {
      model.clearProfile(profileSelect.value);
      syncProfile();
    } }),
  );
  const syncEndpoint = () => {
    const local = isLoopbackUrl(cfg().base_url);
    badge.textContent = local ? "LOCAL" : "REMOTE";
    badge.dataset.remote = String(!local);
    caution.hidden = local || cfg().remote_policy !== "allow_remote";
  };
  const tracked = [enabledIn, baseUrlIn, apiKeyIn, modelIn, effortSel, tempIn, maxTokIn, timeoutIn, sysPromptIn];
  const syncFromDraft = () => {
    const c = cfg();
    enabledIn.checked = !!c.enabled;
    baseUrlIn.value = c.base_url ?? "";
    apiKeyIn.value = c.api_key ?? "";
    modelIn.value = c.model ?? "";
    effortSel.value = c.reasoning_effort ?? "";
    tempIn.value = c.temperature ?? "";
    maxTokIn.value = c.max_tokens ?? "";
    timeoutIn.value = c.timeout_secs ?? 60;
    sysPromptIn.value = c.system_prompt ?? "";
    policy.value = c.remote_policy ?? "local_only";
    mask.checked = c.mask_sensitive ?? true;
    warmup.checked = c.warmup_on_load ?? false;
    translateLang.value = c.translate_lang ?? "ja";
    syncEndpoint();
    syncProfile();
    tracked.forEach((ctrl) => ctrl.classList.remove("invalid"));
  };
  syncFromDraft();

  const bind = (input, key, read = () => input.value) => {
    const evt = input.type === "checkbox" || input.tagName === "SELECT" ? "change" : "input";
    input.addEventListener(evt, () => {
      input.classList.toggle("invalid", !model.set(key, read()));
    });
  };
  bind(enabledIn, "enabled", () => enabledIn.checked);
  bind(baseUrlIn, "base_url");
  bind(policy, "remote_policy");
  bind(mask, "mask_sensitive", () => mask.checked);
  bind(warmup, "warmup_on_load", () => warmup.checked);
  bind(translateLang, "translate_lang");
  baseUrlIn.addEventListener("input", syncEndpoint);
  policy.addEventListener("change", syncEndpoint);
  bind(apiKeyIn, "api_key");
  bind(modelIn, "model");
  bind(effortSel, "reasoning_effort");
  bind(tempIn, "temperature");
  bind(maxTokIn, "max_tokens");
  bind(timeoutIn, "timeout_secs");
  bind(sysPromptIn, "system_prompt");

  const setBusy = (on) => {
    fetchBtn.disabled = on;
    testBtn.disabled = on;
    saveBtn.disabled = on;
  };
  const showResult = (ok, title, lines = []) => {
    resultBox.className = `llm-test-result ${ok ? "ok" : "err"}`;
    resultBox.replaceChildren(el(doc, "div", { class: "llm-meta", text: title }));
    for (const line of lines) {
      if (line) resultBox.appendChild(el(doc, "div", { class: "llm-reply", text: line }));
    }
  };

  const presetRow = el(doc, "div", { class: "llm-presets" }, el(doc, "span", { class: "llm-preset-label", text: "プリセット:" }));
  for (const p of LLM_PRESETS) {
    presetRow.appendChild(el(doc, "button", {
      type: "button",
      text: p.label,
      onclick: () => { model.applyPreset(p.id); syncFromDraft(); },
    }));
  }

  fetchBtn.addEventListener("click", async () => {
    setBusy(true);
    try {
      const list = await model.fetchModels();
      if (list === null) return;
      modelList.replaceChildren(...list.map((item) => el(doc, "option", { value: item.id })));
      if (list.length === 0) {
        showResult(false, "モデルが見つかりません（0 件）", ["LM Studio 等でモデルをロードしてから再度取得してください。"]);
      } else {
        showResult(true, `モデル一覧を取得しました（${list.length} 件）`, [list.map((x) => x.id).join(", ")]);
      }
    } catch (e) {
      showResult(false, "モデル取得に失敗しました", [String(e)]);
      onError?.(e);
    } finally {
      setBusy(false);
    }
  });

  testBtn.addEventListener("click", async () => {
    setBusy(true);
    showResult(true, "接続テスト実行中…");
    try {
      const prompt = testPromptIn.value;
      const res = await model.testConnection(prompt);
      if (res === null) { resultBox.classList.add("hidden"); return; }
      if (res.ok) {
        const tok = res.usage ? ` / トークン: ${res.usage.total_tokens} (入力 ${res.usage.prompt_tokens}, 出力 ${res.usage.completion_tokens})` : "";
        const cnt = res.models_count != null ? ` / 公開モデル数: ${res.models_count}` : "";
        const meta = `成功 (${res.elapsed_ms} ms) — モデル: ${res.model}${tok}${cnt}`;
        const lines = [res.reply ? `応答: ${res.reply}` : "応答: (空文字)"];
        if (res.reasoning_content) lines.push(`推論: ${res.reasoning_content}`);
        showResult(true, meta, lines);
      } else {
        showResult(false, `失敗 (${res.elapsed_ms} ms)`, [res.error ?? "不明なエラー"]);
      }
    } catch (e) {
      showResult(false, "接続テストに失敗しました", [String(e)]);
      onError?.(e);
    } finally {
      setBusy(false);
    }
  });

  const grid = el(doc, "div", { class: "cfg-grid" },
    el(doc, "div", { class: "cfg-row bool" },
      el(doc, "div", { class: "cfg-text" }, el(doc, "label", { for: "llm-enabled", class: "cfg-label", text: "LLM 接続機能を有効にする" })),
      el(doc, "div", { class: "cfg-control" }, enabledIn)),
    el(doc, "div", { class: "cfg-row" },
      el(doc, "div", { class: "cfg-text" }, el(doc, "label", { for: "llm-base-url", class: "cfg-label", text: "エンドポイント URL" }),
        el(doc, "div", { class: "cfg-meta" }, el(doc, "span", { text: "OpenAI 互換の /v1 ベース URL" }))),
      el(doc, "div", { class: "cfg-control" }, baseUrlIn)),
    el(doc, "div", { class: "cfg-row" },
      el(doc, "div", { class: "cfg-text" }, el(doc, "label", { for: "llm-api-key", class: "cfg-label", text: "API キー" }),
        el(doc, "div", { class: "cfg-meta" }, el(doc, "span", { text: "認証不要なローカル LLM では空欄" }))),
      el(doc, "div", { class: "cfg-control" }, apiKeyIn, toggleKeyBtn)),
    el(doc, "div", { class: "cfg-row" },
      el(doc, "div", { class: "cfg-text" }, el(doc, "label", { for: "llm-model", class: "cfg-label", text: "モデル名" })),
      el(doc, "div", { class: "cfg-control" }, modelIn, modelList, fetchBtn)),
    el(doc, "div", { class: "cfg-row" },
      el(doc, "div", { class: "cfg-text" }, el(doc, "label", { for: "llm-reasoning", class: "cfg-label", text: "reasoning_effort" }),
        el(doc, "div", { class: "cfg-meta" }, el(doc, "span", { text: "思考モード制御（LM Studio / ローカル時は none 推奨）" }))),
      el(doc, "div", { class: "cfg-control" }, effortSel)),
    el(doc, "div", { class: "cfg-row" },
      el(doc, "div", { class: "cfg-text" }, el(doc, "label", { for: "llm-temperature", class: "cfg-label", text: "temperature (0.0〜2.0)" })),
      el(doc, "div", { class: "cfg-control" }, tempIn)),
    el(doc, "div", { class: "cfg-row" },
      el(doc, "div", { class: "cfg-text" }, el(doc, "label", { for: "llm-max-tokens", class: "cfg-label", text: "max_tokens" })),
      el(doc, "div", { class: "cfg-control" }, maxTokIn)),
    el(doc, "div", { class: "cfg-row" },
      el(doc, "div", { class: "cfg-text" }, el(doc, "label", { for: "llm-timeout", class: "cfg-label", text: "タイムアウト（秒）" })),
      el(doc, "div", { class: "cfg-control" }, timeoutIn)),
    el(doc, "div", { class: "cfg-row" },
      el(doc, "div", { class: "cfg-text" }, el(doc, "label", { for: "llm-system-prompt", class: "cfg-label", text: "システムプロンプト" })),
      el(doc, "div", { class: "cfg-control" }, sysPromptIn)),
  );

  const testBox = el(doc, "div", { class: "llm-test-box" },
    el(doc, "div", { class: "row" }, testPromptIn, testBtn),
    resultBox);

  baseUrlIn.parentElement.append(badge);
  m.body.append(presetRow, grid,
    el(doc, "label", { class: "llm-profile-field", text: "外部送信ポリシー" }, policy),
    el(doc, "label", { class: "row" }, mask, "プレイヤー名（主人公の名前）・ユーザーパスを送信前にマスク"),
    el(doc, "label", { class: "llm-profile-field", text: "翻訳・字幕の翻訳先" }, translateLang),
    el(doc, "label", { class: "row" }, warmup, "ゲームを開いたらモデルを先読みする（ローカル接続のみ）"),
    caution, profiles, testBox,
  );
  saveBtn.addEventListener("click", async () => {
    if ([...tracked, ...profileControls.map(({ control }) => control)].some((ctrl) => ctrl.classList.contains("invalid"))) {
      onError?.(new Error("入力値にエラーがあります。赤枠の項目を確認してください。"));
      return;
    }
    setBusy(true);
    try {
      const saved = await model.save();
      m.close();
      onSaved?.(saved);
    } catch (e) {
      onError?.(e);
    } finally {
      setBusy(false);
    }
  });
  m.foot.append(
    el(doc, "button", { type: "button", id: "llm-cancel", text: "キャンセル", onclick: m.close }),
    saveBtn,
  );
  baseUrlIn.focus?.();
  return { model, modal: m };
}
