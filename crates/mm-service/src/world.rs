//! The Economy page's MAP view: share markets, prices, growth, jobs, debt and central bank rates
//! by country. Share markets come from Yahoo, yearly figures from the IMF, rates from Worldmodel.

use crate::economy::{imf_code, IMF_MEASURES};
use crate::markets::{change_of, signed_out, Share, STARTS_KEEP};
use crate::Service;
use anyhow::{anyhow, Result};
use chrono::{Datelike, Utc};
use mm_core::market::{period_index, start_closes, PERIODS};
use mm_sources::imf::Yearly;
use mm_sources::markets::ShareQuote;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// Country, Yahoo symbol and name of its main share index.
pub(crate) const INDEXES: &[(&str, &str, &str)] = &[
    ("NZL", "^NZ50", "NZX 50"),
    ("AUS", "^AXJO", "ASX 200"),
    ("USA", "^GSPC", "S&P 500"),
    ("CAN", "^GSPTSE", "TSX"),
    ("MEX", "^MXX", "IPC"),
    ("BRA", "^BVSP", "Bovespa"),
    ("GBR", "^FTSE", "FTSE 100"),
    ("IRL", "^ISEQ", "ISEQ"),
    ("FRA", "^FCHI", "CAC 40"),
    ("DEU", "^GDAXI", "DAX"),
    ("ITA", "FTSEMIB.MI", "FTSE MIB"),
    ("ESP", "^IBEX", "IBEX 35"),
    ("PRT", "PSI20.LS", "PSI"),
    ("NLD", "^AEX", "AEX"),
    ("BEL", "^BFX", "BEL 20"),
    ("CHE", "^SSMI", "SMI"),
    ("AUT", "^ATX", "ATX"),
    ("SWE", "^OMX", "OMX Stockholm 30"),
    ("NOR", "OSEBX.OL", "Oslo Børs"),
    ("DNK", "^OMXC25", "OMX Copenhagen 25"),
    ("FIN", "^OMXH25", "OMX Helsinki 25"),
    ("POL", "WIG.WA", "WIG"),
    ("CZE", "FPXAA.PR", "PX"),
    ("HUN", "^BUX.BD", "BUX"),
    ("ROU", "^BET.RO", "BET"),
    ("GRC", "GD.AT", "Athens General"),
    ("TUR", "XU100.IS", "BIST 100"),
    ("ISR", "^TA125.TA", "TA-125"),
    ("SAU", "^TASI.SR", "Tadawul"),
    ("ARE", "DFMGI.AE", "Dubai General"),
    ("QAT", "^GNRI.QA", "QE General"),
    ("EGY", "^CASE30", "EGX 30"),
    ("ZAF", "^J203.JO", "JSE All Share"),
    ("IND", "^NSEI", "Nifty 50"),
    ("CHN", "000001.SS", "Shanghai Composite"),
    ("HKG", "^HSI", "Hang Seng"),
    ("TWN", "^TWII", "Taiwan"),
    ("KOR", "^KS11", "KOSPI"),
    ("JPN", "^N225", "Nikkei 225"),
    ("SGP", "^STI", "Straits Times"),
    ("MYS", "^KLSE", "KLCI"),
    ("IDN", "^JKSE", "Jakarta Composite"),
    ("THA", "^SET.BK", "SET"),
    ("PHL", "PSEI.PS", "PSEi"),
    ("VNM", "^VNINDEX.VN", "VN-Index"),
];

/// Countries that use the euro, whose rate is the European Central Bank's.
const EURO: &[&str] = &["AUT", "BEL", "BGR", "HRV", "CYP", "EST", "FIN", "FRA", "DEU", "GRC", "IRL", "ITA", "LVA", "LTU", "LUX", "MLT", "NLD", "PRT", "SVK", "SVN", "ESP"];

