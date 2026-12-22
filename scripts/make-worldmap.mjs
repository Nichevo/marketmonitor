// Writes app/src/worldmap.ts: country outlines for the Economy page's MAP view, from Natural
// Earth's 1:110m map (public domain) in the world-atlas package. Only needed when the outlines
// should change. In an empty folder:
//   npm i world-atlas@2 topojson-client@3 d3-geo@3 i18n-iso-countries@7
//   cp <repo>/scripts/make-worldmap.mjs . && node make-worldmap.mjs > <repo>/app/src/worldmap.ts
import { createRequire } from "node:module";
import { geoNaturalEarth1, geoPath } from "d3-geo";
import { feature } from "topojson-client";

const require = createRequire(import.meta.url);
const atlas = require("world-atlas/countries-110m.json"), iso = require("i18n-iso-countries");
const W = 1000, H = 500;
const shapes = feature(atlas, atlas.objects.countries).features.filter((f) => f.id !== "010" && f.id !== "260");
// Turned a little so that no land is cut at the edge but the far tip of Russia.
const flat = geoNaturalEarth1().rotate([-11, 0]).fitSize([W, H], { type: "FeatureCollection", features: shapes });
const path = geoPath(flat).digits(1);
const names = { "W. Sahara": "Western Sahara", "Dem. Rep. Congo": "DR Congo", "Dominican Rep.": "Dominican Republic", "Falkland Is.": "Falkland Islands", "Central African Rep.": "Central African Republic", "Eq. Guinea": "Equatorial Guinea", "Solomon Is.": "Solomon Islands", "N. Cyprus": "Northern Cyprus", "Bosnia and Herz.": "Bosnia and Herzegovina", Macedonia: "North Macedonia", eSwatini: "Eswatini", "S. Sudan": "South Sudan", "United States of America": "United States" };
const code = (f) => (f.id ? iso.numericToAlpha3(f.id) : { Kosovo: "XKX" }[f.properties.name]) ?? "";
// Too small for this map, but with a share market of their own.
const dots = [["SGP", "Singapore", 103.8, 1.35], ["HKG", "Hong Kong", 114.2, 22.3]];
const rows = shapes.map((f) => [code(f), names[f.properties.name] ?? f.properties.name, path(f)]).sort((a, b) => a[1].localeCompare(b[1]));
console.log(`// Country outlines for the MAP view. Made by scripts/make-worldmap.mjs from Natural Earth's
// 1:110m map (public domain); don't edit by hand.

export const MAP_SIZE = [${W}, ${H}];
/** Code (ISO, three letters; "" when it has none), name and outline. */
export const COUNTRIES_SHAPES: [string, string, string][] = [
${rows.map((r) => `  ${JSON.stringify(r)},`).join("\n")}
];
/** Places too small to draw: code, name and where they are. */
export const MAP_DOTS: [string, string, number, number][] = [
${dots.map(([c, n, x, y]) => `  ${JSON.stringify([c, n, ...flat([x, y]).map((v) => Math.round(v * 10) / 10)])},`).join("\n")}
];`);
