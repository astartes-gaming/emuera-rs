import test from "node:test";
import assert from "node:assert/strict";
import {
  createConsoleState,
  applyFrontendEvents,
  stateFromSnapshot,
  bgImageLayers,
  partKind,
  partPlainText,
  renderBgImages,
  renderHtmlIsland,
  buildLineElement,
  createLineRenderer,
} from "./renderer.mjs";

// ---------------------------------------------------------------------------
// Minimal fake DOM sufficient for every code path triggered by these tests.
// ---------------------------------------------------------------------------

function makeStyle() {
  const style = {};
  style.setProperty = (k, v) => {
    style[k] = String(v);
  };
  return style;
}

function makeElement(tagName) {
  const el = {
    tagName: tagName.toUpperCase(),
    className: "",
    style: makeStyle(),
    dataset: {},
    children: [],
    hidden: false,
    textContent: "",
    src: "",
    alt: "",
    draggable: true,
    appendChild(child) {
      this.children.push(child);
      return child;
    },
    append(...nodes) {
      for (const n of nodes) this.children.push(n);
    },
    replaceChildren(...nodes) {
      this.children = [...nodes];
    },
    removeChild(child) {
      const i = this.children.indexOf(child);
      if (i >= 0) this.children.splice(i, 1);
      return child;
    },
    get lastChild() {
      return this.children[this.children.length - 1] ?? null;
    },
    addEventListener() {},
    setAttribute(k, v) {
      this[k] = v;
    },
    querySelectorAll() {
      return [];
    },
  };
  return el;
}

function makeDoc() {
  return {
    createElement(tagName) {
      return makeElement(tagName);
    },
  };
}

// ---------------------------------------------------------------------------
// 1. createConsoleState defaults
// ---------------------------------------------------------------------------

test("createConsoleState has empty textBox/textBoxVersion/bgImages/htmlIsland", () => {
  const s = createConsoleState();
  assert.equal(s.textBox, "");
  assert.equal(s.textBoxVersion, 0);
  assert.deepEqual(s.bgImages, []);
  assert.deepEqual(s.htmlIsland, []);
});

// ---------------------------------------------------------------------------
// 2. SetTextBox events increment textBoxVersion and do not mutate input
// ---------------------------------------------------------------------------

test("applyFrontendEvents SetTextBox updates textBox and version without mutating input", () => {
  const state = createConsoleState();
  const frozenLines = state.lines;
  const next = applyFrontendEvents(
    state,
    [{ SetTextBox: "abc" }, { SetTextBox: "x" }],
    100,
  );
  assert.equal(next.textBox, "x");
  assert.equal(next.textBoxVersion, 2);

  // input untouched
  assert.equal(state.textBox, "");
  assert.equal(state.textBoxVersion, 0);
  assert.equal(state.lines, frozenLines);
});

// ---------------------------------------------------------------------------
// 3. UpdateBgImages / UpdateHtmlIsland replace with copies (not same array)
// ---------------------------------------------------------------------------

test("UpdateBgImages and UpdateHtmlIsland replace state fields with copies", () => {
  const state = createConsoleState();
  const bgSrc = [{ sprite_name: "a", depth: 1 }];
  const htmlSrc = [{ buttons: [] }];

  const next = applyFrontendEvents(
    state,
    [
      { UpdateBgImages: bgSrc },
      { UpdateHtmlIsland: htmlSrc },
    ],
    0,
  );

  assert.deepEqual(next.bgImages, bgSrc);
  assert.notEqual(next.bgImages, bgSrc); // copy, not same reference
  assert.deepEqual(next.htmlIsland, htmlSrc);
  assert.notEqual(next.htmlIsland, htmlSrc);

  // input state untouched
  assert.deepEqual(state.bgImages, []);
  assert.deepEqual(state.htmlIsland, []);
});

// ---------------------------------------------------------------------------
// 4. stateFromSnapshot copies bg_images / html_island (defaults to [])
// ---------------------------------------------------------------------------

test("stateFromSnapshot copies bg_images/html_island and defaults to [] when absent", () => {
  const bg = [{ sprite_name: "x", depth: 0 }];
  const html = [{ buttons: [] }];
  const snapshot = {
    lines: [],
    title: "",
    bg_color: null,
    anime_timer_ms: 0,
    bg_images: bg,
    html_island: html,
  };

  const s = stateFromSnapshot(snapshot);
  assert.deepEqual(s.bgImages, bg);
  assert.notEqual(s.bgImages, bg); // copy
  assert.deepEqual(s.htmlIsland, html);
  assert.notEqual(s.htmlIsland, html);

  // absent fields default to []
  const empty = stateFromSnapshot({});
  assert.deepEqual(empty.bgImages, []);
  assert.deepEqual(empty.htmlIsland, []);
});

