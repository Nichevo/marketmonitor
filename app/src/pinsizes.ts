// How the pinned panel shares its height between its boxes: what each would like, how far it may
// be squeezed, and which gives way first when the panel is short of space. Kept per PC in
// localStorage.

const KEY = "mm.pinSizes.v1";

export const BOXES = ["charts", "movers", "news"] as const;
export type BoxId = (typeof BOXES)[number];
/** Who gives way when space is short: these boxes first, everyone in proportion, or these last. */
export type Rule = "first" | "even" | "last";
export const RULES: [Rule, string, string][] = [
  ["first", "FIRST", "Shrinks before the others"],
  ["even", "EVENLY", "Shrinks in proportion with the others"],
  ["last", "LAST", "Keeps its size until the others are as small as they go"],
];

export type PinSizes = {
  /** Heights the boxes were dragged to (pixels). Missing = its usual size. */
  size?: Partial<Record<BoxId, number>>;
  rule?: Partial<Record<BoxId, Rule>>;
  /** Boxes shrunk to their title bar (news keeps its own older setting). */
  shut?: BoxId[];
  /** Make the charts shorter to fit, instead of scrolling them. */
  shorter?: boolean;
};

export function loadSizes(): PinSizes {
  try { return JSON.parse(localStorage.getItem(KEY) ?? "{}") ?? {}; } catch { return {}; }
}
export function saveSizes(s: PinSizes) {
  localStorage.setItem(KEY, JSON.stringify(s));
}

export type Want = {
  id: BoxId;
  /** The height it asks for, the least it can be read at, and what would show everything in it. */
  want: number;
  min: number;
  full: number;
  rule: Rule;
};

/** Heights for the open boxes that add up to `total`. Too little room: they shrink by their rule,
 *  none below its least. Room to spare: each in turn grows to show everything, then the first
 *  takes the rest. */
export function share(total: number, boxes: Want[]): Map<BoxId, number> {
  const h = new Map(boxes.map((b) => [b.id, Math.max(b.want, b.min)]));
  const sum = () => [...h.values()].reduce((a, b) => a + b, 0);
  let over = sum() - total;
  for (const rule of ["first", "even", "last"] as Rule[]) {
    if (over <= 0) break;
    const group = boxes.filter((b) => b.rule === rule);
    const room = group.reduce((a, b) => a + h.get(b.id)! - b.min, 0);
    if (room <= 0) continue;
    const take = Math.min(over, room);
    for (const b of group) h.set(b.id, h.get(b.id)! - (take * (h.get(b.id)! - b.min)) / room);
    over -= take;
  }
  // Even the least sizes don't fit: squeeze them all alike.
  if (over > 0.5) {
    const k = Math.max(0, total) / sum();
    for (const b of boxes) h.set(b.id, h.get(b.id)! * k);
  }
  let spare = total - sum();
  for (const b of boxes) {
    if (spare <= 0) break;
    const more = Math.min(spare, Math.max(0, b.full - h.get(b.id)!));
    h.set(b.id, h.get(b.id)! + more);
    spare -= more;
  }
  if (spare > 0 && boxes.length) h.set(boxes[0].id, h.get(boxes[0].id)! + spare);
  return h;
}

/** How many risers and fallers to show in `rows` rows: half each, with room one side can't use
 *  going to the other. */
export function moverRows(rows: number, up: number, down: number): [number, number] {
  const d = Math.min(down, Math.floor(rows / 2));
  const u = Math.min(up, rows - d);
  return [u, Math.min(down, rows - u)];
}