/// Prices are asked for again after this long.
const QUOTES_KEEP: i64 = 10 * 60;
/// An index whose latest price is older than this has stopped being updated.
const STOPPED: i64 = 14 * 86_400;
/// Fewer closes than this are no history to measure a longer period from.
const ENOUGH: usize = 30;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct WorldPlace {
    /// ISO code of three letters.
    pub code: String,
    pub value: f64,
    /// Said about this one: the index's name, or the month of a rate.
    pub note: Option<String>,
    /// The index behind a share market.
    pub symbol: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorldMeasure {
    /// "market", "inflation", "growth", "jobless", "debt", "rate" or "moved".
    pub key: &'static str,
    /// What period or date the figures are for, in words.
    pub when: String,
    pub places: Vec<WorldPlace>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorldView {
    pub period: String,
    pub measures: Vec<WorldMeasure>,
    pub quotes_at: i64,
    /// Why the latest download of share markets failed.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, serde::Deserialize)]
struct SavedWorld {
    list: Vec<Share>,
    quotes_at: i64,
    starts_at: i64,
}

/// The IMF's code as ISO has it.
fn iso(imf: &str) -> &str {
    match imf {
        "UVK" | "KOS" => "XKX",
        "WBG" => "PSE",
        c => c,
    }
}

/// One year of an IMF measure by country. Groups of countries have longer codes or aren't on
/// the map, which leaves them out.
fn in_year(y: &Yearly, year: i32) -> Vec<WorldPlace> {
    y.iter()
        .filter(|(c, _)| c.len() == 3)
        .filter_map(|(c, v)| Some(WorldPlace { code: iso(c).into(), value: v.iter().find(|x| x.0 == year)?.1, ..Default::default() }))
        .collect()
}

fn market_moves(list: &[Share], p: usize, now: i64) -> Vec<WorldPlace> {
    list.iter()
        .filter(|s| s.q.time.is_none_or(|t| now - t < STOPPED))
        .filter_map(|s| {
            let (code, symbol, label) = INDEXES.iter().find(|x| x.1 == s.q.symbol)?;
            Some(WorldPlace { code: (*code).into(), value: change_of(s, p)?, note: Some((*label).into()), symbol: Some((*symbol).into()) })
        })
        .collect()
}

/// Spreads a bank's figure over the countries it covers ("eu" is the euro area).
fn spread(rows: Vec<(String, f64, String)>) -> Vec<WorldPlace> {
    let mut out: BTreeMap<String, WorldPlace> = BTreeMap::new();
    for (place, value, note) in rows {
        let codes = if place == "eu" { EURO.to_vec() } else { vec![place.as_str()] };
        for c in codes {
            // A euro country's own old rate gives way to the ECB's.
            if place == "eu" || !EURO.contains(&c) {
                out.insert(c.into(), WorldPlace { code: c.into(), value, note: Some(note.clone()), symbol: None });
            }
        }
    }
    out.into_values().collect()
}

impl Service {
    async fn fill_world(&self, s: &mut SavedWorld) -> Result<()> {
        let now = Utc::now().timestamp();
        let symbols: Vec<String> = INDEXES.iter().map(|x| x.1.to_string()).collect();
        if now - s.quotes_at >= QUOTES_KEEP {
            let session = self.yahoo_session().await.ok_or_else(|| anyhow!("Yahoo didn't answer. It will be tried again."))?;
            let mut got: HashMap<String, ShareQuote> = session.share_quotes(&symbols).await?.into_iter().map(|q| (q.symbol.clone(), q)).collect();
            if got.is_empty() {
                return Err(anyhow!("Yahoo sent no prices"));
            }
            let mut old: HashMap<String, Share> = std::mem::take(&mut s.list).into_iter().map(|x| (x.q.symbol.clone(), x)).collect();
            s.list = symbols
                .iter()
                .filter_map(|k| {
                    let before = old.remove(k);
                    let q = got.remove(k).or_else(|| before.as_ref().map(|b| b.q.clone()))?;
                    Some(Share { q, starts: before.map(|b| b.starts).unwrap_or_default() })
                })
                .collect();
            s.quotes_at = now;
        }
        if now - s.starts_at >= STARTS_KEEP {
            let (daily, weekly) = self.closes(&symbols).await?;
            for x in &mut s.list {
                let get = |c: &HashMap<String, Vec<(i64, f64)>>| c.get(&x.q.symbol).filter(|v| v.len() >= ENOUGH).cloned().unwrap_or_default();
                x.starts = start_closes(x.q.time.unwrap_or(now), &get(&daily), &get(&weekly));
            }
            s.starts_at = now;
        }
        Ok(())
    }

    async fn world_markets(&self) -> (SavedWorld, Option<String>) {
        let _one = self.markets.lock().await;
        let mut s: SavedWorld = self.store().blob("world:markets").ok().flatten().and_then(|(_, j)| serde_json::from_str(&j).ok()).unwrap_or_default();
        let mut error = None;
        // Twice: Yahoo's sign-in runs out now and then, and a fresh one fixes it.
        for _ in 0..2 {
            let failed = self.fill_world(&mut s).await.err();
            error = failed.as_ref().map(|e| e.to_string());
            if !failed.is_some_and(|e| signed_out(&e)) {
                break;
            }
            *self.session.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        if let Ok(j) = serde_json::to_string(&s) {
            let _ = self.store().put_blob("world:markets", Utc::now().timestamp(), &j);
        }
        (s, error)
    }

    /// Everything the map can be coloured by; share markets over `period`.
    pub async fn world_map(&self, period: &str) -> WorldView {
        let (s, error) = self.world_markets().await;
        let (p, now) = (period_index(period), Utc::now());
        let mut measures = vec![WorldMeasure { key: "market", when: "main share index, in its own currency".into(), places: market_moves(&s.list, p, now.timestamp()) }];
        for (key, code) in [("inflation", "PCPIPCH"), ("growth", "NGDP_RPCH"), ("jobless", "LUR"), ("debt", "GGXWDG_NGDP")] {
            debug_assert!(IMF_MEASURES.iter().any(|m| m.0 == code));
            let places = self.imf_saved(code).map(|y| in_year(&y, now.year())).unwrap_or_default();
            measures.push(WorldMeasure { key, when: format!("{}, the IMF's latest estimate", now.year()), places });
        }
        let banks = self.economy_banks("NZ");
        let mut rates = vec![];
        let mut moved = vec![];
        for b in &banks.banks {
            let Some(place) = imf_code(&b.code).map(|c| if c == "EURO" { "eu" } else { c }) else { continue };
            rates.push((place.to_string(), b.rate, b.date.format("%b %Y").to_string()));
            moved.extend(b.year_change.map(|c| (place.to_string(), c, format!("now {:.2}%", b.rate))));
        }
        for b in &banks.others {
            rates.push((b.place.clone(), b.rate, b.month.clone()));
            moved.extend(b.year_change.map(|c| (b.place.clone(), c, format!("now {:.2}%", b.rate))));
        }
        measures.push(WorldMeasure { key: "rate", when: "each central bank's latest rate".into(), places: spread(rates) });
        measures.push(WorldMeasure { key: "moved", when: "change in the central bank's rate over a year, in points".into(), places: spread(moved) });
        WorldView { period: PERIODS[p].into(), measures, quotes_at: s.quotes_at, error }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_index_is_listed_once() {
        for k in [|x: &(&'static str, &'static str, &'static str)| x.0, |x: &(&'static str, &'static str, &'static str)| x.1] {
            let mut v: Vec<&str> = INDEXES.iter().map(k).collect();
            v.sort_unstable();
            v.dedup();
            assert_eq!(v.len(), INDEXES.len());
        }
    }

    // Made-up figures.
    #[test]
    fn a_year_by_country() {
        let y: Yearly = [("NZL", 2.5), ("UVK", 3.0), ("WEOWORLD", 4.0)].iter().map(|(c, v)| (c.to_string(), vec![(2030, 1.0), (2031, *v)])).collect();
        let p = in_year(&y, 2031);
        assert_eq!(p.iter().map(|x| (x.code.as_str(), x.value)).collect::<Vec<_>>(), [("NZL", 2.5), ("XKX", 3.0)]);
        assert!(in_year(&y, 2040).is_empty());
    }

    #[test]
    fn the_euro_covers_its_countries() {
        let p = spread(vec![("eu".into(), 2.0, "".into()), ("DEU".into(), 9.0, "".into()), ("NZL".into(), 3.0, "".into())]);
        assert_eq!(p.len(), EURO.len() + 1);
        assert_eq!(p.iter().find(|x| x.code == "DEU").unwrap().value, 2.0);
    }

    #[test]
    fn stopped_indexes_are_left_out() {
        let share = |symbol: &str, time: i64| Share { q: ShareQuote { symbol: symbol.into(), price: Some(110.0), prev_close: Some(100.0), time: Some(time), ..Default::default() }, ..Default::default() };
        let now = 100 * 86_400;
        let m = market_moves(&[share("^NZ50", now - 3 * 86_400), share("^AXJO", now - 60 * 86_400), share("ZZZ", now)], 0, now);
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].code.as_str(), m[0].note.as_deref()), ("NZL", Some("NZX 50")));
        assert!((m[0].value - 0.10).abs() < 1e-9);
        // No history, so nothing to say about a week.
        assert!(market_moves(&[share("^NZ50", now)], 1, now).is_empty());
    }

    /// Asks the real Yahoo. Run by hand: `cargo test -p mm-service live_world -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_world() {
        let dir = std::env::temp_dir().join("mm-live-world");
        let _ = std::fs::create_dir_all(&dir);
        let svc = Service::with_store(mm_store::Store::open_in_memory().unwrap(), dir);
        for p in ["1D", "1Y", "5Y"] {
            let v = svc.world_map(p).await;
            println!("{p} {:?} {}", v.error, v.measures[0].places.iter().map(|x| format!("{} {:+.1}%", x.code, x.value * 100.0)).collect::<Vec<_>>().join(", "));
        }
        for s in ["FPH.NZ", "^NZ50"] {
            let d = svc.year_days(s).await.unwrap();
            println!("{} {:?} {:?}", d.name, d.years.iter().map(|y| (y.year, y.days.len(), y.change, y.fall)).collect::<Vec<_>>(), d.seasons[0]);
        }
        let r = svc.sector_race("^GSPC", 52, 4).await.unwrap().race.unwrap();
        println!("{:?}", r.runners.iter().map(|x| (&x.sector, &x.place)).collect::<Vec<_>>());
    }
}