// ---------------------------------------------------------------------------
// 5. bgImageLayers sorts by depth descending, stable for equal depths, no mutation
// ---------------------------------------------------------------------------

test("bgImageLayers sorts by depth descending, stable, does not mutate input", () => {
  const a = { id: "a", depth: 1 };
  const b = { id: "b", depth: 3 };
  const c = { id: "c", depth: 1 };
  const d = { id: "d", depth: 0 };
  const input = [a, b, c, d];
  const originalOrder = [...input];

  const out = bgImageLayers(input);

  // descending by depth; equal depths preserve original order (a before c)
  assert.deepEqual(out.map((l) => l.id), ["b", "a", "c", "d"]);

  // input not mutated
  assert.equal(input.length, originalOrder.length);
  for (let i = 0; i < input.length; i++) {
    assert.equal(input[i], originalOrder[i]);
  }
});

// ---------------------------------------------------------------------------
// 6. partKind / partPlainText for Div joins children lines' plain text with "\n"
// ---------------------------------------------------------------------------

function makeTextPart(text) {
  return { Text: { text, style: {} } };
}

function makeDisplayLine(parts) {
  // Shape expected by linePlainText: { buttons: [{ parts: [...] }] }
  return {
    buttons: [{ parts, is_button: false }],
    is_logical_line: true,
    align: "Left",
  };
}

test("partKind detects Div and partPlainText joins child lines with newline", () => {
  const divPart = {
    Div: {
      children: [
        makeDisplayLine([makeTextPart("hello")]),
        makeDisplayLine([makeTextPart("world")]),
      ],
    },
  };

  assert.equal(partKind(divPart), "Div");
  assert.equal(partPlainText(divPart), "hello\nworld");
});

// ---------------------------------------------------------------------------
// 7. renderBgImages / renderHtmlIsland / Div part in buildLineElement
// ---------------------------------------------------------------------------

test("renderBgImages creates imgs in depth-descending order with clamped opacity and sprite src", () => {
  const doc = makeDoc();
  const container = makeElement("div");
  const layers = [
    { sprite_name: "low", depth: -1, opacity: -1 },
    { sprite_name: "high", depth: 3, opacity: 3 },
    { sprite_name: "mid", depth: 0, opacity: 0.5 },
  ];
  const ctx = { assetBaseUrl: "http://assets", tickMs: 0, assetVersion: 0 };

  renderBgImages(doc, container, layers, ctx);

  // sorted descending by depth: high(3), mid(0), low(-1)
  assert.equal(container.children.length, 3);
  const imgs = container.children;
  assert.ok(imgs.every((el) => el.tagName === "IMG"));

  // src contains sprite name
  assert.match(imgs[0].src, /high/);
  assert.match(imgs[1].src, /mid/);
  assert.match(imgs[2].src, /low/);

  // opacity clamped: 3 -> "1", -1 -> "0"
  assert.equal(imgs[0].style.opacity, "1");
  assert.equal(imgs[2].style.opacity, "0");
});

test("renderHtmlIsland sets hidden true for empty and false otherwise", () => {
  const doc = makeDoc();
  const container = makeElement("div");
  const ctx = { doc, assetBaseUrl: "", assetVersion: 0, tickMs: 0 };

  renderHtmlIsland(doc, container, [], ctx);
  assert.equal(container.hidden, true);

  const line = makeDisplayLine([makeTextPart("hi")]);
  renderHtmlIsland(doc, container, [line], ctx);
  assert.equal(container.hidden, false);
});

test("buildLineElement renders a Div part with em-div class, absolute position, width, and computed marginTop", () => {
  const doc = makeDoc();
  const ctx = {
    doc,
    assetBaseUrl: "",
    assetVersion: 0,
    tickMs: 0,
    fontSize: 20,
  };

  const divPart = {
    Div: {
      display: "Absolute",
      width: 200,
      box_model: {
        margin: { top: { num: 50, is_px: false } },
      },
      children: [],
    },
  };

  const line = makeDisplayLine([divPart]);
  const row = buildLineElement(line, ctx);

  // Find the em-div element within the produced tree.
  function findDiv(el) {
    if (el.className === "em-div") return el;
    for (const child of el.children ?? []) {
      const found = findDiv(child);
      if (found) return found;
    }
    return null;
  }

  const divEl = findDiv(row);
  assert.ok(divEl, "expected an em-div element to be produced");
  assert.equal(divEl.className, "em-div");
  assert.equal(divEl.style.position, "absolute");
  assert.equal(divEl.style.width, "200px");

  // EE: margin は外枠 (width×height) の内側。枠線・背景を持つ内箱が margin 分だけ内側に置かれる。
  // MixedNum {num:50,is_px:false} with fontSize 20 -> (50*20)/100 = 10 -> "10px"
  const box = divEl.children[0];
  assert.equal(box.className, "em-div-box");
  assert.equal(box.style.top, "10px");
  assert.equal(box.style.boxSizing, "border-box");
});

