// Made-up highlights for the browser demo: one of every tone, none of it real.

import type { Highlight, HighlightsView } from "./types";

const weekday = (days: number) => new Date(Date.now() + days * 86_400_000).toLocaleDateString("en-NZ", { weekday: "long", timeZone: "Pacific/Auckland" });
const one = (kind: string, tone: Highlight["tone"], head: string, why: string, cmd: string, mine = false): Highlight => ({ ids: [`${kind}|${head}`], kind, tone, head, why, cmd, mine, done: false });

let points: Highlight[] | null = null;
const made = () => [
  one("level", "check", "NVIDIA rose above 180", "You asked to be told. Now 181.40 USD.", "NVDA"),
  one("mine", "down", "Your shares fell 2.1% in a day", "Mostly because Fisher & Paykel Healthcare fell 7.4%. The S&P 500 fell 0.6% in NZ dollars.", "MINE", true),
  one("move", "down", "Fisher & Paykel Healthcare fell 7.4%", `In ${weekday(-1)}'s trading, about 6 times its usual day. The NZX 50 fell 0.8%. It told the exchange: Trading update.`, "WHY FPH.NZ", true),
  one("rates", "ahead", `The US central bank (the Fed) decides on interest rates on ${weekday(2)}, 8:00 am`, "Expected: 3.50%, after 3.75%. It moves shares, bonds and the dollar everywhere.", "ECON BANKS"),
  one("move", "up", "Tesla rose 9.2%", `In ${weekday(-1)}'s trading, about 4 times its usual day. The S&P 500 fell 0.5%.`, "WHY TSLA"),
  one("limit", "check", "NVIDIA is 14% of your shares", "Your limit for one company is 10%. Also: Technology 41%.", "MINE", true),
  one("record", "up", "The NZX 50 hit its highest level in a year", `On ${weekday(-1)}. It was 19% above its lowest of the year before.`, "^NZ50"),
  one("month", "down", "Coca-Cola fell 11% in a month", "About 1.7 times its usual month. The S&P 500 rose 1.9%.", "KO"),
  one("results", "ahead", `Micron Technology reports results on ${weekday(3)}`, "Shares often jump or drop on the day. Analysts expect earnings of 3.21 a share.", "DES MU"),
  one("funds", "ahead", "Big funds may have to buy shares before the month ends", "US shares are 4.1 points behind bonds this month, and funds that keep a fixed mix put that right. In past months like this, shares rose 1.2% on average over the last five days (+0.2% is usual).", "REBAL"),
  one("closed", "ahead", `The New Zealand and Australian share markets are closed on ${weekday(3)}`, "Good Friday. Prices there stand still.", "CAL"),
  one("report", "news", "Walt Disney's FY2031 annual report is out", "In short, as the model on this PC read it: Sales grew 7%, most of it from the parks.", "DEEP DIS"),
  one("high", "up", "2 companies hit their highest price in a year", "Coca-Cola Europacific, PepsiCo.", "SCAN"),
  one("economy", "news", "NZ: Inflation above target at 3.1%", "It was 2.7% before. The target is 1–3%. Q3 figure.", "ECON NZ BRIEF"),
  one("crowd", "check", "Markets expect hardly any trouble", "The figure is lower than in 97% of the past 10 years. It shows the mood, not what comes next. Also: cover against a crash is unusually dear.", "CROWD VIX"),
];

export function demoHighlights(): HighlightsView {
  points ??= made();
  return structuredClone({ points, more: points.length - 10, at: Math.floor(Date.now() / 1000) });
}

export function demoTick(ids: string[], done: boolean) {
  for (const p of points ??= made()) if (p.ids.some((i) => ids.includes(i))) p.done = done;
}
