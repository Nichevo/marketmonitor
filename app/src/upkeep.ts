// Sources and log (SOURCES): which outside sources work and what went wrong with the others, what
// each background job is doing, and the log. And the light for it in the status bar.

import { api } from "./api";
import { esc } from "./fmt";
import type { JobRow, Light, SourceRow, UpkeepView } from "./types";

let problemsOnly = false;

const span = (s: number) => (s < 60 ? `${Math.max(1, Math.round(s))} s` : s < 5400 ? `${Math.round(s / 60)} min` : s < 172_800 ? `${Math.round(s / 3600)} h` : `${Math.round(s / 86_400)} days`);
const agoWords = (t: number | null, now: number) => (t == null ? "" : now - t < 5 ? "now" : `${span(now - t)} ago`);
const clock = (at: string) => { const d = new Date(at); return `${d.toDateString() === new Date().toDateString() ? "" : `${d.toLocaleDateString("en-NZ", { day: "numeric", month: "short" })} `}${d.toLocaleTimeString("en-NZ", { hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false })}`; };

/** What to say of a source: a colour and a word. A program on this PC may just be switched off. */
const sourceState = (s: SourceRow): [string, string] => (s.state === "ok" ? ["good", "works"] : s.state === "new" ? ["", "not asked yet"] : s.local ? ["off", "not running"] : ["bad", "failing"]);

function sourceRow(s: SourceRow, now: number): string {
  const [c, word] = sourceState(s), bad = s.state === "failing";
  const note = bad ? `${s.seen.why ?? ""}${s.seen.since ? `, for ${span(now - s.seen.since)}` : ""}` : "";
  // One that works: the last thing that went wrong is a tooltip, so that it doesn't look like news.
  const past = !bad && s.seen.last_fail ? `Last failure ${agoWords(s.seen.last_fail, now)}: ${s.seen.why ?? ""}` : "";
  return `<tr><td><span class="uk-dot ${c}"></span></td><td class="uk-name">${esc(s.name)}</td><td title="${esc(past)}">${word}</td><td class="num">${agoWords(s.seen.last_ok, now) || "never"}</td><td class="uk-what">${note ? `<span class="${s.local ? "muted" : "down"}">${esc(note)}</span>` : `<span class="muted">${esc(s.what)}</span>`}</td></tr>`;
}

function jobRow(j: JobRow, now: number): string {
  const crashed = j.last_crash != null && now - j.last_crash < 3600;
  const doing = j.working_since != null ? `working, ${span(now - j.working_since)}` : j.next != null ? (j.next - now > 3 ? `next in ${span(j.next - now)}` : "about to start") : "not started";
  return `<tr><td><span class="uk-dot ${crashed ? "bad" : j.working_since != null ? "good" : ""}"></span></td><td class="uk-what">${esc(j.what)}</td><td>${doing}</td><td class="num">${agoWords(j.last_done, now)}</td><td class="num ${j.crashes ? "down" : "muted"}"${j.last_crash ? ` title="Last one ${agoWords(j.last_crash, now)}"` : ""}>${j.crashes || ""}</td></tr>`;
}

const when = (at: string) => new Date(at).toLocaleString("en-NZ", { weekday: "short", day: "numeric", month: "short", hour: "numeric", minute: "2-digit" });

function summary(v: UpkeepView): string {
  const bad = v.sources.filter((s) => s.state === "failing" && !s.local), off = v.sources.filter((s) => s.state === "failing" && s.local), asked = v.sources.filter((s) => s.state !== "new" && !s.local);
  return [
    bad.length ? `${bad.length} of ${asked.length} outside sources failing: ${bad.map((s) => s.name).join(", ")}` : asked.length ? "Every outside source asked so far works" : "No source has been asked yet",
    ...(off.length ? [`${off.map((s) => s.name).join(" and ")} ${off.length > 1 ? "are" : "is"} not running on this PC`] : []),
    `${v.bytes >= 1e9 ? `${(v.bytes / 1e9).toFixed(1)} GB` : `${Math.round(v.bytes / 1e6)} MB`} of data, prices of ${v.symbols.toLocaleString("en-NZ")} symbols`,
    v.backup_problem ?? (v.last_backup ? `Last backup ${when(v.last_backup.at)}` : "No backup yet"),
  ].join(". ").replace(/\.\. /g, ". ");
}

/** Everything on the page as plain text, to pass on. */
function report(v: UpkeepView, version: string): string {
  const now = v.now;
  return [
    `MarketMonitor ${version}, ${new Date(now * 1000).toLocaleString("en-NZ")}`, summary(v), "", "SOURCES",
    ...v.sources.map((s) => `${s.name}: ${sourceState(s)[1]}${s.seen.last_ok ? `, last worked ${agoWords(s.seen.last_ok, now)}` : ""}${s.seen.why ? `; ${s.state === "failing" ? "now" : `${agoWords(s.seen.last_fail, now)}`}: ${s.seen.why}` : ""}`), "", "JOBS",
    ...v.jobs.map((j) => `${j.what}: ${j.working_since != null ? `working for ${span(now - j.working_since)}` : "waiting"}, finished ${agoWords(j.last_done, now) || "never"}, ${j.crashes} crashes`), "", "LOG (newest first)",
    ...v.log.slice(0, 200).map((l) => `${l.at.replace("T", " ")} ${l.kind === "problem" ? "PROBLEM " : ""}${l.text}`),
  ].join("\n");
}