test("relative Div takes no inline width: zero-size anchor at the current position (EE SetWidth is empty)", () => {
  const doc = makeDoc();
  const ctx = { doc, assetBaseUrl: "", assetVersion: 0, tickMs: 0, fontSize: 16 };
  const mk = (xpos) => ({ Div: { display: "Relative", xpos, ypos: 5, width: 300, height: 100, box_model: {}, children: [] } });
  const row = buildLineElement(makeDisplayLine([mk(14), mk(369)]), ctx);
  const anchors = [];
  (function walk(el) {
    if (el.className === "em-div-anchor") anchors.push(el);
    for (const c of el.children ?? []) walk(c);
  })(row);
  assert.equal(anchors.length, 2);
  for (const a of anchors) {
    assert.equal(a.style.width, "0");
    assert.equal(a.style.position, "relative");
    const div = a.children[0];
    assert.equal(div.className, "em-div");
    assert.equal(div.style.position, "absolute");
  }
  assert.equal(anchors[0].children[0].style.left, "14px");
  assert.equal(anchors[1].children[0].style.left, "369px");
});

test("createLineRenderer keeps existing rows when maxLog trims lines from the front", () => {
  // 履歴上限到達後: 先頭行が捨てられても、残りの行の DOM を外して付け直さないこと
  // (以前は先頭不一致で全行を remove/append しており、上限到達後に毎回 O(全行) になっていた)。
  const doc = makeDoc();
  let removed = 0;
  let appended = 0;
  const container = {
    children: [],
    get firstChild() { return this.children[0]; },
    get lastChild() { return this.children[this.children.length - 1]; },
    appendChild(c) { appended++; this.children.push(c); return c; },
    removeChild(c) { removed++; const i = this.children.indexOf(c); if (i >= 0) this.children.splice(i, 1); return c; },
    replaceChildren() { this.children = []; },
  };
  const ctx = { doc, assetBaseUrl: "", assetVersion: 0, tickMs: 0, lineHeight: 19, focusColor: "#ff0" };
  const r = createLineRenderer(container, ctx);
  let state = createConsoleState();
  const lines = (n, from) => Array.from({ length: n }, (_, i) => makeDisplayLine([makeTextPart(`L${from + i}`)]));
  state = applyFrontendEvents(state, [{ PrintLines: lines(10, 0) }], 10);
  r.render(state.lines, ctx);
  const kept = container.children.slice(3);
  removed = 0;
  appended = 0;
  state = applyFrontendEvents(state, [{ PrintLines: lines(3, 10) }], 10);
  r.render(state.lines, ctx);
  assert.equal(container.children.length, 10);
  assert.equal(removed, 3, "only the 3 trimmed rows are removed");
  assert.equal(appended, 3, "only the 3 new rows are appended");
  assert.deepEqual(container.children.slice(0, 7), kept);
});

test("createLineRenderer.updateTicks refreshes only sprites in rows inside the viewport", () => {
  // アニメタイマーのたびに履歴全体の画像を取り直すと、画像要求で入力処理が詰まる。
  const mkRow = (top) => {
    const img = { dataset: { sprite: `S${top}` }, src: "old" };
    return {
      img,
      getBoundingClientRect: () => ({ top, bottom: top + 20 }),
      querySelectorAll: () => [img],
    };
  };
  const rows = [-200, -60, -10, 50, 90, 130].map(mkRow);
  const container = { children: rows, querySelectorAll: () => rows.map((r) => r.img), replaceChildren() {} };
  const r = createLineRenderer(container, { assetBaseUrl: "http://x", assetVersion: 1 });
  r.updateTicks({ tickMs: 300, viewportRect: () => ({ top: 0, bottom: 100 }) });
  assert.deepEqual(rows.map((row) => row.img.src !== "old"), [false, false, true, true, true, false]);
  assert.equal(rows[3].img.src, "http://x/sprite/S50?t=300&v=1");
  // 表示領域が分からない場合 (テスト環境など) は従来どおり全部。
  r.updateTicks({ tickMs: 400 });
  assert.ok(rows.every((row) => row.img.src.includes("t=400")));
});
