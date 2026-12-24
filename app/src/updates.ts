// New versions of MarketMonitor: the box in Settings, and the button in the status bar once there
// is one to install.

import { api, on } from "./api";
import { esc } from "./fmt";
import type { NewVersion, UpdateView } from "./types";

const day = (at: number) => new Date(at * 1000).toLocaleDateString("en-NZ", { day: "numeric", month: "short", year: "numeric" });
const when = (at: number) => new Date(at * 1000).toLocaleString("en-NZ", { weekday: "short", day: "numeric", month: "short", hour: "numeric", minute: "2-digit" });

/** How far the download is, from 0 to 1; null when none is running. */
let coming: number | null = null;
let failed = "";
const words = () => (coming == null ? "" : coming < 1 ? `Fetching it: ${Math.floor(coming * 100)}%` : "Backing up, then closing to install. It opens again by itself.");

function drawButton(b: HTMLButtonElement, v: UpdateView) {
  b.hidden = !v.ready.length;
  if (v.ready.length) b.textContent = `NEW VERSION ${v.ready[0].version}`;
}

/** Keeps the status bar's button up to date. `open` shows the box. */
export async function watchUpdates(b: HTMLButtonElement, open: () => void, status: (m: string) => void) {
  b.onclick = open;
  on<UpdateView>("update", (v) => drawButton(b, v));
  on<number>("update-progress", (x) => {
    coming = x;
    const el = document.querySelector("#up-how");
    if (el) el.textContent = words();
  });
  const v = await api.updates();
  drawButton(b, v);
  if (v.ran.before && Date.now() / 1000 - v.ran.since < 300) status(`This is now version ${v.ran.now}. What is new is at the end of Settings`);
}

const list = (all: NewVersion[]) => `<ul class="up-new">${all.slice(0, 12).map((r) => `<li>${esc(r.what || `Version ${r.version}`)} <span class="muted">${esc(r.version)}, ${day(r.at)}</span></li>`).join("")}</ul>`;

/** Draws the box, and again after each change. */
export async function renderUpdates(el: HTMLElement, status: (m: string) => void) {
  let v: UpdateView;
  try { v = await api.updates(); } catch (e) { el.innerHTML = `<h4>This version</h4><div class="muted">${esc(e)}</div>`; return; }
  const next = v.ready[0];
  el.innerHTML = `<h4>This version</h4>
    <div>MarketMonitor ${esc(v.ran.now)}${v.ran.before ? `, since ${day(v.ran.since)}. Before that ${esc(v.ran.before)}` : ""}.${next ? "" : v.checked ? ` <span class="muted">The newest there is, when last checked: ${when(v.checked)}.</span>` : ""}</div>
    ${failed ? `<div class="bk-note bad">${esc(failed)}${next ? ` <a href="#" data-page>Get it from GitHub instead</a>` : ""}</div>` : ""}
    ${next ? `<div class="bk-note good">Version ${esc(next.version)} is out. ${v.can_install ? `<button class="tool" data-act="install" ${coming == null ? "" : "disabled"}>Update and restart</button>` : `<a href="#" data-page>See it on GitHub</a>`} <span id="up-how">${words()}</span></div>${list(v.ready)}` : v.got.length ? `<div class="muted">New since ${esc(v.ran.before)}:</div>${list(v.got)}` : ""}
    <label><input type="checkbox" data-act="auto" ${v.auto ? "checked" : ""}> Look for new versions a few times a day <button class="tool" data-act="look">Look now</button></label>
    <div class="muted">It asks GitHub which versions there are and sends nothing about you. An update is checked against the published file, your lists and settings are backed up first, and it takes about a minute.</div>`;

  const again = () => (el.isConnected ? renderUpdates(el, status) : Promise.resolve());
  const act = (name: string) => el.querySelector<HTMLElement>(`[data-act="${name}"]`);
  act("look")!.onclick = async () => {
    status("Asking GitHub…");
    failed = "";
    try {
      const now = await api.lookForUpdates();
      const b = document.querySelector<HTMLButtonElement>(".status .newer");
      if (b) drawButton(b, now);
      status(now.ready.length ? `Version ${now.ready[0].version} is out` : "This is the newest version");
    } catch (e) { status(`Could not ask GitHub: ${e}`); }
    await again();
  };
  act("auto")!.onchange = async (e) => {
    const yes = (e.target as HTMLInputElement).checked;
    await api.setSetting("update_check", yes ? "1" : "0").catch((x) => status(String(x)));
    status(yes ? "New versions are looked for" : "New versions are only looked for when you ask");
  };
  const install = act("install");
  if (install) install.onclick = async () => {
    failed = "";
    coming = 0;
    await again();
    try { await api.installUpdate(); } catch (e) { coming = null; failed = String(e); status(failed); await again(); }
  };
  el.querySelectorAll<HTMLElement>("[data-page]").forEach((a) => (a.onclick = (e) => { e.preventDefault(); api.openWeb(next.page).catch((x) => status(String(x))); }));
}
