// The workspace layout: drag the edges between blocks to resize them, shrink a block to its
// title bar, or double-click a title to have one block fill the workspace (Esc puts it back).
// Kept per PC in localStorage; Settings has Reset layout.

const KEY = "mm.layout.v1";

type Layout = {
  /** Left column, right column and news widths, bottom row height (pixels). */
  left?: number;
  right?: number;
  news?: number;
  bottom?: number;
  /** Height of the first block in a stacked column, by its id. */
  split?: Record<string, number>;
  /** Blocks shrunk to their title bar. */
  shrunk?: string[];
  /** Blocks turned off entirely (BLOCKS menu). */
  hidden?: string[];
};

// A block can be dragged down to about its code badge; the middle keeps room for the chart.
const MIN_W = 40, MIN_MID = 200, MIN_H = 60, HEAD = 24;

function load(): Layout {
  try { return JSON.parse(localStorage.getItem(KEY) ?? "{}") ?? {}; } catch { return {}; }
}
function save(l: Layout) {
  localStorage.setItem(KEY, JSON.stringify(l));
}
let setBlock: (id: string, on: boolean) => void = () => undefined;

/** The workspace blocks that can be turned off, and whether each is on. */
export function blocks(): { id: string; code: string; title: string; on: boolean }[] {
  const hidden = new Set(load().hidden ?? []);
  return [...document.querySelectorAll<HTMLElement>(".work .pane[id]")]
    .filter((p) => p.id !== "p-studio" && p.id !== "p-g2")
    .map((p) => ({ id: p.id, code: p.querySelector(":scope > header .code")?.textContent ?? "", title: [...p.querySelectorAll(":scope > header .title")].map((t) => t.textContent).join(" / "), on: !hidden.has(p.id) }));
}

/** Turns a workspace block on or off (kept per PC). */
export function showBlock(id: string, on: boolean) {
  setBlock(id, on);
}

export function resetLayout() {
  localStorage.removeItem(KEY);
}

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

