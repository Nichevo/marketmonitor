// The workspace layout: drag the edges between blocks to resize them, shrink a block to its
// title bar, or double-click a title to have one block fill the workspace (Esc puts it back).
// Drag a block's title bar, or use the BLOCKS menu, to put it somewhere else: the left or right
// column, the middle (above or under the chart), or the bottom row (side by side).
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
  /** Where each block sits, in order. Missing = the standard places. */
  places?: Places;
  /** Widths of blocks in the bottom row, by id (all but the first open one, which takes the rest). */
  across?: Record<string, number>;
  /** The bottom row runs under the side columns too. */
  wide?: boolean;
};

/** Left column, middle (with the chart studio), bottom row, right column. */
export type Area = "w" | "g" | "b" | "r";
type Places = Record<Area, string[]>;
export const AREAS: [Area, string][] = [["w", "Left"], ["g", "Middle"], ["b", "Bottom"], ["r", "Right"]];
const AREA_NAME: Record<Area, string> = { w: "left column", g: "middle", b: "bottom row", r: "right column" };
const STUDIO = "p-studio";

// The standard places. A new workspace block must be listed here as well as drawn.
const STANDARD: Places = {
  w: ["p-watch", "p-movers", "p-cong"],
  g: [STUDIO, "p-g2"],
  b: ["p-read", "p-news", "p-fcast"],
  r: ["p-markets", "p-macro", "p-regime"],
};

/** Every block exactly once: the saved places, with anything missing from them in its standard
 *  place. The chart studio always stays in the middle. */
function placesOf(l: Layout): Places {
  const out: Places = { w: [], g: [], b: [], r: [] };
  const known = new Set(Object.values(STANDARD).flat()), seen = new Set<string>();
  const add = (a: Area, id: string) => { if (known.has(id) && !seen.has(id)) { seen.add(id); out[a].push(id); } };
  for (const [a] of AREAS) for (const id of l.places?.[a] ?? []) if (id !== STUDIO || a === "g") add(a, id);
  for (const [a] of AREAS) for (const id of STANDARD[a]) add(a, id);
  return out;
}

// A block can be dragged down to about its code badge; the middle keeps room for the chart.
const MIN_W = 40, MIN_MID = 200, MIN_H = 60, HEAD = 24, SHRUNK_W = 160;

function load(): Layout {
  try { return JSON.parse(localStorage.getItem(KEY) ?? "{}") ?? {}; } catch { return {}; }
}
function save(l: Layout) {
  localStorage.setItem(KEY, JSON.stringify(l));
}
let setBlock: (id: string, on: boolean) => void = () => undefined;
let moveTo: (id: string, area: Area, before: string | null) => void = () => undefined;
let setWide: (on: boolean) => void = () => undefined;
let standard: () => void = () => undefined;

export type Block = { id: string; code: string; title: string; on: boolean };

/** The workspace blocks by area, in order, and whether each is on (G2 only while it is drawn). */
export function blocks(): { area: Area; name: string; blocks: Block[] }[] {
  const l = load(), hidden = new Set(l.hidden ?? []), places = placesOf(l);
  return AREAS.map(([area, name]) => ({
    area, name,
    blocks: places[area].flatMap((id) => {
      const p = document.querySelector<HTMLElement>(`.work #${id}`);
      return p ? [{ id, code: p.querySelector(":scope > header .code")?.textContent ?? "", title: titleOf(p), on: id === STUDIO || !hidden.has(id) }] : [];
    }),
  }));
}

const titleOf = (p: HTMLElement) => [...p.querySelectorAll(":scope > header .title")].map((t) => t.textContent).join(" / ");

/** Puts a block at the end of an area. */
export function placeBlock(id: string, area: Area) {
  moveTo(id, area, null);
}

/** Moves a block one place earlier or later within its area. */
export function nudgeBlock(id: string, by: -1 | 1) {
  const a = blocks().find((x) => x.blocks.some((b) => b.id === id));
  if (!a) return;
  const ids = a.blocks.map((b) => b.id), i = ids.indexOf(id);
  if (i + by < 0 || i + by >= ids.length) return;
  moveTo(id, a.area, by < 0 ? ids[i - 1] : ids[i + 2] ?? null);
}

export function isWide(): boolean {
  return !!load().wide;
}
export function setBottomWide(on: boolean) {
  setWide(on);
}

