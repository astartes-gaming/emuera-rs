// app.mjs — session controller (headless, testable) + DOM wiring (bootDom).
// `invoke` and timers are injectable; nothing here touches Tauri/DOM globals at import time.

import {
  createConsoleState, stateFromSnapshot, applyFrontendEvents, extractPlainLog,
  createLineRenderer, renderCbg, rgbCss, buttonInputText, cbgButtonTooltip,
} from "./renderer.mjs";
import { InputHistory, createMacroController, resolveMacroKey } from "./macros.mjs";
import { showConfigDialog, showDebugDialog, showClipboardDialog, showMacroDialog } from "./dialogs.mjs";

export function detectInvoke(g = globalThis) {
  const f = g.__TAURI_INTERNALS__?.invoke ?? g.__TAURI__?.core?.invoke;
  return typeof f === "function" ? f.bind(g.__TAURI_INTERNALS__?.invoke ? g.__TAURI_INTERNALS__ : g.__TAURI__.core) : null;
}

export function defaultTimers(g = globalThis) {
  return {
    setTimeout: (f, ms) => g.setTimeout(f, ms),
    clearTimeout: (id) => g.clearTimeout(id),
    setInterval: (f, ms) => g.setInterval(f, ms),
    clearInterval: (id) => g.clearInterval(id),
    now: () => (g.performance?.now ? g.performance.now() : Date.now()),
  };
}

const WAIT_TEXT_TYPES = new Set(["IntValue", "IntButton", "StrValue", "AnyValue", "EnterKey", "AnyKey"]);

/** C# EmueraConsole.InputMouseKey types (1=mouse, 2=wheel, 3=key). */
export const PRIMITIVE_KIND_MOUSE = 1;
export const PRIMITIVE_KIND_WHEEL = 2;
export const PRIMITIVE_KIND_KEY = 3;
/** DOM mouse button -> WinForms MouseButtons bitmask. */
export const MOUSE_BUTTON_MASK = { 0: 0x100000, 1: 0x400000, 2: 0x200000 };

export function keyModifiersMask(ev) {
  return (ev?.shiftKey ? 0x10000 : 0) | (ev?.ctrlKey ? 0x20000 : 0) | (ev?.altKey ? 0x40000 : 0);
}

export function firstCodePoint(s) {
  const cp = [...String(s)][0];
  return cp ?? "";
}