/** Applies the saved layout to the workspace and adds the drag edges and shrink buttons. */
export function setupLayout(work: HTMLElement) {
  let l = load();
  const left = work.querySelector<HTMLElement>('[style*="grid-area:w"]')!;
  const right = work.querySelector<HTMLElement>('[style*="grid-area:r"]')!;
  // The middle: the chart studio, and G2 under it when shown.
  const mid = work.querySelector<HTMLElement>('[style*="grid-area:g"]')!;
  const bottom = work.querySelector<HTMLElement>(".bottom")!;
  const news = bottom.querySelector<HTMLElement>("#p-news")!;

  const apply = () => {
    const W = work.clientWidth, H = work.clientHeight;
    // Blocks turned off take no room; a column or the bottom row with none left goes too.
    const hidden = new Set(l.hidden ?? []);
    work.querySelectorAll<HTMLElement>(".pane[id]").forEach((p) => (p.style.display = p.id !== "p-studio" && hidden.has(p.id) ? "none" : ""));
    const allOff = (c: HTMLElement) => [...c.querySelectorAll<HTMLElement>(":scope > .pane")].every((p) => hidden.has(p.id));
    const leftOff = allOff(left), rightOff = allOff(right), bottomOff = allOff(bottom);
    left.style.display = leftOff ? "none" : "";
    right.style.display = rightOff ? "none" : "";
    bottom.style.display = bottomOff ? "none" : "";
    // Keep everything on screen if the window got smaller.
    const lw = clamp(l.left ?? 330, MIN_W, Math.max(MIN_W, W - MIN_MID - MIN_W));
    const rw = clamp(l.right ?? 340, MIN_W, Math.max(MIN_W, W - MIN_MID - lw));
    const bottomShrunk = [...bottom.querySelectorAll<HTMLElement>(".pane")].every((p) => p.classList.contains("shrunk") || hidden.has(p.id));
    const bh = bottomShrunk ? HEAD : clamp(l.bottom ?? 260, MIN_H, Math.max(MIN_H, H - 200));
    work.style.gridTemplateColumns = `${leftOff ? 0 : lw}px minmax(0, 1fr) ${rightOff ? 0 : rw}px`;
    work.style.gridTemplateRows = `minmax(0, 1fr) ${bottomOff ? 0 : bh}px`;
    const nw = clamp(l.news ?? 440, MIN_W, Math.max(MIN_W, work.clientWidth - lw - rw - MIN_W));
    const read = bottom.querySelector<HTMLElement>("#p-read");
    bottom.style.gridTemplateColumns = hidden.has("p-news") || hidden.has("p-read") ? "minmax(0, 1fr)" : news.classList.contains("shrunk") ? `minmax(0, 1fr) 160px` : read?.classList.contains("shrunk") ? `160px minmax(0, 1fr)` : `minmax(0, 1fr) ${nw}px`;
    const max = work.querySelector<HTMLElement>(".pane.max");
    if (max) {
      const r = work.getBoundingClientRect();
      Object.assign(max.style, { top: `${r.top + 4}px`, left: `${r.left + 4}px`, width: `${r.width - 8}px`, height: `${r.height - 8}px` });
    }
    for (const col of [left, right, mid]) {
      // Every block but the last keeps the height it was dragged to; the last takes the rest.
      const ps = [...col.querySelectorAll<HTMLElement>(":scope > .pane")].filter((p) => !hidden.has(p.id));
      ps.forEach((p, i) => {
        const h = l.split?.[p.id];
        const later = ps.slice(i + 1).some((q) => !q.classList.contains("shrunk"));
        const room = col.clientHeight - MIN_H * (ps.length - 1 - i);
        p.style.flex = p.classList.contains("shrunk") ? "0 0 auto" : h && later ? `0 0 ${clamp(h, MIN_H, Math.max(MIN_H, room))}px` : p.classList.contains("grow") ? "2 1 0" : "1 1 0";
      });
    }
  };

  // Shrink buttons and double-click to fill.
  const unmax = () => {
    work.querySelectorAll<HTMLElement>(".pane.max").forEach((x) => { x.classList.remove("max"); Object.assign(x.style, { top: "", left: "", width: "", height: "" }); });
    work.classList.remove("has-max");
  };
  // Opens a shrunk block back to its normal size.
  const unshrink = (p: HTMLElement) => {
    if (!p.classList.contains("shrunk")) return;
    p.classList.remove("shrunk");
    const b = p.querySelector<HTMLButtonElement>(":scope > header .pane-btns .pane-min");
    if (b) b.textContent = "▁";
    l.shrunk = (l.shrunk ?? []).filter((x) => x !== p.id);
    save(l);
  };
  work.querySelectorAll<HTMLElement>(".pane").forEach((p) => {
    const head = p.querySelector<HTMLElement>(":scope > header");
    if (!head || !p.id) return;
    const canShrink = p.id !== "p-studio";
    if (canShrink && l.shrunk?.includes(p.id)) p.classList.add("shrunk");
    // The shrink and close buttons sit in a group that stays in view however narrow the block is.
    const btns = document.createElement("span");
    btns.className = "pane-btns";
    const b = document.createElement("button");
    b.className = "pane-min";
    b.title = "Shrink to the title bar (click again to bring back)";
    b.textContent = p.classList.contains("shrunk") ? "▢" : "▁";
    b.onclick = (e) => {
      e.stopPropagation();
      p.classList.toggle("shrunk");
      b.textContent = p.classList.contains("shrunk") ? "▢" : "▁";
      const set = new Set(l.shrunk ?? []);
      if (p.classList.contains("shrunk")) set.add(p.id); else set.delete(p.id);
      l.shrunk = [...set];
      save(l);
      apply();
    };
    if (canShrink) btns.appendChild(b);
    if (canShrink && p.id !== "p-g2") {
      const x = document.createElement("button");
      x.className = "pane-min";
      x.title = "Turn this block off (BLOCKS on the chart studio brings it back)";
      x.textContent = "✕";
      x.onclick = (e) => { e.stopPropagation(); setBlock(p.id, false); };
      btns.appendChild(x);
    }
    if (btns.childElementCount) head.appendChild(btns);
    // A click on a shrunk block's title bar opens it again.
    head.addEventListener("click", (e) => {
      if (!p.classList.contains("shrunk") || (e.target as HTMLElement).closest("button, input, select")) return;
      unshrink(p);
      apply();
    });
    head.ondblclick = (e) => {
      if ((e.target as HTMLElement).closest("button, input, select")) return;
      const on = !p.classList.contains("max");
      unmax();
      if (on) {
        p.classList.add("max");
        work.classList.add("has-max");
      }
      apply();
    };
    head.title = head.title || "Double-click to fill the workspace; Esc to put it back";
  });

  // Drag edges.
  const handle = (cls: string, parent: HTMLElement, onMove: (dx: number, dy: number, start: Layout) => void) => {
    const h = document.createElement("div");
    h.className = `rz ${cls}`;
    h.title = "Drag to resize";
    parent.appendChild(h);
    h.onpointerdown = (e) => {
      e.preventDefault();
      // Dragging the edge of a shrunk block opens it (in the bottom row, both blocks share the edge).
      const pair = [...bottom.querySelectorAll<HTMLElement>(":scope > .pane")];
      const targets = parent === news ? pair : parent === bottom ? (pair.every((p) => p.classList.contains("shrunk")) ? pair : []) : parent.classList.contains("pane") ? [parent] : [];
      const opened = targets.filter((p) => p.classList.contains("shrunk"));
      opened.forEach(unshrink);
      if (opened.length) apply();
      h.setPointerCapture(e.pointerId);
      const x0 = e.clientX, y0 = e.clientY, start: Layout = JSON.parse(JSON.stringify({ ...l, left: l.left ?? left.offsetWidth, right: l.right ?? right.offsetWidth, bottom: l.bottom ?? bottom.offsetHeight, news: l.news ?? news.offsetWidth }));
      h.classList.add("on");
      h.onpointermove = (m) => { onMove(m.clientX - x0, m.clientY - y0, start); apply(); };
      h.onpointerup = () => { h.onpointermove = null; h.classList.remove("on"); save(l); };
    };
  };
  handle("rz-v rz-right-of", left, (dx, _, s) => (l.left = s.left! + dx));
  handle("rz-v rz-left-of", right, (dx, _, s) => (l.right = s.right! - dx));
  handle("rz-h rz-top-of", bottom, (_, dy, s) => (l.bottom = s.bottom! - dy));
  handle("rz-v rz-left-of", news, (dx, _, s) => (l.news = s.news! - dx));
  for (const a of [left, right, mid].flatMap((col) => [...col.querySelectorAll<HTMLElement>(":scope > .pane")].slice(0, -1))) {
    handle("rz-h rz-bottom-of", a, (_, dy) => {
      const h0 = a.dataset.h0 ? Number(a.dataset.h0) : a.offsetHeight;
      a.dataset.h0 = String(h0);
      l.split = { ...(l.split ?? {}), [a.id]: h0 + dy };
    });
    a.addEventListener("pointerup", () => delete a.dataset.h0, true);
    document.addEventListener("pointerup", () => delete a.dataset.h0);
  }

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && work.isConnected) unmax();
  });
  new ResizeObserver(() => apply()).observe(work);
  setBlock = (id, on) => {
    const set = new Set(l.hidden ?? []);
    if (on) set.delete(id); else set.add(id);
    l.hidden = [...set];
    // A block turned back on always opens at its normal size.
    const p = on ? work.querySelector<HTMLElement>(`#${id}`) : null;
    if (p) unshrink(p);
    save(l);
    apply();
  };
  apply();
  // Reload the layout if another window reset it.
  window.addEventListener("storage", (e) => { if (e.key === KEY) { l = load(); apply(); } });
}