/** Puts every block back in its standard place, keeping which are on. */
export function standardPlaces() {
  standard();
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
  const areaEl: Record<Area, HTMLElement> = { w: left, g: mid, b: bottom, r: right };
  const visible = (c: HTMLElement) => [...c.querySelectorAll<HTMLElement>(":scope > .pane")].filter((p) => p.id === STUDIO || !l.hidden?.includes(p.id));
  const isShrunk = (p: HTMLElement) => p.classList.contains("shrunk");

  // A bottom-row block's width once dragged; undefined shares the room evenly (beside one other
  // block, news starts at its usual width).
  const acrossOf = (id: string, open: number) => l.across?.[id] ?? (id === "p-news" ? l.news ?? (open === 2 ? 440 : undefined) : undefined);

  const apply = () => {
    const W = work.clientWidth, H = work.clientHeight;
    // Blocks turned off take no room; a column or the bottom row with none left goes too.
    const hidden = new Set(l.hidden ?? []);
    work.querySelectorAll<HTMLElement>(".pane[id]").forEach((p) => (p.style.display = p.id !== STUDIO && hidden.has(p.id) ? "none" : ""));
    const leftOff = !visible(left).length, rightOff = !visible(right).length, bottomOff = !visible(bottom).length;
    left.style.display = leftOff ? "none" : "";
    right.style.display = rightOff ? "none" : "";
    bottom.style.display = bottomOff ? "none" : "";
    // Keep everything on screen if the window got smaller.
    const lw = leftOff ? 0 : clamp(l.left ?? 330, MIN_W, Math.max(MIN_W, W - MIN_MID - MIN_W));
    const rw = rightOff ? 0 : clamp(l.right ?? 340, MIN_W, Math.max(MIN_W, W - MIN_MID - lw));
    const row = visible(bottom), open = row.filter((p) => !isShrunk(p));
    const bottomShrunk = !open.length;
    bottom.classList.toggle("all-shrunk", bottomShrunk);
    const bh = bottomShrunk ? HEAD : clamp(l.bottom ?? 260, MIN_H, Math.max(MIN_H, H - 200));
    work.style.gridTemplateColumns = `${lw}px minmax(0, 1fr) ${rw}px`;
    work.style.gridTemplateRows = `minmax(0, 1fr) ${bottomOff ? 0 : bh}px`;
    work.style.gridTemplateAreas = l.wide ? '"w g r" "b b b"' : '"w g r" "w b r"';
    // Bottom row: the first open block takes the width the others leave.
    row.forEach((p) => {
      const w = acrossOf(p.id, open.length);
      p.style.flex = isShrunk(p) && !bottomShrunk ? `0 0 ${SHRUNK_W}px` : bottomShrunk || p === open[0] || !w ? "1 1 0" : `0 1 ${Math.max(MIN_W, w)}px`;
    });
    const max = work.querySelector<HTMLElement>(".pane.max");
    if (max) {
      const r = work.getBoundingClientRect();
      Object.assign(max.style, { top: `${r.top + 4}px`, left: `${r.left + 4}px`, width: `${r.width - 8}px`, height: `${r.height - 8}px` });
    }
    for (const col of [left, right, mid]) {
      // Every block but the last keeps the height it was dragged to; the last takes the rest.
      const ps = visible(col);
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

  // Moving: drag a title bar; a bar shows where the block will land.
  let justDragged = false;
  const dragToMove = (p: HTMLElement, head: HTMLElement) => {
    head.classList.add("movable");
    head.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || p.classList.contains("max") || (e.target as HTMLElement).closest("button, input, select")) return;
      justDragged = false;
      const x0 = e.clientX, y0 = e.clientY;
      let drag: ReturnType<typeof startDrag> | null = null;
      const move = (m: PointerEvent) => {
        if (!drag && Math.hypot(m.clientX - x0, m.clientY - y0) < 6) return;
        if (!drag) { drag = startDrag(p); head.setPointerCapture(e.pointerId); }
        drag.to(m.clientX, m.clientY);
      };
      const end = (drop: boolean) => {
        window.removeEventListener("pointermove", move);
        window.removeEventListener("pointerup", up);
        window.removeEventListener("pointercancel", cancel);
        window.removeEventListener("keydown", esc, true);
        if (!drag) return;
        // The click that follows a drag must not open a shrunk block.
        justDragged = true;
        setTimeout(() => (justDragged = false), 0);
        drag.end(drop);
      };
      const up = () => end(true), cancel = () => end(false);
      const esc = (k: KeyboardEvent) => { if (k.key === "Escape" && drag) { k.stopPropagation(); end(false); } };
      window.addEventListener("pointermove", move);
      window.addEventListener("pointerup", up);
      window.addEventListener("pointercancel", cancel);
      window.addEventListener("keydown", esc, true);
    });
  };
  const startDrag = (p: HTMLElement) => {
    const W = work.getBoundingClientRect();
    const box = (cls: string) => document.body.appendChild(Object.assign(document.createElement("div"), { className: cls }));
    const put = (el: HTMLElement, x: number, y: number, w: number, h: number) => Object.assign(el.style, { left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${h}px` });
    const label = box("mv-label"), bar = box("mv-bar");
    p.classList.add("moving");
    document.body.classList.add("mv-on");
    // Where each area is. An empty one gets a strip along its edge of the workspace.
    const EDGE = 48, m = mid.getBoundingClientRect();
    const strips: HTMLElement[] = [];
    const zones = AREAS.map(([a]) => {
      const el = areaEl[a], empty = !visible(el).length;
      const r = !empty ? el.getBoundingClientRect()
        : a === "w" ? new DOMRect(W.left, W.top, EDGE, W.height)
        : a === "r" ? new DOMRect(W.right - EDGE, W.top, EDGE, W.height)
        : new DOMRect(m.left, m.bottom - EDGE, m.width, EDGE);
      if (empty) { const s = box("mv-strip"); put(s, r.left, r.top, r.width, r.height); strips.push(s); }
      return { a, r, empty };
    }).sort((x, y) => Number(y.empty) - Number(x.empty));
    let target: { a: Area; before: string | null } | null = null;
    const aim = (x: number, y: number) => {
      const z = zones.find(({ r }) => x >= r.left && x <= r.right && y >= r.top && y <= r.bottom);
      target = null;
      bar.style.display = "none";
      label.textContent = `${titleOf(p)}: let go to leave it where it is`;
      if (!z) return;
      const across = z.a === "b", all = visible(areaEl[z.a]), rest = all.filter((q) => q !== p);
      const next = rest.find((q) => { const r = q.getBoundingClientRect(); return across ? x < r.left + r.width / 2 : y < r.top + r.height / 2; });
      const i = all.indexOf(p);
      if (i >= 0 && all[i + 1] === next) return; // already there
      target = { a: z.a, before: next?.id ?? null };
      const last = rest[rest.length - 1];
      label.textContent = `${titleOf(p)} → ${AREA_NAME[z.a]}${next ? `, ${across ? "left of" : "above"} ${titleOf(next)}` : last ? `, ${across ? "right of" : "under"} ${titleOf(last)}` : ""}`;
      bar.style.display = "";
      if (!rest.length) return put(bar, z.r.left, z.r.top, z.r.width, z.r.height);
      const q = (next ?? last).getBoundingClientRect();
      if (across) put(bar, (next ? q.left : q.right) - 3, z.r.top, 6, z.r.height);
      else put(bar, z.r.left, (next ? q.top : q.bottom) - 3, z.r.width, 6);
    };
    return {
      to(x: number, y: number) {
        aim(x, y);
        label.style.left = `${Math.max(4, Math.min(x + 12, innerWidth - label.offsetWidth - 4))}px`;
        label.style.top = `${Math.min(y + 14, innerHeight - 28)}px`;
      },
      end(drop: boolean) {
        [label, bar, ...strips].forEach((x) => x.remove());
        p.classList.remove("moving");
        document.body.classList.remove("mv-on");
        if (drop && target) moveTo(p.id, target.a, target.before);
      },
    };
  };

  work.querySelectorAll<HTMLElement>(".pane").forEach((p) => {
    const head = p.querySelector<HTMLElement>(":scope > header");
    if (!head || !p.id) return;
    const canShrink = p.id !== STUDIO;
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
      if (justDragged) return;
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
    head.title = head.title || `${canShrink ? "Drag to move this block; double-click" : "Double-click"} to fill the workspace; Esc to put it back`;
    if (canShrink) dragToMove(p, head);
  });

  // Drag edges. `opens` are the shrunk blocks a drag on this edge opens first.
  const handle = (cls: string, parent: HTMLElement, opens: () => HTMLElement[], start: () => (dx: number, dy: number) => void) => {
    const h = document.createElement("div");
    h.className = `rz ${cls}`;
    h.title = "Drag to resize";
    parent.appendChild(h);
    h.onpointerdown = (e) => {
      e.preventDefault();
      const opened = opens().filter(isShrunk);
      opened.forEach(unshrink);
      if (opened.length) apply();
      h.setPointerCapture(e.pointerId);
      const x0 = e.clientX, y0 = e.clientY, onMove = start();
      h.classList.add("on");
      h.onpointermove = (m) => { onMove(m.clientX - x0, m.clientY - y0); apply(); };
      h.onpointerup = () => { h.onpointermove = null; h.classList.remove("on"); save(l); };
    };
  };
  handle("rz-v rz-right-of", left, () => [], () => { const w = left.offsetWidth; return (dx) => (l.left = w + dx); });
  handle("rz-v rz-left-of", right, () => [], () => { const w = right.offsetWidth; return (dx) => (l.right = w - dx); });
  handle("rz-h rz-top-of", bottom, () => (visible(bottom).every(isShrunk) ? visible(bottom) : []), () => { const h = bottom.offsetHeight; return (_, dy) => (l.bottom = h - dy); });

  // Puts the blocks in their places and the drag edges between them.
  const arrange = () => {
    const places = placesOf(l);
    for (const [a] of AREAS) {
      for (const id of places[a]) {
        const p = work.querySelector<HTMLElement>(`#${id}`);
        if (p) areaEl[a].appendChild(p);
      }
    }
    work.querySelectorAll(".pane > .rz").forEach((h) => h.remove());
    for (const col of [left, right, mid]) {
      for (const p of visible(col).slice(0, -1)) {
        handle("rz-h rz-bottom-of", p, () => [p], () => { const h = p.offsetHeight; return (_, dy) => (l.split = { ...l.split, [p.id]: h + dy }); });
      }
    }
    const row = visible(bottom);
    row.slice(1).forEach((p, i) => {
      const before = row[i];
      handle("rz-v rz-left-of", p, () => [before, p], () => {
        const open = row.filter((q) => !isShrunk(q)), w = p.offsetWidth, bw = before.offsetWidth, first = before === open[0];
        // Hold the others where they are, so only the two blocks beside the edge change.
        l.across = { ...l.across, ...Object.fromEntries(open.slice(1).map((q) => [q.id, q.offsetWidth])) };
        return (dx) => {
          const d = clamp(dx, MIN_W - bw, w - MIN_W);
          l.across = { ...l.across, [p.id]: w - d, ...(first ? {} : { [before.id]: bw + d }) };
        };
      });
    });
    apply();
  };
  moveTo = (id, area, before) => {
    if (id === STUDIO && area !== "g") return;
    const places = placesOf(l);
    const from = AREAS.find(([a]) => places[a].includes(id))?.[0];
    places[from!] = places[from!].filter((x) => x !== id);
    const i = before ? places[area].indexOf(before) : -1;
    places[area].splice(i < 0 ? places[area].length : i, 0, id);
    l.places = places;
    const drop = (ids: string[]) => { l.split = Object.fromEntries(Object.entries(l.split ?? {}).filter(([k]) => !ids.includes(k))); };
    if (from !== area) {
      drop([id]);
      if (l.across) delete l.across[id];
    }
    arrange();
    // If sizes set earlier leave too little room to read, share the area out again.
    if (from !== area && area === "b" && visible(bottom).some((q) => q.offsetWidth < 160 && !isShrunk(q))) { delete l.across; delete l.news; apply(); }
    const p = work.querySelector<HTMLElement>(`#${id}`);
    if (from !== area && area !== "b" && p && p.offsetHeight && p.offsetHeight < 110 && !isShrunk(p)) { drop(places[area]); apply(); }
    save(l);
  };
  setWide = (on) => { l.wide = on; save(l); apply(); };
  standard = () => { delete l.places; delete l.wide; delete l.across; delete l.news; save(l); arrange(); };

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
    arrange();
  };
  arrange();
  // Reload the layout if another window reset it.
  window.addEventListener("storage", (e) => { if (e.key === KEY) { l = load(); arrange(); } });
}