export async function renderUpkeep(el: HTMLElement, h: { setStatus: (m: string) => void; version: string; openBackups: () => void }) {
  el.innerHTML = `<div class="full uk"><section class="pane uk-head"><header><span class="code">SOURCES</span><span class="title">WHAT WORKS, AND WHAT WENT WRONG</span><span class="grow"></span><button data-a="copy" title="Copy this page as text. The app writes no share names or amounts in it.">COPY</button><button data-a="backups">BACKUPS</button></header><div class="body uk-sum"></div></section>
    <section class="pane uk-src"><header><span class="title">OUTSIDE SOURCES</span></header><div class="body" data-p="src"></div></section>
    <section class="pane uk-jobs"><header><span class="title">BACKGROUND JOBS</span></header><div class="body" data-p="jobs"></div></section>
    <section class="pane uk-log"><header><span class="title">LOG</span><span class="grow"></span><button data-a="only">PROBLEMS ONLY</button><button data-a="folder" title="Open the folder with the log files">FOLDER</button></header><div class="body" data-p="log"></div></section></div>`;
  const page = el.firstElementChild as HTMLElement, part = (n: string) => page.querySelector<HTMLElement>(`[data-p="${n}"]`)!;
  const click = (n: string, fn: () => void) => (page.querySelector<HTMLButtonElement>(`[data-a="${n}"]`)!.onclick = fn);
  let v: UpkeepView;
  const drawLog = () => {
    page.querySelector('[data-a="only"]')!.classList.toggle("on", problemsOnly);
    const lines = v.log.filter((l) => !problemsOnly || l.kind === "problem");
    part("log").innerHTML = lines.length ? lines.map((l) => `<div class="uk-line ${l.kind}"><span class="muted">${esc(clock(l.at))}</span><span>${esc(l.text)}</span></div>`).join("") : `<div class="uk-line muted">${problemsOnly && v.log.length ? "No problems in the log." : "Nothing in the log yet."}</div>`;
  };
  const draw = () => {
    page.querySelector(".uk-sum")!.textContent = `${summary(v)}.`;
    part("src").innerHTML = `<table class="t"><thead><tr><th></th><th>SOURCE</th><th>NOW</th><th class="num">LAST WORKED</th><th>FOR, OR WHAT IS WRONG</th></tr></thead><tbody>${[...v.sources.filter((s) => s.state === "failing"), ...v.sources.filter((s) => s.state !== "failing")].map((s) => sourceRow(s, v.now)).join("")}</tbody></table>`;
    part("jobs").innerHTML = `<table class="t"><thead><tr><th></th><th>JOB</th><th>NOW</th><th class="num">LAST FINISHED</th><th class="num" title="Since the app was started. A job that crashes is started again by itself.">CRASHES</th></tr></thead><tbody>${v.jobs.map((j) => jobRow(j, v.now)).join("")}</tbody></table>`;
  };
  const load = async () => {
    const last = v?.log[0]?.at, n = v?.log.length;
    v = await api.upkeep();
    draw();
    // Only when there is something new, so that reading further down isn't disturbed.
    if (v.log[0]?.at !== last || v.log.length !== n) drawLog();
  };
  v = { now: 0, sources: [], jobs: [], bytes: 0, symbols: 0, last_backup: null, backup_problem: null, log: [], log_folder: "" };
  await load();
  drawLog();
  click("only", () => { problemsOnly = !problemsOnly; drawLog(); });
  click("copy", () => { navigator.clipboard.writeText(report(v, h.version)).then(() => h.setStatus("Copied"), () => h.setStatus("Could not copy")); });
  click("backups", h.openBackups);
  click("folder", () => { api.openLogs().catch((e) => h.setStatus(String(e))); });
  const timer = window.setInterval(() => (page.isConnected ? load().catch(() => undefined) : clearInterval(timer)), 5000);
}

/** The light in the status bar: green while all is well, otherwise what is wrong. */
export function drawLight(b: HTMLElement, l: Light) {
  const bad = [...l.failing, ...(l.crashed.length ? [`a crashed job`] : []), ...(l.backup ? ["the backup"] : [])];
  b.innerHTML = `<span class="uk-dot ${bad.length ? "bad" : "good"}"></span>${bad.length ? `${bad.length === 1 ? `${esc(bad[0])} ${l.crashed.length ? "was started again" : "is failing"}` : `${bad.length} problems`}` : "sources work"}`;
  b.title = `${bad.length > 1 ? `${bad.join(", ")}. ` : ""}Which sources work, the background jobs and the log (SOURCES)`;
}
