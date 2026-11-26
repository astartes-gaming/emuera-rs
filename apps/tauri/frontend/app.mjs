// app.mjs — session controller (headless, testable) + DOM wiring (bootDom).
// `invoke` and timers are injectable; nothing here touches Tauri/DOM globals at import time.

import {
  createConsoleState, stateFromSnapshot, applyFrontendEvents, extractPlainLog,
  createLineRenderer, renderCbg, rgbCss, buttonInputText, cbgButtonTooltip,
} from "./renderer.mjs";
import { InputHistory, createMacroController, resolveMacroKey } from "./macros.mjs";
import { showConfigDialog, showDebugDialog, showClipboardDialog, showMacroDialog } from "./dialogs.mjs";
import {
  MAX_DIAGNOSTICS, LEVEL_LABEL, diagnosticsFrom, errorDiagnostic, diagnosticsSummary, diagnosticsText, formatPosition,
  waitChip, resolveAppShortcut, stepZoom, clampZoom, findMatches, relativeTime,
} from "./ui.mjs";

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
    diagnostics: [], // [{ level, message, position, source }] — warnings + errors, newest last
    recent: [], // launcher entries from get_recent_games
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

  function addDiagnostics(added) {
    if (!added.length) return;
    s.diagnostics = [...s.diagnostics, ...added].slice(-MAX_DIAGNOSTICS);
    onNotify({ kind: "diagnostics", added: added.length });
  }

  function fail(e) {
    s.error = String(e?.message ?? e);
    addDiagnostics([errorDiagnostic(s.error)]);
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
      // The snapshot carries the full list: replace (load / reboot start a fresh list).
      s.diagnostics = diagnosticsFrom(snap.warnings, "load").slice(-MAX_DIAGNOSTICS);
      if (snap.error) s.diagnostics.push(errorDiagnostic(snap.error));
      if (s.diagnostics.length) onNotify({ kind: "diagnostics", added: s.diagnostics.length });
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
      const added = diagnosticsFrom(batch.warnings, "runtime");
      // A rejected input's message (e.g. "数値を入力してください") is feedback, not a diagnostic.
      if (batch.error && !batch.rejected) added.push(errorDiagnostic(batch.error));
      addDiagnostics(added);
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

    clearDiagnostics() { s.diagnostics = []; emit("diagnostics"); },

    // ---- launcher
    async loadRecent() {
      try { s.recent = (await invoke("get_recent_games", {})) ?? []; } catch { s.recent = []; }
      emit("recent");
      return s.recent;
    },
    async removeRecent(path) {
      s.recent = (await invoke("remove_recent_game", { path })) ?? [];
      emit("recent");
      return s.recent;
    },
    /** Dropped path → game folder, or null when it is not a game. */
    async resolveDroppedDir(path) { return invoke("resolve_game_dir", { path }); },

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

/** `listen` from the global Tauri API (`app.withGlobalTauri`), or null outside Tauri. */
export function detectListen(g = globalThis) {
  const f = g.__TAURI__?.event?.listen;
  return typeof f === "function" ? f.bind(g.__TAURI__.event) : null;
}

const ZOOM_STORAGE_KEY = "emuera.zoom";

export function bootDom({ window: win = globalThis.window, invoke = detectInvoke(win), listen = detectListen(win), confirmFn } = {}) {
  const doc = win.document;
  const $ = (id) => doc.getElementById(id);
  const confirmUi = confirmFn ?? ((m) => (win.confirm ? win.confirm(m) : true));
  const root = doc.documentElement;
  if (!invoke) {
    $("launcher")?.classList.remove("hidden");
    $("empty-msg") && ($("empty-msg").textContent = "Tauri バックエンドに接続できません (invoke が見つかりません)。");
    return null;
  }

  const viewportBox = $("viewport");
  const stageFrame = $("stage-frame") ?? viewportBox;
  const stage = $("stage");
  const viewport = $("console-viewport");
  const lines = $("lines");
  const input = $("input");
  const status = $("status");
  const countdownEl = $("countdown");
  const tooltipEl = $("tooltip");
  const chipEl = $("wait-chip");
  const launcher = $("launcher");
  const diagPanel = $("diag-panel");
  const diagBadge = $("diag-badge");
  const searchBar = $("searchbar");
  const searchInput = $("search-input");
  const jumpBtn = $("jump-latest");
  const zoomEl = $("zoom-indicator");
  let composing = false;
  let lastLength = 0;
  let renderer = null;
  let lastVersion = -1;
  let tipTimer = null;
  let tipHide = null;
  let tipSource = null; // "button" | "cbg" | null
  let lastMouseClient = { x: 0, y: 0 };
  let statusTimer = null;
  let launcherOverlay = false; // launcher opened from the menu while a game is loaded
  let recentFetched = false;
  let loading = false;
  let menuKey = "";
  let zoom = 1;
  let zoomTimer = null;
  let searchHits = [];
  let searchIdx = -1;

  const macros = createMacroController(invoke);
  const toast = (msg, ms = 6000) => {
    status.textContent = msg;
    win.clearTimeout(statusTimer);
    if (ms > 0) statusTimer = win.setTimeout(() => { status.textContent = ""; }, ms);
  };

  const ctrl = createSessionController({
    invoke,
    onChange: (c, what) => render(what),
    onNotify: (n) => {
      if (n.kind === "error") toast(`エラー: ${n.message}`, 10000);
      else if (n.kind === "quit") toast("ゲームが終了しました", 0);
      else if (n.kind === "diagnostics") { renderDiagnostics(); diagBadge.classList.add("pulse"); win.setTimeout(() => diagBadge.classList.remove("pulse"), 1200); }
    },
  });

  // ---------- coordinates & scrolling (game pixels = CSS px inside the zoomed stage)
  const isBacklog = () => viewport.scrollTop + viewport.clientHeight < viewport.scrollHeight - 2;
  const updateBacklogUi = () => {
    const back = isBacklog();
    viewport.classList.toggle("is-backlog", back);
    jumpBtn.classList.toggle("hidden", !back || !ctrl.state.snapshot?.loaded);
    if (!back) jumpBtn.classList.remove("has-new");
  };
  const snapBottom = () => { viewport.scrollTop = viewport.scrollHeight; updateBacklogUi(); };
  const stageRect = () => stageFrame.getBoundingClientRect();
  const viewportCoords = (e) => {
    const rect = stageRect();
    return {
      x: Math.round((e.clientX - rect.left) / zoom),
      y: Math.round((e.clientY - rect.top) / zoom),
      width: Math.round(rect.width / zoom),
      height: Math.round(rect.height / zoom),
    };
  };
  const sendClientSize = () => {
    if (!ctrl.state.snapshot?.loaded) return;
    const rect = stageRect();
    ctrl.updateHostInput({ client_width: Math.round(rect.width / zoom), client_height: Math.round(rect.height / zoom) });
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

  // ---------- render
  function render(what) {
    const st = ctrl.state;
    const snap = st.snapshot;
    if (what === "recent") { renderLauncher(); return; }
    if (what === "diagnostics") { renderDiagnostics(); return; }
    if (!snap) return;
    const c = st.console;
    doc.body.dataset.loaded = snap.loaded ? "1" : "0";
    syncMenu(snap);
    showLauncher(!snap.loaded || launcherOverlay);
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
      const grew = c.version !== lastVersion && lastVersion !== -1;
      renderer.render(c.lines, ctx);
      lastVersion = c.version;
      renderCbg(doc, $("cbg-bg"), $("cbg-fg"), c.cbg, { ...ctx, clientHeight: viewport.clientHeight });
      if (grew && !wasBottom) jumpBtn.classList.add("has-new");
      if (!searchBar.classList.contains("hidden")) runSearch({ keepIndex: true, scroll: false });
    }
    if (wasBottom) snapBottom();
    else updateBacklogUi();
    renderCountdown();
    renderChip();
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

  function renderChip() {
    const st = ctrl.state;
    const chip = waitChip({ loaded: !!st.snapshot?.loaded, pending: st.pending, busy: st.busy, quit: st.quit, error: st.error });
    chipEl.textContent = chip.text;
    chipEl.dataset.kind = chip.kind;
    chipEl.classList.toggle("hidden", !chip.text);
  }

  function renderCountdown() {
    const cd = ctrl.state.countdown;
    if (cd && cd.displayTime) {
      countdownEl.classList.remove("hidden");
      countdownEl.textContent = `残り ${Math.ceil(cd.remainingMs / 1000)} 秒`;
    } else countdownEl.classList.add("hidden");
  }

  function syncMenu(snap) {
    const visible = snap.use_menu !== false;
    const debug = !!snap.debug_mode;
    const key = `${visible}|${debug}`;
    if (key === menuKey) return;
    menuKey = key;
    invoke("sync_menu", { visible, debug }).catch(() => {});
  }

  // ---------- launcher
  function showLauncher(on) {
    const wasHidden = launcher.classList.contains("hidden");
    launcher.classList.toggle("hidden", !on);
    launcher.classList.toggle("overlay", on && !!ctrl.state.snapshot?.loaded);
    $("launcher-close").classList.toggle("hidden", !ctrl.state.snapshot?.loaded);
    const msg = $("empty-msg");
    const err = ctrl.state.snapshot && !ctrl.state.snapshot.loaded ? ctrl.state.snapshot.error : null;
    msg.textContent = loading ? "読み込み中…" : (err ? `読み込みに失敗しました: ${err}` : "ゲームフォルダを選んでください。");
    msg.classList.toggle("error", !!err && !loading);
    launcher.classList.toggle("busy", loading);
    // Refresh whenever the launcher appears (and once at startup, when it is visible from the start).
    if (on && (wasHidden || !recentFetched)) { recentFetched = true; ctrl.loadRecent(); }
  }

  function renderLauncher() {
    const list = $("recent-list");
    const items = ctrl.state.recent ?? [];
    const now = Math.floor(Date.now() / 1000);
    list.replaceChildren(...items.map((g) => {
      const li = doc.createElement("li");
      li.className = "recent-item" + (g.exists ? "" : " missing");
      const open = doc.createElement("button");
      open.type = "button";
      open.className = "recent-open";
      open.title = g.exists ? `${g.path} を開く` : "フォルダが見つかりません";
      const title = doc.createElement("span"); title.className = "recent-title"; title.textContent = g.title || g.path;
      const path = doc.createElement("span"); path.className = "recent-path"; path.textContent = g.path;
      const when = doc.createElement("span"); when.className = "recent-when"; when.textContent = g.exists ? relativeTime(g.last_played, now) : "見つかりません";
      open.append(title, path, when);
      open.addEventListener("click", () => {
        if (!g.exists) { toast("フォルダが見つかりません。移動または削除された可能性があります。"); return; }
        openGame(String(g.path));
      });
      const del = doc.createElement("button");
      del.type = "button"; del.className = "recent-remove x"; del.textContent = "×";
      del.title = "一覧から削除"; del.setAttribute("aria-label", `${g.title || g.path} を一覧から削除`);
      del.addEventListener("click", (e) => { e.stopPropagation(); guarded(() => ctrl.removeRecent(g.path)); });
      li.append(open, del);
      return li;
    }));
    $("recent-empty").classList.toggle("hidden", items.length > 0);
  }

  // ---------- diagnostics panel
  function renderDiagnostics() {
    const list = ctrl.state.diagnostics;
    const sum = diagnosticsSummary(list);
    diagBadge.classList.toggle("hidden", sum.count === 0);
    diagBadge.dataset.level = sum.worst ?? "";
    diagBadge.textContent = sum.errors > 0 ? `✕ ${sum.errors}${sum.warnings ? `  ⚠ ${sum.warnings}` : ""}` : `⚠ ${sum.count}`;
    diagBadge.title = `警告・エラー ${sum.count} 件（Ctrl+Shift+W）`;
    $("diag-title").textContent = `警告・エラー（${sum.count}）`;
    const ul = $("diag-list");
    ul.replaceChildren(...[...list].reverse().map((d) => {
      const li = doc.createElement("li");
      li.className = `diag-item lvl-${d.level.toLowerCase()}`;
      const lvl = doc.createElement("span"); lvl.className = "diag-lvl"; lvl.textContent = LEVEL_LABEL[d.level] ?? d.level;
      const body = doc.createElement("div"); body.className = "diag-body";
      const where = formatPosition(d.position);
      if (where) { const pos = doc.createElement("code"); pos.className = "diag-pos"; pos.textContent = where; body.appendChild(pos); }
      const msg = doc.createElement("div"); msg.className = "diag-msg"; msg.textContent = d.message;
      body.appendChild(msg);
      li.append(lvl, body);
      return li;
    }));
    ul.classList.toggle("hidden", sum.count === 0);
    $("diag-empty").classList.toggle("hidden", sum.count > 0);
  }
  function toggleDiagnostics(force) {
    const on = force ?? diagPanel.classList.contains("hidden");
    diagPanel.classList.toggle("hidden", !on);
    if (on) { renderDiagnostics(); $("diag-close").focus(); } else focusInput();
  }
  diagBadge.addEventListener("click", () => toggleDiagnostics());
  $("diag-close").addEventListener("click", () => toggleDiagnostics(false));
  $("diag-clear").addEventListener("click", () => ctrl.clearDiagnostics());
  $("diag-copy").addEventListener("click", () => guarded(async () => {
    await win.navigator?.clipboard?.writeText(diagnosticsText(ctrl.state.diagnostics));
    toast("警告・エラーをコピーしました", 3000);
  }));
  diagPanel.addEventListener("keydown", (e) => { if (e.key === "Escape") { e.stopPropagation(); toggleDiagnostics(false); } });

  // ---------- log search (Ctrl+F)
  function clearSearchMarks() {
    for (const el of lines.querySelectorAll(".search-hit")) el.classList.remove("search-hit", "search-current");
    searchHits = [];
  }
  function runSearch({ keepIndex = false, scroll = true } = {}) {
    const prevCurrent = searchHits[searchIdx];
    clearSearchMarks();
    const q = searchInput.value;
    if (!q) { searchIdx = -1; $("search-count").textContent = ""; return; }
    const rows = [...lines.children];
    searchHits = findMatches(rows.map((r) => r.textContent), q).map((i) => rows[i]);
    for (const el of searchHits) el.classList.add("search-hit");
    if (keepIndex && prevCurrent && searchHits.includes(prevCurrent)) searchIdx = searchHits.indexOf(prevCurrent);
    else searchIdx = searchHits.length - 1; // start from the newest match
    focusHit(scroll);
  }
  function focusHit(scroll = true) {
    const n = searchHits.length;
    $("search-count").textContent = n ? `${searchIdx + 1} / ${n}` : "0 件";
    searchBar.classList.toggle("no-hit", !!searchInput.value && n === 0);
    searchHits.forEach((el, i) => el.classList.toggle("search-current", i === searchIdx));
    if (scroll && n) { searchHits[searchIdx].scrollIntoView({ block: "center" }); updateBacklogUi(); }
  }
  function moveHit(dir) {
    if (!searchHits.length) { runSearch(); return; }
    searchIdx = (searchIdx + dir + searchHits.length) % searchHits.length;
    focusHit();
  }
  function openSearch() {
    if (!ctrl.state.snapshot?.loaded) return;
    searchBar.classList.remove("hidden");
    searchInput.focus();
    searchInput.select();
    if (searchInput.value) runSearch({ keepIndex: true });
  }
  function closeSearch() {
    searchBar.classList.add("hidden");
    clearSearchMarks();
    searchIdx = -1;
    focusInput();
  }
  searchInput.addEventListener("input", () => runSearch());
  searchInput.addEventListener("keydown", (e) => {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === "Enter") { e.preventDefault(); moveHit(e.shiftKey ? 1 : -1); }
    else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeSearch(); }
  });
  $("search-prev").addEventListener("click", () => moveHit(-1));
  $("search-next").addEventListener("click", () => moveHit(1));
  $("search-close").addEventListener("click", closeSearch);

  // ---------- zoom (CSS zoom on the stage keeps the game's pixel layout intact)
  function setZoom(z, { announce = true } = {}) {
    const wasBottom = !isBacklog();
    zoom = clampZoom(z);
    stage.style.zoom = String(zoom);
    try { win.localStorage?.setItem(ZOOM_STORAGE_KEY, String(zoom)); } catch { /* storage unavailable */ }
    sendClientSize();
    if (wasBottom) snapBottom(); else updateBacklogUi();
    if (announce) {
      zoomEl.textContent = `${Math.round(zoom * 100)}%`;
      zoomEl.classList.remove("hidden");
      win.clearTimeout(zoomTimer);
      zoomTimer = win.setTimeout(() => zoomEl.classList.add("hidden"), 1200);
    }
  }
  try { setZoom(Number(win.localStorage?.getItem(ZOOM_STORAGE_KEY) ?? 1) || 1, { announce: false }); } catch { setZoom(1, { announce: false }); }

  function focusInput() { if (!isTextSelected()) input.focus(); }
  function isTextSelected() { const sel = win.getSelection?.(); return !!sel && !sel.isCollapsed && viewport.contains(sel.anchorNode); }

  async function guarded(f) { try { return await f(); } catch (e) { toast(`エラー: ${e?.message ?? e}`, 10000); } }

  // ---------- opening games
  async function openGame(path, { confirmed = false } = {}) {
    await guarded(async () => {
      if (!path) {
        path = await invoke("pick_game_dir", {});
        if (!path) return;
      }
      const running = !!ctrl.state.snapshot?.loaded && !ctrl.state.quit;
      if (running && !confirmed && !confirmUi("現在のゲームを終了して開きますか？")) return;
      loading = true;
      showLauncher(true);
      try {
        const snap = await ctrl.loadGame(path);
        if (snap?.loaded) launcherOverlay = false;
      } finally {
        loading = false;
        render("state");
      }
      await macros.refresh();
      focusInput();
    });
  }
  $("open-btn").addEventListener("click", () => openGame());
  $("load-btn").addEventListener("click", () => { const v = $("path-input").value.trim(); if (v) openGame(v); });
  $("path-input").addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.isComposing) $("load-btn").click(); });
  $("launcher-close").addEventListener("click", () => { launcherOverlay = false; render("state"); focusInput(); });
  launcher.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && launcherOverlay) { e.stopPropagation(); launcherOverlay = false; render("state"); focusInput(); }
  });

  async function openDropped(path) {
    const dir = await ctrl.resolveDroppedDir(path);
    if (!dir) { toast("ゲームフォルダではありません（csv と erb フォルダが必要です）"); return; }
    await openGame(String(dir));
  }

  // ---------- actions (native menu ids and shortcuts share these keys)
  const actions = {
    open: () => openGame(),
    launcher: () => { launcherOverlay = true; render("state"); },
    title: () => confirmUi("タイトルへ戻りますか？") && guarded(() => ctrl.gotoTitle()),
    reload: () => confirmUi("ERBを再読込しますか？") && guarded(() => ctrl.reloadErb()),
    reboot: () => confirmUi("ゲームを再起動しますか？") && guarded(() => ctrl.rebootGame()),
    savelog: () => guarded(async () => { const r = await ctrl.outputLog(); toast(`ログを保存しました: ${r?.saved_path ?? ""}`); }),
    cliplog: () => guarded(() => showClipboardDialog({ doc, invoke, onError: (e) => toast(String(e)) })),
    config: () => guarded(() => showConfigDialog({ doc, invoke, onSaved: (snap) => ctrl.applySnapshot(snap), onError: (e) => toast(String(e)) })),
    macro: () => showMacroDialog({ doc, macros, onError: (e) => toast(String(e)) }),
    debug: () => ctrl.state.snapshot?.debug_mode && showDebugDialog({ doc, invoke, onError: (e) => toast(String(e)) }),
    search: () => openSearch(),
    latest: () => snapBottom(),
    warnings: () => toggleDiagnostics(),
    "zoom-in": () => setZoom(stepZoom(zoom, 1)),
    "zoom-out": () => setZoom(stepZoom(zoom, -1)),
    "zoom-reset": () => setZoom(1),
  };
  function runAction(id) {
    const m = /^macro-group-(\d)$/.exec(String(id));
    if (m) { macros.setActiveGroup(Number(m[1])); toast(`マクログループ ${m[1]}`, 3000); return; }
    actions[id]?.();
  }
  jumpBtn.addEventListener("click", () => { snapBottom(); focusInput(); });

  if (listen) {
    listen("menu-action", (e) => runAction(e.payload)).catch(() => {});
    const overlay = $("drop-overlay");
    listen("tauri://drag-enter", () => overlay.classList.remove("hidden")).catch(() => {});
    listen("tauri://drag-leave", () => overlay.classList.add("hidden")).catch(() => {});
    listen("tauri://drag-drop", (e) => {
      overlay.classList.add("hidden");
      const path = e.payload?.paths?.[0];
      if (path) guarded(() => openDropped(path));
    }).catch(() => {});
  }
  invoke("get_ui_env", {}).then((env) => { if (env?.mica) root.dataset.mica = "1"; }).catch(() => {});

  // App shortcuts run in the capture phase so they win over the input box and the game.
  win.addEventListener("keydown", (e) => {
    if (doc.querySelector(".modal-overlay")) return;
    const id = resolveAppShortcut(e, { waitingPrimitive: ctrl.state.pending?.input_type === "PrimitiveMouseKey" });
    if (!id) return;
    e.preventDefault();
    e.stopPropagation();
    runAction(id);
  }, true);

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
      else if (action.type === "group") { macros.setActiveGroup(action.group); toast(`マクログループ ${action.group}`, 3000); }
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
  viewport.addEventListener("scroll", updateBacklogUi);
  viewportBox.addEventListener("contextmenu", (e) => e.preventDefault());
  viewport.addEventListener("mousedown", (e) => {
    const onButton = !!e.target.closest?.(".btn");
    const pos = viewportCoords(e);
    ctrl.updateHostInput({ client_width: pos.width, client_height: pos.height }, { immediate: true });
    const r = ctrl.onConsoleMouseDown({ button: e.button, x: pos.x, y: pos.y }, { isBacklog: isBacklog(), onButton });
    if (r.snapToBottom) snapBottom();
    focusInput();
  });
  viewportBox.addEventListener("wheel", (e) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    e.stopPropagation();
    setZoom(stepZoom(zoom, e.deltaY < 0 ? 1 : -1));
  }, { passive: false, capture: true });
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
    sendClientSize();
    render("state");
  });
  doc.addEventListener("keydown", (e) => {
    // Leave typing in any text field (game input, log search, config) alone.
    if (/^(INPUT|TEXTAREA|SELECT)$/.test(doc.activeElement?.tagName ?? "")) return;
    if (doc.querySelector(".modal-overlay")) return;
    if (ctrl.onPrimitiveKey(e)) { e.preventDefault(); return; }
    if (!e.ctrlKey && !e.metaKey && !e.altKey && e.key.length === 1 && ctrl.state.snapshot?.loaded) input.focus();
  });

  ctrl.init().then(() => macros.refresh().catch(() => {})).then(() => focusInput());
  return { ctrl, macros, actions, runAction };
}

// Auto-boot in a browser/WebView (skipped in Node tests: no `window`).
if (typeof window !== "undefined" && typeof document !== "undefined" && document.getElementById("console-viewport")) {
  bootDom();
}
