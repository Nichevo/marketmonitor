//! Markets taken apart (pages MKT and SECT): an index's members with their weights, moves and
//! contributions over a period, the same by sector, and private companies beside the listed
//! ones. Members are checked weekly, period start prices twice a day, and prices each minute
//! while a page is open.

use crate::Service;
use anyhow::{anyhow, Result};
use chrono::Utc;
use futures::stream::{self, StreamExt};
use mm_core::breadth::{self, History};
use mm_core::market::{breakdown, close_at, listed_sector, period_index, start_closes, weights, Breakdown, Input, SectorSum};
use mm_sources::company::Session;
use mm_sources::markets::{self as src, Closes, PrivateCompany, ShareQuote};
use mm_sources::SourceError;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

const LIST_KEEP: i64 = 7 * 86_400;
pub(crate) const STARTS_KEEP: i64 = 12 * 3_600;
const QUOTES_KEEP: i64 = 60;
const PARALLEL: usize = 4;
/// Everything without a sector label (funds, a few trusts).
pub(crate) const OTHER: &str = "Other";

/// Where an index's member list comes from.
#[derive(Debug, Clone, Copy)]
enum List {
    /// The public S&P 500 list.
    Sp500,
    /// Yahoo's own member list, cut to the largest this many.
    Yahoo(usize),
    /// No list to be had: the largest companies of a country (region, exchange, how many).
    Largest(&'static str, &'static str, usize),
    /// Built in, with the date it was right.
    Fixed(&'static [&'static str], &'static str),
}

pub(crate) struct Def {
    pub(crate) symbol: &'static str,
    pub(crate) label: &'static str,
    list: List,
    /// An index fund whose ten biggest holdings give real weights.
    fund: Option<&'static str>,
    /// Members count by share price, not by company size.
    by_price: bool,
}

const fn d(symbol: &'static str, label: &'static str, list: List, fund: Option<&'static str>) -> Def {
    Def { symbol, label, list, fund, by_price: false }
}

pub(crate) const DEFS: &[Def] = &[
    d("^NZ50", "NZX 50", List::Fixed(NZX50, "November 2026"), None),
    d("^GSPC", "S&P 500", List::Sp500, Some("IVV")),
    d("^AXJO", "ASX 200", List::Yahoo(200), Some("STW.AX")),
    d("^NDX", "Nasdaq 100", List::Yahoo(110), Some("QQQ")),
    d("^IXIC", "Nasdaq", List::Yahoo(400), Some("ONEQ")),
    Def { symbol: "^DJI", label: "Dow Jones", list: List::Yahoo(40), fund: None, by_price: true },
    d("^SOX", "Chips (SOX)", List::Yahoo(40), Some("SOXQ")),
    d("^FTSE", "FTSE 100", List::Yahoo(110), Some("ISF.L")),
    d("^GDAXI", "DAX", List::Yahoo(50), Some("EXS1.DE")),
    d("^STOXX50E", "Euro Stoxx 50", List::Fixed(STOXX50, "2026, so a recent change may be missing"), Some("EXW1.DE")),
    d("^N225", "Nikkei 225", List::Largest("jp", "JPX", 225), Some("1321.T")),
    d("^HSI", "Hang Seng", List::Yahoo(100), Some("2800.HK")),
    d("^KS11", "KOSPI (Korea)", List::Largest("kr", "KSC", 200), None),
    d("^TWII", "Taiwan", List::Largest("tw", "TAI", 200), None),
    d("000300.SS", "CSI 300 (China)", List::Largest("cn", "SHH", 250), Some("ASHR")),
    d("^NSEI", "Nifty 50 (India)", List::Yahoo(60), None),
];

const NZX50: &[&str] = &[
    "AIA.NZ", "AIR.NZ", "ANZ.NZ", "ARG.NZ", "ATM.NZ", "BGP.NZ", "CEN.NZ", "CHI.NZ", "CNU.NZ", "EBO.NZ", "FBU.NZ", "FPH.NZ", "FRW.NZ", "FSF.NZ", "GNE.NZ", "GNZ.NZ", "GTK.NZ",
    "HGH.NZ", "HLG.NZ", "IFT.NZ", "IPL.NZ", "KMD.NZ", "KPG.NZ", "MCY.NZ", "MEL.NZ", "MFT.NZ", "NPH.NZ", "NZX.NZ", "OCA.NZ", "PCT.NZ", "PFI.NZ", "POT.NZ", "RYM.NZ", "SAN.NZ",
    "SCL.NZ", "SKC.NZ", "SKL.NZ", "SKO.NZ", "SKT.NZ", "SPG.NZ", "SPK.NZ", "SUM.NZ", "THL.NZ", "TRA.NZ", "TWR.NZ", "VCT.NZ", "VGL.NZ", "VHP.NZ", "VSL.NZ", "WBC.NZ",
];