export function createSessionController({ invoke, timers = defaultTimers(), onChange = () => {}, onNotify = () => {} }) {
  if (typeof invoke !== "function") throw new Error("invoke is required");
  const s = {
    snapshot: null,
    console: createConsoleState(),
    pending: null,
    assetBaseUrl: "http://emuera.localhost",
    assetVersion: 0,
    mesSkip: false,
    cbgHit: -1,
    quit: false,
    busy: false,
    error: null,
    countdown: null, // { requestId, remainingMs, displayTime }
    history: new InputHistory(),
  };
  let continueTimer = null;
  let timeoutTimer = null;
  let countdownTimer = null;
  let timeoutFor = null;
  let animeTimer = null;
  let animeMs = 0;
  let t0 = timers.now();
  let chain = Promise.resolve();
  let hostPatch = null;
  let hostTimer = null;
  let lastHostFlush = -Infinity;
  const keyQueue = [];
  let keyFlushChain = Promise.resolve();

  const emit = (what = "state") => onChange(ctrl, what);
  const maxLog = () => s.snapshot?.max_log ?? 0;
  const exclusive = (fn) => {
    const run = chain.then(fn, fn);
    chain = run.catch(() => {});
    return run;
  };

  function clearContinue() { if (continueTimer != null) { timers.clearTimeout(continueTimer); continueTimer = null; } }
  function clearInputTimers() {
    if (timeoutTimer != null) timers.clearTimeout(timeoutTimer);
    if (countdownTimer != null) timers.clearInterval(countdownTimer);
    timeoutTimer = countdownTimer = null;
    timeoutFor = null;
    s.countdown = null;
  }
  function setAnime(ms) {
    if (animeTimer != null) { timers.clearInterval(animeTimer); animeTimer = null; }
    animeMs = ms > 0 ? ms : 0;
    if (animeMs > 0) animeTimer = timers.setInterval(() => emit("tick"), animeMs);
  }

  function armTimeout() {
    const p = s.pending;
    if (!p || p.timelimit == null || p.timelimit < 0) { clearInputTimers(); return; }
    if (timeoutFor === p.id) return; // same request: keep the running timer
    clearInputTimers();
    timeoutFor = p.id;
    const deadline = timers.now() + p.timelimit;
    s.countdown = { requestId: p.id, remainingMs: p.timelimit, displayTime: !!p.display_time };
    timeoutTimer = timers.setTimeout(() => {
      timeoutTimer = null;
      const id = p.id;
      clearInputTimers();
      ctrl.submitTimeout(id).catch(fail);
    }, p.timelimit);
    if (p.display_time) {
      countdownTimer = timers.setInterval(() => {
        if (s.countdown) { s.countdown.remainingMs = Math.max(0, deadline - timers.now()); emit("countdown"); }
      }, 100);
    }
  }

  function fail(e) {
    s.error = String(e?.message ?? e);
    onNotify({ kind: "error", message: s.error });
    emit();
  }

  function applyAssets(o) {
    if (o?.asset_version != null) s.assetVersion = o.asset_version;
    if (o?.asset_base_url) s.assetBaseUrl = o.asset_base_url;
  }

  function resetForSnapshot() {
    clearContinue();
    clearInputTimers();
  }

  function step(cmd, args) {
    return exclusive(async () => {
      s.busy = true;
      clearContinue();
      try { return ctrl.applyBatch(await invoke(cmd, args)); }
      finally { s.busy = false; emit(); }
    });
  }

  function drainKeyQueue() {
    if (keyQueue.length === 0) return keyFlushChain;
    keyFlushChain = keyFlushChain.then(async () => {
      while (keyQueue.length > 0) {
        const nextKey = keyQueue.shift();
        try {
          await invoke("update_host_input", nextKey);
        } catch {
          // Ignore key delivery error when unloaded
        }
      }
    });
    return keyFlushChain;
  }

  const ctrl = {
    state: s,
    get tickMs() { return Math.max(0, Math.round(timers.now() - t0)); },
    get canInput() { return !!s.pending && !s.busy; },

    applySnapshot(snap) {
      resetForSnapshot();
      s.snapshot = snap;
      s.console = stateFromSnapshot(snap);
      s.pending = snap.pending_input ?? null;
      s.quit = !!snap.quit;
      s.error = snap.error ?? null;
      s.cbgHit = -1;
      applyAssets(snap);
      t0 = timers.now();
      setAnime(snap.anime_timer_ms ?? 0);
      if (snap.warnings?.length) onNotify({ kind: "warnings", warnings: snap.warnings });
      armTimeout();
      if (snap.running && !s.pending) scheduleContinue(0);
      emit();
      return snap;
    },

    /** Apply a StepBatch and schedule continuation. */
    applyBatch(batch) {
      if (!batch) return batch;
      applyAssets(batch);
      if (batch.events?.length) s.console = applyFrontendEvents(s.console, batch.events, maxLog());
      if (batch.anime_timer_ms != null) s.console.animeTimerMs = batch.anime_timer_ms;
      if (s.console.animeTimerMs !== animeMs) setAnime(s.console.animeTimerMs);
      s.pending = batch.pending_input ?? null;
      if (batch.rejected) onNotify({ kind: "rejected" });
      if (batch.error) { s.error = batch.error; onNotify({ kind: "error", message: batch.error }); }
      if (batch.quit) { s.quit = true; clearContinue(); clearInputTimers(); onNotify({ kind: "quit" }); }
      else {
        // M7: rejected input on same TINPUT keeps the running timer alive instead of resetting.
        if (!(batch.rejected && s.pending?.id === timeoutFor)) {
          if (!batch.rejected) clearInputTimers();
          armTimeout();
        }
        if (batch.await_ms != null && batch.await_ms >= 0) scheduleContinue(batch.await_ms);
        else if (batch.step_limit_reached && !s.pending) scheduleContinue(0);
      }
      emit();
      return batch;
    },

    async init() {
      try { return ctrl.applySnapshot(await invoke("get_session_state", {})); } catch (e) { fail(e); return null; }
    },
    async loadGame(gameDir, saveDir, debugMode) {
      const args = { game_dir: gameDir };
      if (saveDir) args.save_dir = saveDir;
      if (debugMode != null) args.debug_mode = !!debugMode;
      return ctrl.applySnapshot(await invoke("load_game", args));
    },
    async pickAndLoad() {
      const dir = await invoke("pick_game_dir", {});
      if (!dir) return null;
      return ctrl.loadGame(dir);
    },
    async gotoTitle() { return ctrl.applySnapshot(await invoke("goto_title", {})); },
    async rebootGame() { return ctrl.applySnapshot(await invoke("reboot_game", {})); },
    async reloadErb() { return ctrl.applySnapshot(await invoke("reload_erb", {})); },
    async minimizeWindow() { return invoke("minimize_window", {}); },
    async outputLog(hideInfo) {
      const args = {};
      if (hideInfo != null) args.hide_info = hideInfo;
      return invoke("output_log", args);
    },

    // ---- stepping (serialised)
    async submitText(text, { mesSkip = false, byMouse = false } = {}) {
      if (!s.pending) return null;
      s.history.push(text);
      const args = { text };
      if (mesSkip || s.mesSkip) args.mes_skip = true;
      if (byMouse) args.by_mouse = true;
      return step("submit_text_input", args);
    },
    async submitPrimitive({ kind, keyOrButton, modifiers, x, y }) {
      if (!s.pending || s.pending.input_type !== "PrimitiveMouseKey") return null;
      const args = { kind, key_or_button: keyOrButton };
      if (modifiers != null) args.modifiers = modifiers;
      if (x != null) args.x = x;
      if (y != null) args.y = y;
      return step("submit_primitive_input", args);
    },
    async submitTimeout(requestId) {
      return step("submit_timeout", { request_id: requestId ?? s.pending?.id });
    },
    async continueRun() { return step("continue_run", {}); },

    // ---- input semantics
    /** Enter key. Ignored while IME composing. Returns promise|null. */
    onEnter(text, { isComposing = false, mesSkip = false } = {}) {
      if (isComposing || !s.pending || s.busy) return null;
      if (s.pending.input_type === "PrimitiveMouseKey") return null;
      return ctrl.submitText(text, { mesSkip });
    },
    /** Text changed in the input box: ONEINPUT(S)/AnyKey auto-submit. NEVER during IME composition. */
    onInputChanged(text, { isComposing = false, lastLength = 0 } = {}) {
      const p = s.pending;
      if (isComposing || !p || s.busy || !text) return null;
      if (p.input_type === "PrimitiveMouseKey") return null;
      if (text.length <= lastLength) return null;
      if (p.input_type === "AnyKey") return ctrl.submitText("");
      if (p.one_input) return ctrl.submitText(firstCodePoint(text.slice(lastLength)));
      return null;
    },
    /** Left-click on a display button (`MainWindow.cs:370-382`). */
    onButtonClick(button, { rightHeld = false } = {}) {
      const p = s.pending;
      if (!p || s.busy || p.input_type === "PrimitiveMouseKey" || !WAIT_TEXT_TYPES.has(p.input_type)) return null;
      let text = buttonInputText(button);
      if (p.one_input && !s.snapshot?.allow_long_input_by_mouse) text = firstCodePoint(text);
      return ctrl.submitText(text, { byMouse: true, mesSkip: rightHeld });
    },
    /**
     * Mouse down on console background (`MainWindow.mainPicBox_MouseDown`).
     * ev: {button:0|1|2, x, y} where (x, y) is viewport top-left.
     */
    onConsoleMouseDown(ev, { isBacklog = false, onButton = false } = {}) {
      const res = { snapToBottom: false, action: "none" };
      if (!s.snapshot?.use_mouse || s.busy) return res;
      const p = s.pending;
      if (p?.input_type === "PrimitiveMouseKey") {
        res.action = "primitive";
        ctrl.submitPrimitive({
          kind: PRIMITIVE_KIND_MOUSE,
          keyOrButton: MOUSE_BUTTON_MASK[ev.button] ?? 0,
          x: ev.x,
          y: ev.y,
        }).catch(fail);
        return res;
      }
      if (isBacklog && (ev.button === 0 || ev.button === 2)) res.snapToBottom = true;
      if (onButton) return res;
      if (p && (p.input_type === "EnterKey" || p.input_type === "AnyKey")) {
        if (isBacklog) return res;
        if (ev.button === 0 || ev.button === 2) {
          res.action = "enter";
          if (ev.button === 2) s.mesSkip = true;
          ctrl.submitText("", { mesSkip: ev.button === 2, byMouse: true }).catch(fail);
        }
        return res;
      }
      if (p && s.cbgHit >= 0 && ev.button === 0 && WAIT_TEXT_TYPES.has(p.input_type)) {
        res.action = "cbg";
        ctrl.submitText(String(s.cbgHit), { byMouse: true }).catch(fail);
      }
      return res;
    },
    /** Mouse wheel while `INPUTMOUSEKEY` is pending. */
    onConsoleWheel(ev) {
      const p = s.pending;
      if (!s.snapshot?.use_mouse || s.busy || p?.input_type !== "PrimitiveMouseKey") return false;
      const delta = ev.deltaY < 0 ? 120 : -120;
      ctrl.submitPrimitive({
        kind: PRIMITIVE_KIND_WHEEL,
        keyOrButton: delta,
        x: ev.x,
        y: ev.y,
      }).catch(fail);
      return true;
    },
    /** keydown while INPUTMOUSEKEY is pending (`kind=3`, `vk`, WinForms modifier bitmask). */
    onPrimitiveKey(ev) {
      if (s.pending?.input_type !== "PrimitiveMouseKey") return false;
      const vk = ev.keyCode ?? ev.vk ?? 0;
      ctrl.submitPrimitive({
        kind: PRIMITIVE_KIND_KEY,
        keyOrButton: vk,
        modifiers: keyModifiersMask(ev),
      }).catch(fail);
      return true;
    },

    // ---- host input: queue key transitions in order (M6), coalesce mouse/size patches
    updateHostInput(patch, { immediate = false } = {}) {
      if (patch && patch.vk !== undefined && patch.key_down !== undefined) {
        const keyPatch = { vk: patch.vk, key_down: patch.key_down };
        if (patch.mes_skip !== undefined) keyPatch.mes_skip = patch.mes_skip;
        keyQueue.push(keyPatch);
        const rest = { ...patch };
        delete rest.vk;
        delete rest.key_down;
        delete rest.mes_skip;
        if (Object.keys(rest).length === 0) return drainKeyQueue();
        drainKeyQueue();
        patch = rest;
      }
      hostPatch = { ...(hostPatch ?? {}), ...patch };
      const flush = async () => {
        hostTimer = null;
        const p = hostPatch; hostPatch = null;
        lastHostFlush = timers.now();
        if (!p) return null;
        try {
          const r = await invoke("update_host_input", p);
          if (r && typeof r.cbg_hit === "number" && r.cbg_hit !== s.cbgHit) { s.cbgHit = r.cbg_hit; emit("cbg_hit"); }
          return r;
        } catch { return null; }
      };
      if (immediate || timers.now() - lastHostFlush >= 50) return flush();
      if (hostTimer == null) hostTimer = timers.setTimeout(flush, 50 - (timers.now() - lastHostFlush));
      return null;
    },

    plainLog() { return extractPlainLog(s.console.lines); },
    dispose() { clearContinue(); clearInputTimers(); setAnime(0); if (hostTimer != null) timers.clearTimeout(hostTimer); },
  };

  function scheduleContinue(ms) {
    clearContinue();
    continueTimer = timers.setTimeout(() => {
      continueTimer = null;
      if (s.quit) return;
      ctrl.continueRun().catch(fail);
    }, ms);
  }

  return ctrl;
}