/// Weights (%) of the 25 biggest holdings of a fund tracking the NZX 50 on 30 September 2026;
/// moved on with share prices since. Yahoo has no holdings for the NZ funds.
const NZX50_WEIGHTS: &[(&str, f64)] = &[
    ("FPH.NZ", 19.41), ("AIA.NZ", 10.24), ("IFT.NZ", 9.59), ("CEN.NZ", 6.00), ("MEL.NZ", 5.23), ("ATM.NZ", 4.29), ("MFT.NZ", 3.79), ("MCY.NZ", 3.45), ("EBO.NZ", 2.90),
    ("FBU.NZ", 2.74), ("SPK.NZ", 2.70), ("CNU.NZ", 2.64), ("POT.NZ", 1.86), ("FRW.NZ", 1.60), ("GNZ.NZ", 1.42), ("SUM.NZ", 1.31), ("RYM.NZ", 1.27), ("PCT.NZ", 1.26),
    ("GNE.NZ", 1.16), ("SKL.NZ", 1.12), ("KPG.NZ", 1.09), ("CHI.NZ", 1.07), ("VCT.NZ", 0.85), ("VHP.NZ", 0.82), ("PFI.NZ", 0.82),
];
/// 30 September 2026.
const NZX50_WEIGHTS_AT: i64 = 1_790_726_400;

const STOXX50: &[&str] = &[
    "ABI.BR", "AD.AS", "ADS.DE", "ADYEN.AS", "AI.PA", "AIR.PA", "ALV.DE", "ARGX.BR", "ASML.AS", "BAS.DE", "BAYN.DE", "BBVA.MC", "BMW.DE", "BN.PA", "BNP.PA", "CS.PA", "DB1.DE",
    "DBK.DE", "DG.PA", "DHL.DE", "DTE.DE", "EL.PA", "ENEL.MI", "ENI.MI", "ENR.DE", "IBE.MC", "IFX.DE", "INGA.AS", "ISP.MI", "ITX.MC", "MBG.DE", "MC.PA", "MUV2.DE", "NDA-FI.HE",
    "OR.PA", "PRX.AS", "RACE.MI", "RHM.DE", "RMS.PA", "SAF.PA", "SAN.MC", "SAN.PA", "SAP.DE", "SGO.PA", "SIE.DE", "SU.PA", "TTE.PA", "UCG.MI", "VOW3.DE", "WKL.AS",
];

/// Companies whose main listing is in another country. Only a sliver of them belongs to this
/// market, so their whole value is left out of its totals (they still count in the move).
const ELSEWHERE: &[&str] = &["ANZ.NZ", "WBC.NZ", "NEM.AX", "XYZ.AX", "AMC.AX", "NWS.AX", "RMD.AX", "LNW.AX", "JHX.AX", "FPH.AX", "MCY.AX", "MEL.AX", "0005.HK", "1299.HK"];

/// The order markets are downloaded in the background, so their pages open at once, the sector
/// grid fills and the idea finder has something to look through.
const KEEP_FRESH: &[&str] = &["^NZ50", "^GSPC", "^AXJO", "^FTSE", "^GDAXI", "^HSI", "^N225", "^STOXX50E", "^KS11", "^TWII", "000300.SS", "^NSEI", "^NDX", "^IXIC", "^DJI", "^SOX"];
/// Parts of the US market, left out of the grid of sectors against markets.
const US_PARTS: &[&str] = &["^NDX", "^IXIC", "^DJI", "^SOX"];

/// The market behind a symbol: futures stand for their index.
pub(crate) fn def_for(symbol: &str) -> Option<&'static Def> {
    let s = match symbol {
        "ES=F" => "^GSPC",
        "NQ=F" => "^NDX",
        s => s,
    };
    DEFS.iter().find(|x| x.symbol == s)
}

#[derive(Debug, Clone, Serialize)]
pub struct MarketName {
    pub symbol: &'static str,
    pub label: &'static str,
}

/// The markets that can be taken apart.
pub fn market_names() -> Vec<MarketName> {
    DEFS.iter().map(|x| MarketName { symbol: x.symbol, label: x.label }).collect()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Share {
    pub(crate) q: ShareQuote,
    /// The close each period is measured from.
    pub(crate) starts: [Option<f64>; 9],
}

/// What is saved for a market (key `mk:SYMBOL`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Saved {
    pub(crate) index: Share,
    pub(crate) members: Vec<Share>,
    /// Real weights from an index fund, by symbol.
    pub(crate) known: Vec<(String, f64)>,
    /// Your own list from Settings, as it was when the members were last read.
    #[serde(default)]
    pub(crate) own: String,
    pub(crate) listed_at: i64,
    pub(crate) starts_at: i64,
    /// The latest price the periods were counted back from.
    #[serde(default)]
    pub(crate) starts_from: i64,
    pub(crate) quotes_at: i64,
    /// Two years of weekly breadth and sector paths.
    #[serde(default)]
    pub(crate) hist: History,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct SavedPrivate {
    pub(crate) c: PrivateCompany,
    pub(crate) starts: [Option<f64>; 9],
}

#[derive(Debug, Clone, Serialize)]
pub struct MemberRow {
    pub symbol: String,
    pub name: String,
    pub sector: String,
    pub industry: Option<String>,
    pub currency: Option<String>,
    pub price: Option<f64>,
    pub change: Option<f64>,
    pub weight: f64,
    /// The weight is a real one from an index fund, not worked out from size.
    pub weight_known: bool,
    pub contribution: Option<f64>,
    pub value: Option<f64>,
    /// Mainly listed in another country.
    pub elsewhere: bool,
    pub pe: Option<f64>,
    pub forward_pe: Option<f64>,
    /// Profit a share expected next financial year against the last 12 months.
    pub growth: Option<f64>,
    /// The same against the profit expected this financial year.
    pub growth_year: Option<f64>,
    pub dividend_yield: Option<f64>,
    pub place52: Option<f64>,
    pub vs200: Option<f64>,
    pub rating: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MarketView {
    pub symbol: String,
    pub label: String,
    pub period: String,
    pub currency: Option<String>,
    /// The index's own move over the period.
    pub index_change: Option<f64>,
    pub index_price: Option<f64>,
    /// The members' combined move, as worked out here.
    pub total: SectorSum,
    pub average: Option<f64>,
    pub top10: f64,
    pub sectors: Vec<SectorSum>,
    pub members: Vec<MemberRow>,
    /// Where the member list and weights come from, in plain words.
    pub notes: Vec<String>,
    pub quotes_at: i64,
    /// Why the latest download failed (older figures are shown).
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PrivateRow {
    pub symbol: String,
    pub name: String,
    pub business: String,
    /// The share-market sector it is grouped with.
    pub sector: String,
    pub price: Option<f64>,
    pub change: Option<f64>,
    pub valuation: Option<f64>,
    pub raised_total: Option<f64>,
    pub round_date: Option<i64>,
    pub round_amount: Option<f64>,
    pub round_class: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PrivateView {
    pub companies: Vec<PrivateRow>,
    pub sectors: Vec<SectorSum>,
    pub total: SectorSum,
    pub fetched_at: i64,
    pub error: Option<String>,
}

/// One market's sector moves, for the grid of sectors against markets.
#[derive(Debug, Clone, Serialize)]
pub struct GridRow {
    pub symbol: String,
    pub label: String,
    pub change: Option<f64>,
    /// (sector, its move)
    pub sectors: Vec<(String, Option<f64>)>,
    pub quotes_at: i64,
}

/// Whether Yahoo refused because its cookie and crumb ran out.
pub(crate) fn signed_out(e: &anyhow::Error) -> bool {
    matches!(e.downcast_ref::<SourceError>(), Some(SourceError::Status { status: 401 | 403, .. }))
}

pub(crate) fn change_of(s: &Share, period: usize) -> Option<f64> {
    let start = if period == 0 { s.q.prev_close } else { s.starts[period] };
    Some(s.q.price? / start.filter(|x| *x > 0.0)? - 1.0)
}

/// A fund's holding as the index lists it: Hong Kong codes without their suffix, and companies
/// the fund's page names by another listing.
fn holding_symbol(index: &str, h: &str) -> String {
    match (index, h) {
        ("^HSI", "HSBA.L") => "0005.HK".into(),
        ("^GDAXI", "AIR.PA") => "AIR.DE".into(),
        ("^HSI", s) if s.len() == 5 && s.bytes().all(|b| b.is_ascii_digit()) => format!("{}.HK", &s[1..]),
        (_, s) => s.to_string(),
    }
}

/// Weights of a fund on an earlier date moved on with share prices since: `growth` is each
/// share's price now over its price then.
fn moved_on(then: &[(&str, f64)], growth: impl Fn(&str) -> Option<f64>) -> Vec<(String, f64)> {
    let g: Vec<(&str, f64, f64)> = then.iter().filter_map(|(s, w)| Some((*s, w / 100.0, growth(s)?))).collect();
    let sum: f64 = g.iter().map(|x| x.1).sum();
    let grown: f64 = g.iter().map(|x| x.1 * x.2).sum();
    if sum <= 0.0 || grown <= 0.0 {
        return vec![];
    }
    // The members without a known weight are taken to have moved like the rest.
    g.iter().map(|(s, w, r)| (s.to_string(), w * r / (grown / sum))).collect()
}

/// A company listed with several kinds of share (Alphabet A and C) carries its whole value on
/// each: how many of the members share each company's name.
fn listings(m: &[Share]) -> HashMap<&str, usize> {
    let mut n = HashMap::new();
    for s in m {
        *n.entry(s.q.name.as_str()).or_insert(0) += 1;
    }
    n
}

pub(crate) fn analyse(def: &Def, s: &Saved, period: usize) -> (Breakdown, Vec<f64>) {
    let n = listings(&s.members);
    let size: Vec<Option<f64>> = s.members.iter().map(|m| if def.by_price { m.q.price } else { m.q.market_cap.map(|c| c / n[m.q.name.as_str()] as f64) }).collect();
    let known: Vec<(usize, f64)> = s.known.iter().filter_map(|(k, w)| Some((s.members.iter().position(|m| m.q.symbol == *k)?, *w))).collect();
    let w = weights(&size, &known);
    let inputs: Vec<Input> = s
        .members
        .iter()
        .zip(&w)
        .map(|(m, w)| Input {
            sector: m.q.sector.clone().unwrap_or_else(|| OTHER.into()),
            weight: *w,
            change: change_of(m, period),
            value: m.q.market_cap.filter(|_| !ELSEWHERE.contains(&m.q.symbol.as_str())).map(|c| c / n[m.q.name.as_str()] as f64),
        })
        .collect();
    (breakdown(&inputs), w)
}

/// Breadth and sector paths from the members' daily closes.
fn weekly_history(def: &Def, s: &Saved, daily: &Closes, last: i64) -> History {
    let (_, w) = analyse(def, s, 0);
    let members: Vec<breadth::Member> = s
        .members
        .iter()
        .zip(&w)
        .filter_map(|(m, w)| Some(breadth::Member { sector: m.q.sector.as_deref().unwrap_or(OTHER), weight: *w, bars: daily.get(&m.q.symbol)? }))
        .collect();
    breadth::history(&members, last)
}

fn notes(def: &Def, s: &Saved) -> Vec<String> {
    let mut out = vec![match def.list {
        _ if !s.own.trim().is_empty() => "Members: your own list from Settings.".to_string(),
        List::Sp500 => "Members: public S&P 500 list, checked weekly.".to_string(),
        List::Yahoo(max) if s.members.len() >= max => format!("Members: the {} largest in the index, from Yahoo.", s.members.len()),
        List::Yahoo(_) => "Members: Yahoo's list, checked weekly.".to_string(),
        List::Largest(..) => format!("No free member list for this index: these are the {} largest companies listed there, so contributions are estimates.", s.members.len()),
        List::Fixed(_, when) if def.symbol == "^NZ50" => format!("Members: list built into the app, as of {when}. You can replace it in Settings."),
        List::Fixed(_, when) => format!("Members: list built into the app, as of {when}."),
    }];
    out.push(if def.by_price {
        "Weights: by share price, as this index does.".into()
    } else if def.symbol == "^NZ50" && !s.known.is_empty() {
        "Weights: the 25 biggest from an NZX 50 fund at 30 September 2026, moved on with prices; the rest estimated from company size.".into()
    } else if !s.known.is_empty() {
        format!("Weights: the {} biggest from an index fund (marked •); the rest estimated from company size.", s.known.len())
    } else {
        "Weights: estimated from company size.".into()
    });
    if ["^NZ50", "^GDAXI"].contains(&def.symbol) {
        out.push("This index counts dividends as well as prices, so over longer periods it rises more than its members' prices do.".into());
    }
    out.push("Contributions over a year or more use today's members and share counts, so they are approximate.".into());
    if s.members.iter().any(|m| ELSEWHERE.contains(&m.q.symbol.as_str())) {
        out.push("Total values leave out companies mainly listed in another country (marked °).".into());
    }
    out
}

fn view(def: &Def, s: &Saved, period: &str, error: Option<String>) -> MarketView {
    let p = period_index(period);
    let (b, w) = analyse(def, s, p);
    let members = s
        .members
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let q = &m.q;
            MemberRow {
                symbol: q.symbol.clone(),
                name: q.name.clone(),
                sector: q.sector.clone().unwrap_or_else(|| OTHER.into()),
                industry: q.industry.clone(),
                currency: q.currency.clone(),
                price: q.price,
                change: change_of(m, p),
                weight: w[i],
                weight_known: s.known.iter().any(|(k, _)| *k == q.symbol),
                contribution: b.contribution[i],
                value: q.market_cap,
                elsewhere: ELSEWHERE.contains(&q.symbol.as_str()),
                pe: q.pe,
                forward_pe: q.forward_pe,
                growth: crate::finder::expected_growth(q.pe, q.forward_pe),
                growth_year: None,
                dividend_yield: q.dividend_yield,
                place52: match (q.price, q.low52, q.high52) {
                    (Some(p), Some(l), Some(h)) if h > l => Some(((p - l) / (h - l)).clamp(0.0, 1.0)),
                    _ => None,
                },
                vs200: q.price.zip(q.avg200).map(|(p, a)| p / a - 1.0),
                rating: q.rating.as_deref().and_then(|r| r.split_once(" - ")).map(|r| r.1.to_string()),
            }
        })
        .collect();
    // London prices are in pence, but company values are in pounds.
    let currency = s.members.iter().find_map(|m| m.q.currency.clone()).map(|c| if c == "GBp" { "GBP".into() } else { c });
    MarketView {
        symbol: def.symbol.into(),
        label: def.label.into(),
        period: mm_core::market::PERIODS[p].into(),
        currency,
        index_change: change_of(&s.index, p),
        index_price: s.index.q.price,
        total: b.total,
        average: b.average,
        top10: b.top10,
        sectors: b.sectors,
        members,
        notes: notes(def, s),
        quotes_at: s.quotes_at,
        error,
    }
}

fn private_view(list: &[SavedPrivate], period: &str, fetched_at: i64, error: Option<String>) -> PrivateView {
    let p = period_index(period);
    let change = |x: &SavedPrivate| Some(x.c.price? / x.starts[p].filter(|s| *s > 0.0)? - 1.0);
    let all: f64 = list.iter().filter_map(|x| x.c.valuation).sum();
    let inputs: Vec<Input> = list
        .iter()
        .map(|x| Input { sector: listed_sector(&x.c.business).into(), weight: x.c.valuation.map_or(0.0, |v| v / all.max(1.0)), change: change(x), value: x.c.valuation })
        .collect();
    let b = breakdown(&inputs);
    let companies = list
        .iter()
        .map(|x| PrivateRow {
            symbol: x.c.symbol.clone(),
            name: x.c.name.clone(),
            business: x.c.business.clone(),
            sector: listed_sector(&x.c.business).into(),
            price: x.c.price,
            change: change(x),
            valuation: x.c.valuation,
            raised_total: x.c.raised_total,
            round_date: x.c.round_date,
            round_amount: x.c.round_amount,
            round_class: x.c.round_class.clone(),
        })
        .collect();
    PrivateView { companies, sectors: b.sectors, total: b.total, fetched_at, error }
}

impl Service {
    pub(crate) fn saved_market(&self, symbol: &str) -> Option<Saved> {
        let (_, j) = self.store().blob(&format!("mk:{symbol}")).ok().flatten()?;
        serde_json::from_str(&j).ok()
    }

    pub(crate) fn saved_private(&self) -> Option<(i64, Vec<SavedPrivate>)> {
        let (at, j) = self.store().blob("mk:private").ok().flatten()?;
        Some((at, serde_json::from_str(&j).ok()?))
    }

    /// Daily closes for two years and weekly ones for five, for any number of symbols. Symbols that
    /// fail are missing; an error only when nothing came.
    pub(crate) async fn closes(&self, symbols: &[String]) -> Result<(Closes, Closes)> {
        let jobs: Vec<(Vec<String>, bool)> = symbols.chunks(src::SPARK_MAX).flat_map(|c| [(c.to_vec(), true), (c.to_vec(), false)]).collect();
        let got: Vec<_> = stream::iter(jobs)
            .map(|(s, days)| async move {
                let (range, interval) = if days { ("2y", "1d") } else { ("5y", "1wk") };
                (days, src::fetch_spark(&self.client, &s, range, interval).await)
            })
            .buffer_unordered(PARALLEL)
            .collect()
            .await;
        let (mut daily, mut weekly, mut failed) = (Closes::new(), Closes::new(), None);
        for (days, r) in got {
            match r {
                Ok(c) if days => daily.extend(c),
                Ok(c) => weekly.extend(c),
                Err(e) => failed = Some(e),
            }
        }
        match failed {
            Some(e) if daily.is_empty() => Err(e.into()),
            _ => Ok((daily, weekly)),
        }
    }

    /// A member list typed in Settings, which replaces the built-in or downloaded one.
    fn own_list(&self, def: &Def) -> String {
        self.store().setting(&format!("members:{}", def.symbol)).ok().flatten().unwrap_or_default()
    }

    async fn member_list(&self, def: &Def, session: &Session) -> Result<Vec<String>, SourceError> {
        let own = self.own_list(def);
        let own: Vec<String> = own.split([',', ';', '\n']).filter_map(|t| mm_core::symbols::yahoo_symbol(t, (def.symbol == "^NZ50").then_some("NZ"))).filter(|s| mm_core::symbols::is_valid_symbol(s)).collect();
        if !own.is_empty() {
            return Ok(own);
        }
        let mut list = match def.list {
            List::Sp500 => src::fetch_sp500(&self.client).await?,
            List::Yahoo(max) => {
                let mut l = session.components(def.symbol).await?;
                l.truncate(max);
                l
            }
            List::Largest(region, exchange, n) => {
                let mut l = session.largest(region, exchange, n).await?;
                // Korean preference shares (codes not ending in 0) repeat their company's value.
                l.retain(|s| !s.ends_with(".KS") || s.ends_with("0.KS"));
                l
            }
            List::Fixed(l, _) => l.iter().map(|s| s.to_string()).collect(),
        };
        if list.is_empty() {
            return Err(SourceError::NoData(format!("members of {}", def.label)));
        }
        let mut seen = std::collections::HashSet::new();
        list.retain(|s| seen.insert(s.clone()));
        Ok(list)
    }

    /// Downloads whatever part of a market is due into `s`.
    async fn fill_market(&self, def: &Def, s: &mut Saved, session: &Arc<Session>) -> Result<()> {
        let now = Utc::now().timestamp();
        let own = self.own_list(def);
        let listed = now - s.listed_at < LIST_KEEP && !s.members.is_empty() && s.own == own;
        if !listed {
            let list = self.member_list(def, session).await?;
            // The weights are a refinement: without them, size alone is used.
            if let Some(f) = def.fund {
                if let Ok(h) = session.holdings(f).await {
                    s.known = h.into_iter().map(|(k, w)| (holding_symbol(def.symbol, &k), w)).filter(|(k, _)| list.contains(k)).collect();
                }
            }
            let mut old: HashMap<String, Share> = std::mem::take(&mut s.members).into_iter().map(|m| (m.q.symbol.clone(), m)).collect();
            s.members = list.into_iter().map(|k| old.remove(&k).unwrap_or_else(|| Share { q: ShareQuote { name: k.clone(), symbol: k, ..Default::default() }, ..Default::default() })).collect();
            s.index.q.symbol = def.symbol.into();
            s.listed_at = now;
            s.own = own;
            s.starts_at = 0;
            s.quotes_at = 0;
        }
        let mut symbols: Vec<String> = s.members.iter().map(|m| m.q.symbol.clone()).collect();
        symbols.push(def.symbol.into());
        if now - s.quotes_at >= QUOTES_KEEP {
            let got: HashMap<String, ShareQuote> = session.share_quotes(&symbols).await?.into_iter().map(|q| (q.symbol.clone(), q)).collect();
            if got.is_empty() {
                return Err(anyhow!("Yahoo sent no prices"));
            }
            for m in s.members.iter_mut().chain([&mut s.index]) {
                if let Some(q) = got.get(&m.q.symbol) {
                    m.q = q.clone();
                }
            }
            // Members Yahoo doesn't know (delisted or renamed) can't be shown.
            s.members.retain(|m| m.q.price.is_some());
            s.quotes_at = now;
        }
        let last = s.members.iter().filter_map(|m| m.q.time).max().unwrap_or(now);
        // Also when a new trading day has begun since.
        if now - s.starts_at >= STARTS_KEEP || s.hist.weeks.is_empty() || last - s.starts_from > 18 * 3_600 {
            let (daily, weekly) = self.closes(&symbols).await?;
            for m in s.members.iter_mut().chain([&mut s.index]) {
                let get = |c: &Closes| c.get(&m.q.symbol).cloned().unwrap_or_default();
                let (a, b) = (get(&daily), get(&weekly));
                if !a.is_empty() || !b.is_empty() {
                    m.starts = start_closes(last, &a, &b);
                }
            }
            // Yahoo has almost no daily closes for some indices; the app's own history does.
            if daily.get(def.symbol).is_none_or(|c| c.len() < 30) {
                let own: Vec<(i64, f64)> = self.daily_closes(def.symbol, 2_000).into_iter().map(|(day, c)| (day * 86_400, c)).collect();
                s.index.starts = start_closes(last, &own, &[]);
            }
            if def.symbol == "^NZ50" {
                let then = |k: &str| daily.get(k).filter(|c| c.first().is_some_and(|b| b.0 <= NZX50_WEIGHTS_AT)).or(weekly.get(k)).and_then(|c| close_at(c, NZX50_WEIGHTS_AT));
                let price = |k: &str| s.members.iter().find(|m| m.q.symbol == k).and_then(|m| m.q.price);
                s.known = moved_on(NZX50_WEIGHTS, |k| Some(price(k)? / then(k)?));
            }
            s.hist = weekly_history(def, s, &daily, last);
            s.starts_at = now;
            s.starts_from = last;
        }
        Ok(())
    }

    /// Brings a market up to date and saves it. Returns what is saved with any error.
    pub(crate) async fn update_market(&self, def: &Def) -> (Option<Saved>, Option<String>) {
        let _one = self.markets.lock().await;
        let mut s = self.saved_market(def.symbol).unwrap_or_default();
        let mut error = None;
        // Twice: Yahoo's sign-in runs out now and then, and a fresh one fixes it.
        for _ in 0..2 {
            let Some(session) = self.yahoo_session().await else {
                error = Some("Yahoo didn't answer. It will be tried again.".to_string());
                break;
            };
            let failed = self.fill_market(def, &mut s, &session).await.err();
            error = failed.as_ref().map(|e| e.to_string());
            if !failed.is_some_and(|e| signed_out(&e)) {
                break;
            }
            *self.session.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        // A half-filled first download isn't worth showing, but what did arrive is kept.
        let ready = s.quotes_at > 0 && !s.members.is_empty();
        if ready {
            if let Ok(j) = serde_json::to_string(&s) {
                let _ = self.store().put_blob(&format!("mk:{}", def.symbol), Utc::now().timestamp(), &j);
            }
        }
        (ready.then_some(s), error)
    }

    /// An index taken apart over a period.
    pub async fn market_view(&self, symbol: &str, period: &str) -> Result<MarketView> {
        let def = def_for(symbol).ok_or_else(|| anyhow!("There is no member list for {symbol}. Try {}.", DEFS.iter().map(|x| x.label).collect::<Vec<_>>().join(", ")))?;
        match self.update_market(def).await {
            (Some(s), error) => {
                // Fetched at most twice a day.
                self.sync_usd().await;
                let (mut v, rates) = (view(def, &s, period, error), self.usd_rates());
                v.members.iter_mut().zip(&s.members).for_each(|(r, m)| r.growth_year = crate::finder::year_growth(&m.q, &rates));
                Ok(v)
            }
            (None, e) => Err(anyhow!("{}: {}", def.label, e.unwrap_or_else(|| "nothing downloaded".into()))),
        }
    }

    async fn update_private(&self) -> (Option<(i64, Vec<SavedPrivate>)>, Option<String>) {
        let _one = self.markets.lock().await;
        let saved = self.saved_private();
        let now = Utc::now().timestamp();
        if saved.as_ref().is_some_and(|(at, _)| now - at < STARTS_KEEP) {
            return (saved, None);
        }
        let Some(session) = self.yahoo_session().await else { return (saved, Some("Yahoo didn't answer. It will be tried again.".into())) };
        let fetch = async {
            let list = session.private_companies().await?;
            let symbols: Vec<String> = list.iter().map(|c| c.symbol.clone()).collect();
            let (daily, weekly) = self.closes(&symbols).await?;
            let last = daily.values().filter_map(|c| c.last()).map(|b| b.0).max().unwrap_or(now);
            Ok::<_, anyhow::Error>(
                list.into_iter()
                    .map(|c| {
                        let get = |m: &Closes| m.get(&c.symbol).cloned().unwrap_or_default();
                        let (a, b) = (get(&daily), get(&weekly));
                        let mut starts = start_closes(last, &a, &b);
                        starts[0] = a.len().checked_sub(2).map(|i| a[i].1);
                        SavedPrivate { c, starts }
                    })
                    .collect::<Vec<_>>(),
            )
        };
        match fetch.await {
            Ok(list) if !list.is_empty() => {
                if let Ok(j) = serde_json::to_string(&list) {
                    let _ = self.store().put_blob("mk:private", now, &j);
                }
                (Some((now, list)), None)
            }
            Ok(_) => (saved, Some("Yahoo sent no private companies".into())),
            Err(e) => {
                if signed_out(&e) {
                    *self.session.lock().unwrap_or_else(|e| e.into_inner()) = None;
                }
                (saved, Some(e.to_string()))
            }
        }
    }

    /// Private companies with estimated share prices, grouped under the share-market sectors.
    pub async fn private_market(&self, period: &str) -> PrivateView {
        match self.update_private().await {
            (Some((at, list)), error) => private_view(&list, period, at, error),
            (None, error) => PrivateView { error, ..Default::default() },
        }
    }

    /// Every downloaded market's sector moves over a period (nothing is fetched).
    pub fn sector_grid(&self, period: &str) -> Vec<GridRow> {
        let p = period_index(period);
        DEFS.iter()
            .filter(|def| !US_PARTS.contains(&def.symbol))
            .filter_map(|def| {
                let s = self.saved_market(def.symbol)?;
                let (b, _) = analyse(def, &s, p);
                Some(GridRow {
                    symbol: def.symbol.into(),
                    label: def.label.into(),
                    change: change_of(&s.index, p),
                    sectors: b.sectors.into_iter().map(|x| (x.sector, x.change)).collect(),
                    quotes_at: s.quotes_at,
                })
            })
            .collect()
    }

    /// Background download of the main markets and private companies, when their period start
    /// prices are due. Returns how many were brought up to date.
    pub async fn sync_markets(&self) -> usize {
        let now = Utc::now().timestamp();
        let mut n = 0;
        for symbol in KEEP_FRESH {
            if self.saved_market(symbol).is_some_and(|s| now - s.starts_at < STARTS_KEEP && !s.hist.weeks.is_empty()) {
                continue;
            }
            if let Some(def) = def_for(symbol) {
                n += usize::from(self.update_market(def).await.1.is_none());
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            }
        }
        if self.saved_private().is_none_or(|(at, _)| now - at >= STARTS_KEEP) {
            n += usize::from(self.update_private().await.1.is_none());
        }
        n += usize::from(self.sync_usd().await);
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made-up companies and figures.
    fn share(symbol: &str, name: &str, sector: &str, price: f64, before: f64, cap: f64) -> Share {
        Share {
            q: ShareQuote { symbol: symbol.into(), name: name.into(), sector: Some(sector.into()), price: Some(price), prev_close: Some(before), market_cap: Some(cap), currency: Some("NZD".into()), ..Default::default() },
            starts: [None, Some(before), None, None, None, None, None, None, None],
        }
    }

    fn sample() -> Saved {
        Saved {
            index: share("^GSPC", "Index", "", 110.0, 100.0, 0.0),
            members: vec![
                share("ZZZA", "Example A", "Energy", 12.0, 10.0, 120.0),
                share("ZZZB", "Two Classes", "Utilities", 9.0, 10.0, 90.0),
                share("ZZZC", "Two Classes", "Utilities", 9.0, 10.0, 90.0),
            ],
            quotes_at: 1,
            ..Default::default()
        }
    }

    #[test]
    fn a_market_adds_up() {
        let def = def_for("ES=F").unwrap();
        assert_eq!(def.symbol, "^GSPC");
        let v = view(def, &sample(), "1W", None);
        // The two classes are one company worth 90, not two.
        assert!((v.members[0].weight - 120.0 / 210.0).abs() < 1e-9);
        assert!((v.total.value - 210.0).abs() < 1e-9);
        // From 100 + 100 to 120 + 90.
        assert!((v.total.change.unwrap() - 0.05).abs() < 1e-9);
        assert!((v.index_change.unwrap() - 0.10).abs() < 1e-9);
        assert_eq!(v.sectors.iter().map(|s| s.sector.as_str()).collect::<Vec<_>>(), ["Energy", "Utilities"]);
        // No price five years ago: no move to show, and no crash.
        let v = view(def, &sample(), "5Y", None);
        assert_eq!((v.total.change, v.members[0].change), (None, None));
    }

    #[test]
    fn the_dow_goes_by_price() {
        let v = view(def_for("^DJI").unwrap(), &sample(), "1D", None);
        assert!((v.members[0].weight - 12.0 / 30.0).abs() < 1e-9);
    }

    #[test]
    fn old_fund_weights_move_with_prices() {
        let w = moved_on(&[("ZZZA", 60.0), ("ZZZB", 20.0), ("GONE", 5.0)], |s| match s {
            "ZZZA" => Some(1.0),
            "ZZZB" => Some(2.0),
            _ => None,
        });
        assert_eq!(w.len(), 2);
        // The two still make up 80% together; B's share of it has grown from a quarter to 40%.
        assert!((w.iter().map(|x| x.1).sum::<f64>() - 0.8).abs() < 1e-9);
        assert!((w[1].1 - 0.8 * 40.0 / 100.0).abs() < 1e-9);
        assert!(moved_on(&[("GONE", 5.0)], |_| None).is_empty());
    }

    #[test]
    fn fund_holdings_match_index_members() {
        assert_eq!(holding_symbol("^HSI", "00939"), "0939.HK");
        assert_eq!(holding_symbol("^HSI", "0700.HK"), "0700.HK");
        assert_eq!(holding_symbol("^GDAXI", "AIR.PA"), "AIR.DE");
        assert_eq!(holding_symbol("^STOXX50E", "AIR.PA"), "AIR.PA");
    }

    #[test]
    fn built_in_lists_are_sound() {
        for l in [NZX50, STOXX50] {
            assert_eq!(l.len(), 50);
            let mut u = l.to_vec();
            u.sort_unstable();
            u.dedup();
            assert_eq!(u.len(), 50);
        }
        assert!(NZX50_WEIGHTS.iter().all(|(s, _)| NZX50.contains(s)));
        assert!(def_for("^VIX").is_none());
        assert!(KEEP_FRESH.iter().all(|s| def_for(s).is_some()));
    }

    #[test]
    fn private_companies_group_by_sector() {
        let p = |s: &str, biz: &str, price: f64, start: Option<f64>, v: f64| SavedPrivate {
            c: PrivateCompany { symbol: s.into(), name: s.into(), business: biz.into(), price: Some(price), valuation: Some(v), ..Default::default() },
            starts: [None, None, None, None, None, None, start, None, None],
        };
        let v = private_view(&[p("ZZZA.PVT", "Software", 2.0, Some(1.0), 200.0), p("ZZZB.PVT", "Hardware", 1.0, Some(1.0), 100.0), p("ZZZC.PVT", "Energy", 1.0, None, 50.0)], "1Y", 5, None);
        let tech = v.sectors.iter().find(|s| s.sector == "Technology").unwrap();
        assert_eq!((tech.count, tech.value), (2, 300.0));
        // From 100 + 100 to 200 + 100.
        assert!((tech.change.unwrap() - 0.5).abs() < 1e-9);
        assert_eq!(v.sectors.iter().find(|s| s.sector == "Energy").unwrap().change, None);
    }

    /// Asks the real Yahoo for real markets. Run by hand:
    /// `cargo test -p mm-service live_markets -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn live_markets() {
        let svc = Service::with_store(mm_store::Store::open_in_memory().unwrap(), std::env::temp_dir());
        let which = std::env::var("MM_LIVE").unwrap_or_else(|_| "^NZ50,^DJI".into());
        for symbol in which.split(',') {
            let t = std::time::Instant::now();
            for p in ["1D", "1M", "1Y", "5Y"] {
                match svc.market_view(symbol, p).await {
                    Ok(v) => {
                        println!("{symbol} {p}: {} members, index {:?}, members {:?}, average {:?}, known {}, {:?}, {:?}", v.members.len(), v.index_change, v.total.change, v.average, v.members.iter().filter(|m| m.weight_known).count(), t.elapsed(), v.error);
                        if p == "1Y" {
                            let mut m: Vec<_> = v.members.iter().collect();
                            m.sort_by(|a, b| b.weight.total_cmp(&a.weight));
                            for x in m.iter().take(12) {
                                println!("   {} {:.2}% {:?} {:?} {:?}", x.symbol, x.weight * 100.0, x.change, x.contribution, x.value);
                            }
                            for s in &v.sectors {
                                println!("   = {} n{} w{:.3} {:?} {:.3e}", s.sector, s.count, s.weight, s.change, s.value);
                            }
                            println!("   no start price: {:?}", v.members.iter().filter(|m| m.change.is_none()).map(|m| &m.symbol).collect::<Vec<_>>());
                        }
                    }
                    Err(e) => println!("{symbol}: {e}"),
                }
            }
        }
        let p = svc.private_market("1Y").await;
        println!("private: {} {:?} {:?}", p.companies.len(), p.total, p.error);
        for s in &p.sectors {
            println!("   = {} n{} {:?} {:.3e}", s.sector, s.count, s.change, s.value);
        }
        println!("grid rows: {}", svc.sector_grid("1M").len());
    }
}