// ====================================================================== DOM wiring

export function bootDom({ window: win = globalThis.window, invoke = detectInvoke(win), confirmFn } = {}) {
  const doc = win.document;
  const $ = (id) => doc.getElementById(id);
  const confirmUi = confirmFn ?? ((m) => (win.confirm ? win.confirm(m) : true));
  const root = doc.documentElement;
  if (!invoke) {
    $("empty-state")?.classList.remove("hidden");
    $("empty-msg") && ($("empty-msg").textContent = "Tauri バックエンドに接続できません (invoke が見つかりません)。");
    return null;
  }

  const viewportBox = $("viewport");
  const viewport = $("console-viewport");
  const lines = $("lines");
  const input = $("input");
  const status = $("status");
  const countdownEl = $("countdown");
  const tooltipEl = $("tooltip");
  let composing = false;
  let lastLength = 0;
  let renderer = null;
  let lastVersion = -1;
  let tipTimer = null;
  let tipHide = null;
  let tipSource = null; // "button" | "cbg" | null
  let lastMouseClient = { x: 0, y: 0 };

  const macros = createMacroController(invoke);
  const toast = (msg) => { status.textContent = msg; };

  const ctrl = createSessionController({
    invoke,
    onChange: (c, what) => render(what),
    onNotify: (n) => {
      if (n.kind === "error") toast(`エラー: ${n.message}`);
      else if (n.kind === "quit") toast("ゲームが終了しました");
      else if (n.kind === "warnings") toast(`警告 ${n.warnings.length} 件`);
    },
  });

  const isBacklog = () => viewport.scrollTop + viewport.clientHeight < viewport.scrollHeight - 2;
  const updateBacklogClass = () => viewport.classList.toggle("is-backlog", isBacklog());
  const snapBottom = () => { viewport.scrollTop = viewport.scrollHeight; updateBacklogClass(); };
  const viewportCoords = (e) => {
    const rect = viewportBox.getBoundingClientRect();
    return {
      x: Math.round(e.clientX - rect.left),
      y: Math.round(e.clientY - rect.top),
      width: Math.round(rect.width),
      height: Math.round(rect.height),
    };
  };

  function applyTheme(snap) {
    if (!snap) return;
    const set = (k, v) => root.style.setProperty(k, v);
    set("--fore", rgbCss(snap.fore_color, "#c0c0c0"));
    set("--back", rgbCss(ctrl.state.console.bgColor ?? snap.bg_color, "#000"));
    set("--focus", rgbCss(snap.focus_color, "#ff0"));
    set("--log", rgbCss(snap.log_color, rgbCss(snap.fore_color, "#c0c0c0")));
    set("--window-x", `${snap.window_x ?? 760}px`);
    if (snap.font_name) {
      const safeFont = String(snap.font_name).replace(/["\\]/g, "");
      if (safeFont) set("--font-family", `"${safeFont}", "MS Gothic", "Meiryo", monospace`);
    }
    set("--font-size", `${snap.font_size ?? 18}px`);
    set("--line-height", `${snap.line_height ?? 19}px`);
  }

  function showTooltip(text, clientX, clientY, on, source = "button") {
    win.clearTimeout(tipTimer); win.clearTimeout(tipHide);
    if (!on || !text) {
      if (tipSource === source || !on) {
        tipSource = null;
        tooltipEl.classList.add("hidden");
      }
      return;
    }
    tipSource = source;
    const tip = ctrl.state.console.tooltip;
    const duration = tip.duration_ms > 0 ? tip.duration_ms : 5000;
    tipTimer = win.setTimeout(() => {
      tooltipEl.textContent = text;
      tooltipEl.style.left = `${clientX + 12}px`;
      tooltipEl.style.top = `${clientY + 18}px`;
      tooltipEl.classList.remove("hidden");
      tipHide = win.setTimeout(() => { tipSource = null; tooltipEl.classList.add("hidden"); }, duration);
    }, tip.delay_ms ?? 500);
  }

  function render(what) {
    const st = ctrl.state;
    const snap = st.snapshot;
    if (!snap) return;
    const c = st.console;
    $("empty-state").classList.toggle("hidden", !!snap.loaded);
    $("menubar").classList.toggle("hidden", snap.use_menu === false);
    $("menu-debug").classList.toggle("hidden", !snap.debug_mode);
    doc.title = c.title || snap.title || "Emuera";
    applyTheme(snap);
    if (what === "countdown") { renderCountdown(); return; }
    const tip = c.tooltip;
    root.style.setProperty("--tip-fore", rgbCss(tip.fore_color));
    root.style.setProperty("--tip-back", rgbCss(tip.back_color));
    const ctx = {
      doc, assetBaseUrl: st.assetBaseUrl, assetVersion: st.assetVersion,
      tickMs: c.animeTimerMs > 0 ? ctrl.tickMs : 0,
      lineHeight: snap.line_height, focusColor: rgbCss(snap.focus_color, "#ff0"),
      cbgHit: st.cbgHit,
      onButtonClick: (b, e) => {
        if (e.button === 0) {
          e.stopPropagation();
          ctrl.onButtonClick(b, { rightHeld: ((e.buttons ?? 0) & 2) !== 0 })?.catch(() => {});
          focusInput();
        }
      },
      onTooltip: (text, e, on) => showTooltip(text, e.clientX, e.clientY, on, "button"),
    };
    if (!renderer) renderer = createLineRenderer(lines, ctx);
    if (what === "cbg_hit") {
      renderCbg(doc, $("cbg-bg"), $("cbg-fg"), c.cbg, { ...ctx, clientHeight: viewport.clientHeight });
      if (tipSource !== "button") {
        const cbgTip = cbgButtonTooltip(c.cbg, st.cbgHit);
        showTooltip(cbgTip, lastMouseClient.x, lastMouseClient.y, !!cbgTip, "cbg");
      }
      return;
    }
    if (what === "tick") {
      renderer.updateTicks(ctx);
      renderCbg(doc, $("cbg-bg"), $("cbg-fg"), c.cbg, { ...ctx, clientHeight: viewport.clientHeight });
      return;
    }
    const wasBottom = !isBacklog();
    if (c.version !== lastVersion || what === "state") {
      renderer.render(c.lines, ctx);
      lastVersion = c.version;
      renderCbg(doc, $("cbg-bg"), $("cbg-fg"), c.cbg, { ...ctx, clientHeight: viewport.clientHeight });
    }
    if (wasBottom) snapBottom();
    else updateBacklogClass();
    renderCountdown();
    const p = st.pending;
    input.disabled = false;
    input.placeholder = p ? placeholderFor(p) : (st.quit ? "終了" : "実行中…");
    doc.body.dataset.wait = p?.input_type ?? "none";
    if (!p) { lastLength = 0; }
  }

  function placeholderFor(p) {
    const t = { EnterKey: "Enter で続行", AnyKey: "任意のキー", IntValue: "数値を入力", IntButton: "数値を入力", StrValue: "文字列を入力", AnyValue: "入力", PrimitiveMouseKey: "マウス/キー入力待ち", Void: "" }[p.input_type] ?? "";
    return p.one_input ? `${t} (1文字)` : t;
  }

  function renderCountdown() {
    const cd = ctrl.state.countdown;
    if (cd && cd.displayTime) {
      countdownEl.classList.remove("hidden");
      countdownEl.textContent = `残り ${Math.ceil(cd.remainingMs / 1000)} 秒`;
    } else countdownEl.classList.add("hidden");
  }

  function focusInput() { if (!isTextSelected()) input.focus(); }
  function isTextSelected() { const sel = win.getSelection?.(); return !!sel && !sel.isCollapsed && viewport.contains(sel.anchorNode); }

  async function guarded(f) { try { return await f(); } catch (e) { toast(`エラー: ${e?.message ?? e}`); } }

  // ---------- startup states / menu
  async function openGame(path) {
    await guarded(async () => { path ? await ctrl.loadGame(path) : await ctrl.pickAndLoad(); await macros.refresh(); });
  }
  $("open-btn").addEventListener("click", () => openGame());
  $("load-btn").addEventListener("click", () => { const v = $("path-input").value.trim(); if (v) openGame(v); });
  $("path-input").addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.isComposing) $("load-btn").click(); });

  const actions = {
    open: () => openGame(),
    title: () => confirmUi("タイトルへ戻りますか？") && guarded(() => ctrl.gotoTitle()),
    reload: () => confirmUi("ERBを再読込しますか？") && guarded(() => ctrl.reloadErb()),
    reboot: () => confirmUi("ゲームを再起動しますか？") && guarded(() => ctrl.rebootGame()),
    savelog: () => guarded(async () => { const r = await ctrl.outputLog(); toast(`ログを保存しました: ${r?.saved_path ?? ""}`); }),
    cliplog: () => guarded(() => showClipboardDialog({ doc, invoke, onError: (e) => toast(String(e)) })),
    config: () => guarded(() => showConfigDialog({ doc, invoke, onSaved: (snap) => ctrl.applySnapshot(snap), onError: (e) => toast(String(e)) })),
    macro: () => showMacroDialog({ doc, macros, onError: (e) => toast(String(e)) }),
    debug: () => showDebugDialog({ doc, invoke, onError: (e) => toast(String(e)) }),
  };
  doc.querySelectorAll("[data-action]").forEach((b) => b.addEventListener("click", (e) => { e.preventDefault(); actions[b.dataset.action]?.(); doc.activeElement?.blur?.(); }));
  const groupMenu = $("macro-group-menu");
  if (groupMenu) {
    for (let g = 0; g < 10; g++) {
      const b = doc.createElement("button");
      b.type = "button"; b.textContent = `マクログループ ${g}`;
      b.addEventListener("click", () => { macros.setActiveGroup(g); toast(`マクログループ ${g}`); });
      groupMenu.appendChild(b);
    }
    for (let f = 1; f <= 12; f++) {
      const b = doc.createElement("button");
      b.type = "button"; b.textContent = `F${f}`;
      b.addEventListener("click", () => { input.value = macros.getMacro(f - 1); input.focus(); });
      groupMenu.appendChild(b);
    }
  }

  // ---------- input bar
  input.addEventListener("compositionstart", () => { composing = true; });
  input.addEventListener("compositionend", () => {
    composing = false;
    afterInput();
  });
  function afterInput() {
    const p = ctrl.onInputChanged(input.value, { isComposing: composing, lastLength });
    if (p) { input.value = ""; lastLength = 0; p.catch(() => {}); } else lastLength = Math.min(lastLength, input.value.length);
  }
  input.addEventListener("input", (e) => {
    if (e.isComposing || composing) return;
    afterInput();
  });
  input.addEventListener("keydown", (e) => {
    if (ctrl.onPrimitiveKey(e)) { e.preventDefault(); return; }
    if (e.isComposing || composing || e.keyCode === 229) return; // IME guard
    const selEmpty = input.selectionStart === input.selectionEnd;
    // H3: resolve synchronously and preventDefault before any async invoke.
    const action = resolveMacroKey(e, {
      waitingPrimitive: ctrl.state.pending?.input_type === "PrimitiveMouseKey",
      useKeyMacro: ctrl.state.snapshot?.use_key_macro !== false,
      inputText: input.value, selectionEmpty: selEmpty,
      activeGroup: macros.activeGroup, macros: macros.macros,
    });
    if (action) {
      e.preventDefault();
      if (action.type === "fill") { input.value = action.text; input.setSelectionRange(input.value.length, input.value.length); }
      else if (action.type === "save") { macros.setMacro(action.fkey, action.text).catch((err) => toast(String(err))); }
      else if (action.type === "group") { macros.setActiveGroup(action.group); toast(`マクログループ ${action.group}`); }
      else if (action.type === "clipboard") actions.cliplog();
      else if (action.type === "minimize") ctrl.minimizeWindow().catch(() => {});
      return;
    }
    if (isBacklog() && !["PageUp", "PageDown"].includes(e.key)) snapBottom();
    if (e.key === "PageUp" || e.key === "PageDown") { e.preventDefault(); viewport.scrollBy(0, (e.key === "PageUp" ? -1 : 1) * 10 * (ctrl.state.snapshot?.line_height ?? 19)); return; }
    if (e.key === "Enter") {
      e.preventDefault();
      const p = ctrl.onEnter(input.value, { isComposing: false });
      if (p) { input.value = ""; lastLength = 0; p.catch(() => {}); }
    } else if (e.key === "Escape") {
      e.preventDefault();
      ctrl.state.mesSkip = true;
      const p = ctrl.onEnter(input.value, { isComposing: false, mesSkip: true });
      if (p) { input.value = ""; p.catch(() => {}); }
    } else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      e.preventDefault();
      const r = ctrl.state.history.movePrev(e.key === "ArrowUp" ? -1 : 1);
      if (r) { input.value = r.text; if (r.selectAll) input.select(); }
    }
  });
  input.addEventListener("keyup", () => ctrl.state.mesSkip && (ctrl.state.mesSkip = false));

  // ---------- console mouse & wheel
  viewport.addEventListener("scroll", updateBacklogClass);
  viewportBox.addEventListener("contextmenu", (e) => e.preventDefault());
  viewport.addEventListener("mousedown", (e) => {
    const onButton = !!e.target.closest?.(".btn");
    const pos = viewportCoords(e);
    ctrl.updateHostInput({ client_width: pos.width, client_height: pos.height }, { immediate: true });
    const r = ctrl.onConsoleMouseDown({ button: e.button, x: pos.x, y: pos.y }, { isBacklog: isBacklog(), onButton });
    if (r.snapToBottom) snapBottom();
    focusInput();
  });
  viewport.addEventListener("wheel", (e) => {
    const pos = viewportCoords(e);
    if (ctrl.onConsoleWheel({ deltaY: e.deltaY, x: pos.x, y: pos.y })) e.preventDefault();
  }, { passive: false });
  viewport.addEventListener("mouseup", (e) => { if (e.button === 2) ctrl.state.mesSkip = false; });
  viewportBox.addEventListener("mousemove", (e) => {
    if (!ctrl.state.snapshot?.loaded) return;
    lastMouseClient = { x: e.clientX, y: e.clientY };
    const pos = viewportCoords(e);
    ctrl.updateHostInput({ mouse_x: pos.x, mouse_y: pos.y, client_width: pos.width, client_height: pos.height });
  });
  win.addEventListener("focus", () => ctrl.updateHostInput({ is_active: true }, { immediate: true }));
  win.addEventListener("blur", () => ctrl.updateHostInput({ is_active: false }, { immediate: true }));
  win.addEventListener("keydown", (e) => ctrl.updateHostInput({ vk: e.keyCode, key_down: true, mes_skip: !!ctrl.state.mesSkip }));
  win.addEventListener("keyup", (e) => ctrl.updateHostInput({ vk: e.keyCode, key_down: false }));
  win.addEventListener("resize", () => {
    if (ctrl.state.snapshot?.loaded) {
      const rect = viewportBox.getBoundingClientRect();
      ctrl.updateHostInput({ client_width: Math.round(rect.width), client_height: Math.round(rect.height) });
    }
    render("state");
  });
  doc.addEventListener("keydown", (e) => {
    if (doc.activeElement === input || doc.querySelector(".modal-overlay")) return;
    if (ctrl.onPrimitiveKey(e)) { e.preventDefault(); return; }
    if (!e.ctrlKey && !e.metaKey && !e.altKey && e.key.length === 1) input.focus();
  });

  ctrl.init().then(() => macros.refresh().catch(() => {})).then(() => input.focus());
  return { ctrl, macros, actions };
}

// Auto-boot in a browser/WebView (skipped in Node tests: no `window`).
if (typeof window !== "undefined" && typeof document !== "undefined" && document.getElementById("console-viewport")) {
  bootDom();
}
