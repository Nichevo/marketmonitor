//! Yahoo's economic calendar: results, the figures before them and their revisions, for the
//! releases this app shows. Yahoo writes short names without units ("Initial Jobless Clm", 205),
//! so each release is listed here with its plain title, its unit and how much it matters. Titles
//! are ForexFactory's where it has the release too, so that the two become one line: the result
//! from Yahoo, the forecast from ForexFactory. A release that is not listed is left out.

use crate::calendar::{nz_date, Event, Kind};
use chrono::Timelike;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// The name these events are saved under.
pub const SOURCE: &str = "yahoo calendar";

/// One line of the calendar as Yahoo sends it.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub country: String,
    pub name: String,
    pub at: i64,
    /// What it is for: "Nov", "Q3".
    pub period: Option<String>,
    pub actual: Option<String>,
    /// The figure before, as it stands now.
    pub previous: Option<String>,
    /// The figure before as it was first published, when it has been changed since.
    pub first: Option<String>,
}

/// How a figure is written.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Unit {
    /// Yahoo's figure times this is what is shown.
    scale: f64,
    suffix: &'static str,
}

fn unit(code: &str) -> Unit {
    let (scale, suffix) = match code {
        "%" => (1.0, "%"),
        "K" => (1.0, "K"),
        "M" => (1.0, "M"),
        "B" => (1.0, "B"),
        // Given in millions, usually written in thousands.
        "M>K" => (1000.0, "K"),
        _ => (1.0, ""),
    };
    Unit { scale, suffix }
}

struct Known {
    title: &'static str,
    unit: Unit,
    /// 1 low, 2 medium, 3 high; rate decisions are always 3.
    impact: u8,
    rates: bool,
}

/// Country, then one release a line: Yahoo's name | title | unit | importance (R: rate decision).
const LIST: &[(&str, &str)] = &[
    ("NZ", "Cash Rate|Official Cash Rate|%|R
        CPI QQ|CPI q/q|%|3
        CPI YY|CPI y/y|%|3
        GDP Prod Based QQ, SA|GDP q/q|%|3
        GDP Prod Based YY, SA|GDP y/y|%|1
        HLFS Unemployment Rate|Unemployment Rate|%|3
        HLFS Job Growth QQ|Employment Change q/q|%|3
        Labour Cost Index QQ|Labor Cost Index q/q|%|1
        Retail Sales Volumes QQ|Retail Sales q/q|%|2
        Trade Balance|Trade Balance|M|2
        Current Account - Qtrly|Current Account|B|2
        ANZ Business Outlook|ANZ Business Confidence||2
        NZIER Confidence|NZIER Business Confidence||2
        Manufacturing PMI|BusinessNZ Manufacturing Index||2
        Elec Card Retail Sale MM|Electronic Card Retail Sales m/m|%|2
        Building Consents|Building Consents m/m|%|1
        Food Price Index|FPI m/m|%|1
        Westpac Consumer Survey|Westpac Consumer Sentiment||1
        Terms of Trade QQ|Overseas Trade Index q/q|%|1"),
    ("AU", "RBA Cash Rate|Cash Rate|%|R
        CPI QQ|CPI q/q|%|3
        CPI YY|CPI y/y|%|3
        ABS Trimmed Mean CPI QQ|Trimmed Mean CPI q/q|%|3
        ABS Trimmed Mean CPI YY|Trimmed Mean CPI y/y|%|2
        Employment Change SA|Employment Change|K|3
        Unemployment Rate|Unemployment Rate|%|3
        Real GDP QQ SA|GDP q/q|%|3
        Real GDP YY SA|GDP y/y|%|2
        Wage Price Index QQ|Wage Price Index q/q|%|2
        Retail Sales MM|Retail Sales m/m|%|2
        NAB Business Confidence|NAB Business Confidence||2
        Consumer Sentiment|Westpac Consumer Sentiment|%|1
        Building Approvals|Building Approvals m/m|%|1
        Capital Expenditure|Private Capital Expenditure q/q|%|2
        Construction Work Done|Construction Work Done q/q|%|1
        Current Account Balance SA|Current Account|B|1
        Gross Company Profits|Company Operating Profits q/q|%|1
        Private Sector Credit|Private Sector Credit m/m|%|1"),
    ("US", "FOMC Decision Fed Funds Tgt Rate|Federal Funds Rate|%|R
        CPI MM, SA|CPI m/m|%|3
        CPI YY, NSA|CPI y/y|%|3
        Core CPI MM, SA|Core CPI m/m|%|3
        Core CPI YY, NSA|Core CPI y/y|%|2
        Non-Farm Payrolls|Non-Farm Employment Change|K|3
        Unemployment Rate|Unemployment Rate|%|3
        Average Earnings MM|Average Hourly Earnings m/m|%|3
        GDP Advance|Advance GDP q/q|%|3
        GDP 2nd Estimate|Prelim GDP q/q|%|3
        GDP Final|Final GDP q/q|%|3
        GDP Deflator Advance|Advance GDP Price Index q/q|%|2
        GDP Deflator Prelim|Prelim GDP Price Index q/q|%|2
        GDP Deflator Final|Final GDP Price Index q/q|%|2
        Core PCE Price Index MM|Core PCE Price Index m/m|%|3
        Core PCE Price Index YY|Core PCE Price Index y/y|%|2
        PCE Price Index YY|PCE Price Index y/y|%|2
        PPI Final Demand MM|PPI m/m|%|2
        PPI exFood/Energy MM|Core PPI m/m|%|2
        Retail Sales MM|Retail Sales m/m|%|3
        Retail Sales Ex-Autos MM|Core Retail Sales m/m|%|2
        ISM Manufacturing PMI|ISM Manufacturing PMI||3
        ISM N-Mfg PMI|ISM Services PMI||3
        ISM Mfg Prices Paid|ISM Manufacturing Prices||2
        ADP National Employment|ADP Non-Farm Employment Change|K|2
        JOLTS Job Openings|JOLTS Job Openings|M|2
        Initial Jobless Clm|Unemployment Claims|K|2
        Consumer Confidence|CB Consumer Confidence||2
        U Mich Sentiment Prelim|Prelim UoM Consumer Sentiment||2
        U Mich Sentiment Final|Revised UoM Consumer Sentiment||2
        U Mich 1Yr Inf Prelim|Prelim UoM Inflation Expectations|%|2
        U Mich 1Yr Inf Final|Revised UoM Inflation Expectations|%|2
        Durable Goods|Durable Goods Orders m/m|%|2
        Durables Ex-Transport|Core Durable Goods Orders m/m|%|2
        New Home Sales-Units|New Home Sales|M>K|2
        Existing Home Sales|Existing Home Sales|M|2
        Pending Sales Change MM|Pending Home Sales m/m|%|2
        Building Permits: Number|Building Permits|M|2
        Housing Starts Number|Housing Starts|M|1
        NY Fed Manufacturing|Empire State Manufacturing Index||2
        Philly Fed Business Indx|Philly Fed Manufacturing Index||2
        Personal Income MM|Personal Income m/m|%|1
        Consumption, Adjusted MM|Personal Spending m/m|%|1
        Industrial Production MM|Industrial Production m/m|%|1
        Capacity Utilization SA|Capacity Utilization Rate|%|1
        Rich Fed Comp. Index|Richmond Manufacturing Index||1
        Chicago PMI|Chicago PMI||1
        NAHB Housing Market Indx|NAHB Housing Market Index||1
        NFIB Business Optimism Idx|NFIB Small Business Index||1
        Import Prices MM|Import Prices m/m|%|1
        Business Inventories MM|Business Inventories m/m|%|1
        Factory Orders MM|Factory Orders m/m|%|1
        Construction Spending MM|Construction Spending m/m|%|1
        Leading Index Chg MM|CB Leading Index m/m|%|1
        International Trade $|Trade Balance|B|1
        Current Account|Current Account|B|1
        CaseShiller 20 YY NSA|S&P/CS Composite-20 HPI y/y|%|1
        Monthly Home Price MM|HPI m/m|%|1
        Consumer Credit|Consumer Credit m/m|B|1
        Productivity Prelim|Prelim Nonfarm Productivity q/q|%|1
        Productivity Revised|Revised Nonfarm Productivity q/q|%|1
        Unit Labor Costs Prelim|Prelim Unit Labor Costs q/q|%|1
        Unit Labor Costs Revised|Revised Unit Labor Costs q/q|%|1
        Federal Budget,$|Federal Budget Balance|B|1
        EIA Wkly Crude Stk|Crude Oil Inventories|M|1
        EIA-Nat Gas Chg Bcf|Natural Gas Storage|B|1"),
    ("EU", "ECB Refinancing Rate|Main Refinancing Rate|%|R
        HICP Flash YY|CPI Flash Estimate y/y|%|3
        HICP-X F,E,A&T Flash YY|Core CPI Flash Estimate y/y|%|3
        HICP Final YY|Final CPI y/y|%|1
        HICP-X F,E,A&T Final YY|Final Core CPI y/y|%|1
        GDP Flash Prelim QQ|Prelim Flash GDP q/q|%|3
        GDP Flash QQ|Flash GDP q/q|%|2
        GDP Revised QQ|Revised GDP q/q|%|1
        Unemployment Rate|Unemployment Rate|%|2
        Retail Sales MM|Retail Sales m/m|%|1
        Industrial Production MM|Industrial Production m/m|%|1
        Producer Prices MM|PPI m/m|%|1
        Consumer Confid. Flash|Consumer Confidence||1
        Sentix Index|Sentix Investor Confidence||1
        Money-M3 Annual Grwth|M3 Money Supply y/y|%|1
        Current Account SA, EUR|Current Account|B|1
        Employment Final QQ|Final Employment Change q/q|%|1"),
    ("GB", "BOE Bank Rate|Official Bank Rate|%|R
        CPI YY|CPI y/y|%|3
        Core CPI YY|Core CPI y/y|%|2
        CPI Core YY|Core CPI y/y|%|2
        GDP Estimate MM|GDP m/m|%|3
        GDP Prelim QQ|Prelim GDP q/q|%|3
        GDP QQ|Final GDP q/q|%|2
        ILO Unemployment Rate|Unemployment Rate|%|3
        Claimant Count Unem Chng|Claimant Count Change|K|2
        Avg Wk Earnings 3M YY|Average Earnings Index 3m/y|%|2
        Retail Sales MM|Retail Sales m/m|%|2
        RPI YY|RPI y/y|%|1
        PPI Input Prices MM NSA|PPI Input m/m|%|1
        PPI Output Prices MM NSA|PPI Output m/m|%|1
        Goods Trade Balance GBP|Goods Trade Balance|B|1
        Current Acc GBP|Current Account|B|1
        Industrial Output MM|Industrial Production m/m|%|1
        Manufacturing Output MM|Manufacturing Production m/m|%|1
        Construction O/P Vol MM|Construction Output m/m|%|1
        GfK/NIM Consumer Confidence|GfK Consumer Confidence||1
        CBI Distributive Trades|CBI Realized Sales||1
        CBI Trends - Orders|CBI Industrial Order Expectations||1
        Nationwide house price mm|Nationwide HPI m/m|%|1
        Mortgage Approvals|Mortgage Approvals|K|1
        BRC Retail Sales YY|BRC Retail Sales Monitor y/y|%|1
        RICS Housing Survey|RICS House Price Balance|%|1"),
    ("JP", "BOJ Rate Decision|BOJ Policy Rate|%|R
        JP BOJ Rate Decision|BOJ Policy Rate|%|R
        CPI Tokyo Ex fresh food YY|Tokyo Core CPI y/y|%|2
        CPI, Core Nationwide YY|National Core CPI y/y|%|2
        GDP QQ|Prelim GDP q/q|%|3
        GDP Revised QQ|Final GDP q/q|%|2
        Unemployment Rate|Unemployment Rate|%|2
        Tankan Big Mf Idx|Tankan Manufacturing Index||2
        Tankan Big Non-Mf Idx|Tankan Non-Manufacturing Index||2
        Exports YY|Exports y/y|%|2
        All Household Spending YY|Household Spending y/y|%|1
        Retail Sales YY|Retail Sales y/y|%|1
        Industrial O/P Prelim MM SA|Prelim Industrial Production m/m|%|1
        Industrial O/P Rev MM SA|Revised Industrial Production m/m|%|1
        Machinery Orders MM|Core Machinery Orders m/m|%|1
        Corp Goods Price YY|PPI y/y|%|1
        Housing Starts YY|Housing Starts y/y|%|1
        Consumer Confid. Index|Consumer Confidence||1
        Economy Watchers Poll SA|Economy Watchers Sentiment||1
        Bank Lending YY|Bank Lending y/y|%|1"),
    ("CN", "GDP YY|GDP q/y|%|3
        CPI YY|CPI y/y|%|3
        PPI YY|PPI y/y|%|2
        NBS Manufacturing PMI|Manufacturing PMI||3
        NBS Non-Mfg PMI|Non-Manufacturing PMI||2
        Industrial Output YY|Industrial Production y/y|%|2
        Retail Sales YY|Retail Sales y/y|%|2
        Urban Investment (YTD)YY|Fixed Asset Investment ytd/y|%|2
        Exports YY|Exports y/y (US dollars)|%|2
        Imports YY|Imports y/y (US dollars)|%|1
        Trade Balance USD|USD-Denominated Trade Balance|B|2
        China House Prices YY|New Home Prices y/y|%|2
        New Yuan Loans|New Loans|B|1
        M2 Money Supply YY|M2 Money Supply y/y|%|1
        FDI (YTD)|Foreign Direct Investment ytd/y|%|1"),
    ("CA", "BoC Rate Decision|Overnight Rate|%|R
        CPI Inflation MM|CPI m/m|%|3
        CPI Inflation YY|CPI y/y|%|2
        Employment Change|Employment Change|K|3
        Unemployment Rate|Unemployment Rate|%|3
        GDP MM|GDP m/m|%|3
        Retail Sales MM|Retail Sales m/m|%|2
        Retail Sales Ex-Autos MM|Core Retail Sales m/m|%|1
        Ivey PMI SA|Ivey PMI||2
        Trade Balance C$|Trade Balance|B|1
        Current Account C$|Current Account|B|1
        Building Permits MM|Building Permits m/m|%|1
        Manufacturing Sales MM|Manufacturing Sales m/m|%|1
        Wholesale Trade MM|Wholesale Sales m/m|%|1
        New Housing Price Index|NHPI m/m|%|1
        Producer Prices MM|IPPI m/m|%|1
        Raw Materials Prices MM|RMPI m/m|%|1
        House Starts, Annualized|Housing Starts|K|1"),
    ("CH", "SNB Policy Rate|SNB Policy Rate|%|R
        CPI MM|CPI m/m|%|3
        CPI YY|CPI y/y|%|2
        GDP QQ|GDP q/q|%|2
        Unemployment Rate Adj|Unemployment Rate|%|2
        KOF Indicator|KOF Economic Barometer||1
        Manufacturing PMI|Manufacturing PMI||1
        Producer/Import Price MM|PPI m/m|%|1
        Retail Sales YY|Retail Sales y/y|%|1
        Investor Sentiment|UBS Economic Expectations||1"),
    ("DE", "CPI Prelim YY|Prelim CPI y/y|%|3
        CPI Prelim MM|Prelim CPI m/m|%|2
        CPI Final YY|Final CPI y/y|%|1
        GDP Flash QQ SA|Prelim GDP q/q|%|3
        GDP Detailed QQ SA|Final GDP q/q|%|2
        Unemployment Chg SA|Unemployment Change|K|2
        Unemployment Rate SA|Unemployment Rate|%|3
        Ifo Business Climate New|ifo Business Climate||2
        Ifo Business Climate|ifo Business Climate||2
        ZEW Economic Sentiment|ZEW Economic Sentiment||2
        Industrial Output MM|Industrial Production m/m|%|2
        Industrial Orders MM|Factory Orders m/m|%|2
        Retail Sales MM Real|Retail Sales m/m|%|1
        Trade Balance, EUR, SA|Trade Balance|B|1
        GfK/NIM Consumer Sentiment|GfK Consumer Climate||1
        Producer Prices MM|PPI m/m|%|1
        Import Prices MM|Import Prices m/m|%|1
        Wholesale Price Index MM|WPI m/m|%|1"),
    ("FR", "CPI (EU Norm) Prelim YY|Prelim HICP y/y|%|3
        CPI Prelim MM NSA|Prelim CPI m/m|%|2
        CPI (EU Norm) Final YY|Final HICP y/y|%|1
        GDP Preliminary QQ|Flash GDP q/q|%|3
        GDP Final QQ|Final GDP q/q|%|2
        ILO Unemployment Rate|Unemployment Rate|%|3
        Industrial Output MM|Industrial Production m/m|%|1
        Consumer Spending MM|Consumer Spending m/m|%|1
        Trade Balance, EUR, SA|Trade Balance|B|1
        Business Climate Mfg|Business Climate (manufacturing)||1"),
    ("IT", "Consumer Price Prelim YY|Prelim CPI y/y|%|3
        Consumer Price Prelim MM|Prelim CPI m/m|%|2
        GDP Prelim QQ|Prelim GDP q/q|%|3
        GDP Final QQ|Final GDP q/q|%|2
        Unemployment Rate|Monthly Unemployment Rate|%|2
        Industrial Output MM SA|Industrial Production m/m|%|1
        Retail Sales SA MM|Retail Sales m/m|%|1
        Global Trade Balance|Trade Balance|B|1"),
    ("ES", "CPI YY Flash NSA|Flash CPI y/y|%|3
        HICP Flash YY|Flash HICP y/y|%|2
        GDP Flash QQ|Flash GDP q/q|%|3
        GDP Final QQ|Final GDP q/q|%|2
        Unemployment Rate|Unemployment Rate|%|3
        Retail Sales YY|Retail Sales y/y|%|1"),
    ("NL", "CPI YY NSA|CPI y/y|%|3
        GDP Prelim SA QQ|Prelim GDP q/q|%|3
        GDP Final SA QQ|Final GDP q/q|%|2
        Unem Rate Monthly SA|Unemployment Rate|%|2"),
    ("SE", "Riksbank Rate|Riksbank Policy Rate|%|R
        CPIF YY|CPIF y/y|%|3
        CPI YY|CPI y/y|%|2
        GDP QQ|GDP q/q|%|3
        Unemployment Rate|Unemployment Rate|%|2"),
    ("NO", "Key Policy Rate|Norges Bank Policy Rate|%|R
        Consumer Price Index YY|CPI y/y|%|3
        Core Inflation YY|Core CPI y/y|%|2
        GDP Growth Mainland|Mainland GDP q/q|%|3
        Labour Force Survey SA|Unemployment Rate|%|2"),
    ("PL", "NBP Base Rate|Poland's Policy Rate|%|R
        CPI Flash YY|Flash CPI y/y|%|3
        CPI Final YY|Final CPI y/y|%|2
        GDP Flash YY|Flash GDP y/y|%|3
        Unemployment Rate|Unemployment Rate|%|2"),
    ("TR", "CBT Weekly Repo Rate|Turkey's Policy Rate|%|R
        CPI YY|CPI y/y|%|3
        GDP Quarterly YY|GDP y/y|%|3"),
    ("KR", "Bank of Korea Base Rate|Bank of Korea Base Rate|%|R
        CPI Growth YY|CPI y/y|%|3
        GDP Growth QQ Advance|Advance GDP q/q|%|3
        GDP Growth QQ Revised|Revised GDP q/q|%|2
        Export Growth Prelim|Exports y/y|%|3
        Industrial Output YY|Industrial Production y/y|%|2
        Unemployment Rate|Unemployment Rate|%|2"),
    ("IN", "Repo Rate|Reserve Bank of India Repo Rate|%|R
        CPI Inflation YY|CPI y/y|%|3
        GDP Quarterly YY|GDP y/y|%|3
        WPI Inflation YY|WPI y/y|%|2
        Industrial Output YY|Industrial Production y/y|%|2
        Trade Def Govt -USD|Trade Deficit (US dollars)|B|2"),
    ("TW", "Discount Rate|Taiwan's Discount Rate|%|R
        CPI YY NSA|CPI y/y|%|3
        GDP YY Prelim|Prelim GDP y/y|%|3
        GDP YY Revised|Revised GDP y/y|%|2
        Export Orders YY|Export Orders y/y|%|3
        Industrial Output YY|Industrial Production y/y|%|2
        Jobless Rate|Unemployment Rate|%|2"),
    ("SG", "Consumer Price Index YY|CPI y/y|%|3
        GDP Advance YY|Advance GDP y/y|%|3
        GDP Final YY|Final GDP y/y|%|2
        Non-Oil Exports YY|Non-Oil Exports y/y|%|2"),
    ("HK", "Consumer Price Index|CPI y/y|%|3
        Unemployment Rate|Unemployment Rate|%|2
        Retail Sales YY|Retail Sales y/y|%|2"),
    ("ID", "7-Day Reverse Repo Rate|Bank Indonesia Policy Rate|%|R
        BI Rate|Bank Indonesia Policy Rate|%|R
        Inflation YY|CPI y/y|%|3
        GDP YY|GDP y/y|%|3
        Trade Balance (Bln of $)|Trade Balance (US dollars)|B|2"),
    ("BR", "Selic Interest Rate|Selic Rate|%|R
        IPCA Inflation Index YY|CPI (IPCA) y/y|%|3
        GDP QQ|GDP q/q|%|3
        Unemployment Rate|Unemployment Rate|%|2
        Retail Sales MM|Retail Sales m/m|%|2"),
    ("MX", "Interest Rate|Bank of Mexico Rate|%|R
        12-Month Inflation|CPI y/y|%|3
        GDP QQ Flash|Flash GDP q/q|%|3
        GDP QQ Final|Final GDP q/q|%|2
        Jobless Rate SA|Unemployment Rate|%|2"),
    ("ZA", "Repo Rate|South Africa's Repo Rate|%|R
        CPI YY|CPI y/y|%|3
        GDP QQ|GDP q/q|%|3
        Retail Sales YY|Retail Sales y/y|%|2"),
];

/// Yahoo's name without its stars and stray spaces: "HICP Final YY *" -> "hicp final yy".
fn clean(name: &str) -> String {
    name.replace('*', " ").split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn known() -> &'static HashMap<(&'static str, String), Known> {
    static MAP: OnceLock<HashMap<(&'static str, String), Known>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut m = HashMap::new();
        for (country, lines) in LIST {
            for line in lines.lines() {
                let p: Vec<&'static str> = line.trim().split('|').collect();
                let [name, title, u, impact] = p[..] else { continue };
                let rates = impact == "R";
                m.insert((*country, clean(name)), Known { title, unit: unit(u), impact: if rates { 3 } else { impact.parse().unwrap_or(1) }, rates });
            }
        }
        m
    })
}

/// The countries this calendar is asked for.
pub fn countries() -> Vec<&'static str> {
    LIST.iter().map(|x| x.0).collect()
}

/// Yahoo's bare figure with its unit: "0.51" (millions of homes) -> "510K", "3" (a rate) -> "3.0%".
fn show(raw: &str, u: Unit) -> Option<String> {
    let raw = raw.trim().replace(',', "");
    let v: f64 = raw.parse().ok().filter(|v: &f64| v.is_finite())?;
    let given = raw.split_once('.').map_or(0, |(_, d)| d.len()).min(3);
    let digits = match (u.scale == 1.0, u.suffix) {
        (true, "%") => given.max(1),
        (true, _) => given,
        // The scale took the decimals away.
        (false, _) => 0,
    };
    let text = format!("{:.digits$}", v * u.scale);
    // No "-0.0%".
    let text = if text.trim_start_matches('-').chars().all(|c| c == '0' || c == '.') { text.trim_start_matches('-').to_string() } else { text };
    Some(format!("{text}{}", u.suffix))
}

/// Offices that publish in the morning at midnight in London: a time of 00:00 there is a real one.
fn early(country: &str) -> bool {
    matches!(country, "NZ" | "AU" | "JP" | "CN" | "KR" | "TW" | "SG" | "HK")
}

/// Yahoo's lines as calendar events, the listed releases only. A release whose day is not fixed
/// yet is sent once for every day it could be: those are left out.
pub fn events(rows: &[Release]) -> Vec<Event> {
    let mut days: HashMap<(&str, String, Option<&str>), HashSet<i64>> = HashMap::new();
    for r in rows.iter().filter(|r| r.actual.is_none()) {
        days.entry((&r.country, clean(&r.name), r.period.as_deref())).or_default().insert(r.at.div_euclid(86400));
    }
    let mut out = Vec::new();
    for r in rows {
        let name = clean(&r.name);
        // Weekly figures come without a period, and so on several days.
        let guess = r.actual.is_none() && r.period.is_some() && days.get(&(&r.country, name.clone(), r.period.as_deref())).is_some_and(|d| d.len() > 1);
        let Some((k, _)) = countries().iter().find(|c| **c == r.country).and_then(|c| known().get(&(*c, name)).map(|k| (k, c))) else { continue };
        if guess {
            continue;
        }
        let mut e = Event::new(nz_date(r.at), &r.country, k.title, if k.rates { Kind::Rates } else { Kind::Data }, k.impact, SOURCE);
        let midnight = chrono::DateTime::from_timestamp(r.at, 0).is_some_and(|t| t.num_seconds_from_midnight() == 0);
        if midnight && !early(&r.country) && r.actual.is_none() {
            // A day without a time.
            e.confirmed = false;
        } else {
            e.at = Some(r.at);
        }
        let text = |x: &Option<String>| x.as_deref().and_then(|x| show(x, k.unit));
        e.actual = text(&r.actual);
        e.previous = text(&r.previous);
        e.revised = text(&r.first).filter(|f| e.previous.as_ref().is_some_and(|p| p != f));
        e.period = r.period.clone().filter(|p| p != "N/A");
        out.push(e);
    }
    out
}

/// When an event is, to the second or (without a time) the start of its day.
fn when(e: &Event) -> i64 {
    e.at.unwrap_or_else(|| e.date.and_hms_opt(0, 0, 0).map_or(0, |d| d.and_utc().timestamp()))
}

/// Joins a download of everything between two moments with what is saved around there. Yahoo
/// keeps only the latest result of each release, so results already here stay; other dates inside
/// the window are replaced.
pub fn keep(saved: Vec<Event>, fresh: Vec<Event>, from: i64, to: i64) -> Vec<Event> {
    let mut out: HashMap<String, Event> = fresh.into_iter().map(|e| (e.key(), e)).collect();
    for e in saved {
        let outside = !(from..to).contains(&when(&e));
        if out.get(&e.key()).map_or(outside || e.actual.is_some(), |new| new.actual.is_none() && e.actual.is_some()) {
            out.insert(e.key(), e);
        }
    }
    let mut out: Vec<Event> = out.into_values().collect();
    out.sort_by_key(|e| (e.date, e.at, e.key()));
    out
}

/// Releases that matter, are out, and whose result is still missing: how long to leave between
/// looks for it (seconds). Nothing after a day: it is not coming.
pub fn overdue(events: &[Event], now: i64) -> Option<i64> {
    events
        .iter()
        .filter(|e| e.source == SOURCE && e.actual.is_none() && e.impact >= 2)
        .filter_map(|e| match now - e.at? {
            // Yahoo has most results within a minute or two.
            60..=3600 => Some(240),
            3601..=86_400 => Some(3600),
            _ => None,
        })
        .min()
}

/// How long to sleep before looking again (seconds), `idle` at most: until just after the next
/// release that matters, or until the next look for a late one.
pub fn next_look(events: &[Event], now: i64, idle: i64) -> i64 {
    let next = events.iter().filter(|e| e.source == SOURCE && e.actual.is_none() && e.impact >= 2).filter_map(|e| e.at).filter(|at| *at + 90 > now).map(|at| at + 90 - now).min();
    [next, overdue(events, now)].into_iter().flatten().min().unwrap_or(idle).clamp(30, idle.max(30))
}

/// By how much a result missed what was expected, when that is worth saying: at least the usual
/// miss of its past ones (`past`: what came and what was expected), or without enough of those,
/// a twentieth of what was expected.
pub fn surprise(actual: &str, forecast: &str, past: &[(String, String)]) -> Option<f64> {
    let miss = |a: &str, f: &str| Some(crate::econ::amount(a)? - crate::econ::amount(f)?);
    let by = miss(actual, forecast).filter(|m| m.abs() > 1e-9)?;
    let mut usual: Vec<f64> = past.iter().filter_map(|(a, f)| Some(miss(a, f)?.abs())).collect();
    usual.sort_by(f64::total_cmp);
    let least = if usual.len() >= 5 { usual[usual.len() / 2] } else { crate::econ::amount(forecast)?.abs() * 0.05 };
    // Written with one decimal, a tenth is the smallest there is.
    (by.abs() >= least - 1e-9).then_some(by)
}

/// One release in the history of a figure.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Past {
    pub date: chrono::NaiveDate,
    pub at: Option<i64>,
    pub period: Option<String>,
    /// As first published.
    pub actual: Option<String>,
    pub forecast: Option<String>,
    pub previous: Option<String>,
    /// What the figure was changed to later, when it was.
    pub later: Option<String>,
}

/// The history of one figure from its merged events, oldest first. The figure before the first
/// one is not lost either: it is that event's `previous`.
pub fn history(mut events: Vec<Event>) -> Vec<Past> {
    events.sort_by_key(|e| (e.date, e.at));
    let differ = |a: &str, b: &str| match (crate::econ::amount(a), crate::econ::amount(b)) {
        (Some(x), Some(y)) => (x - y).abs() > 1e-9 * x.abs().max(1.0),
        _ => a != b,
    };
    let mut out = Vec::new();
    for (i, e) in events.iter().enumerate() {
        // The next release says what this one is now.
        let now = events.get(i + 1).filter(|n| (n.date - e.date).num_days() <= 100).and_then(|n| n.previous.clone());
        let later = now.filter(|n| e.actual.as_ref().is_some_and(|a| differ(a, n)));
        out.push(Past { date: e.date, at: e.at, period: e.period.clone(), actual: e.actual.clone(), forecast: e.forecast.clone(), previous: e.previous.clone(), later });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(country: &str, name: &str, at: i64, period: &str, actual: Option<&str>, previous: Option<&str>, first: Option<&str>) -> Release {
        let s = |x: Option<&str>| x.map(str::to_string);
        Release { country: country.into(), name: name.into(), at, period: Some(period.to_string()).filter(|p| !p.is_empty()), actual: s(actual), previous: s(previous), first: s(first) }
    }

    #[test]
    fn a_surprise_is_more_than_the_usual_miss() {
        let past = |m: &[&str]| -> Vec<(String, String)> { m.iter().map(|a| (a.to_string(), "150K".to_string())).collect() };
        assert_eq!(surprise("0.4%", "0.3%", &[]).map(|x| (x * 10.0).round()), Some(1.0));
        assert_eq!(surprise("0.3%", "0.3%", &[]), None);
        assert_eq!(surprise("152K", "150K", &[]), None);
        let p = past(&["160K", "120K", "170K", "145K", "190K"]);
        // Past ones missed by 20K in the middle.
        assert_eq!(surprise("140K", "150K", &p), None);
        assert_eq!(surprise("129K", "150K", &p), Some(-21_000.0));
        assert_eq!(surprise("soon", "150K", &p), None);
    }

    #[test]
    fn every_line_reads() {
        let lines: usize = LIST.iter().map(|x| x.1.lines().count()).sum();
        assert_eq!(known().len(), lines, "a line has the wrong shape, or a name is there twice");
        assert!(known().values().all(|k| !k.title.is_empty() && (1..=3).contains(&k.impact)));
    }

    #[test]
    fn figures_get_their_units() {
        assert_eq!(show("0.3", unit("%")).as_deref(), Some("0.3%"));
        assert_eq!(show("3", unit("%")).as_deref(), Some("3.0%"));
        assert_eq!(show("6.35", unit("%")).as_deref(), Some("6.35%"));
        assert_eq!(show("-0", unit("%")).as_deref(), Some("0.0%"));
        assert_eq!(show("205", unit("K")).as_deref(), Some("205K"));
        assert_eq!(show("0.51", unit("M>K")).as_deref(), Some("510K"));
        assert_eq!(show("77.7", unit("")).as_deref(), Some("77.7"));
        assert_eq!(show("n/a", unit("%")), None);
    }

    #[test]
    fn listed_releases_become_events() {
        // 13:30 UTC on 15 January 2031 is the 16th in New Zealand.
        let at = 1_926_250_200;
        let ev = events(&[
            r("US", "CPI MM, SA", at, "Dec", Some("0.4"), Some("0.2"), Some("0.1")),
            r("US", "Cold Pork Belly Stocks*", at, "Dec", Some("37"), Some("20"), None),
            r("ZZ", "CPI YY", at, "Dec", Some("1"), None, None),
            r("GB", "BOE Bank Rate", at, "Jan", None, Some("4"), None),
        ]);
        assert_eq!(ev.len(), 2);
        assert_eq!((ev[0].title.as_str(), ev[0].actual.as_deref(), ev[0].previous.as_deref(), ev[0].revised.as_deref()), ("CPI m/m", Some("0.4%"), Some("0.2%"), Some("0.1%")));
        assert_eq!((ev[0].date.to_string().as_str(), ev[0].at, ev[0].period.as_deref()), ("2031-01-16", Some(at), Some("Dec")));
        assert_eq!((ev[1].kind, ev[1].impact), (Kind::Rates, 3));
    }

    #[test]
    fn days_not_fixed_yet_are_left_out() {
        let day = 1_926_201_600; // midnight in London
        let ev = events(&[
            r("GB", "Nationwide house price mm*", day, "Dec", None, Some("0.1"), None),
            r("GB", "Nationwide house price mm*", day + 86400, "Dec", None, Some("0.1"), None),
            r("CH", "Retail Sales YY", day, "Nov", None, Some("1"), None),
            r("SG", "GDP Advance YY", day, "Q4", None, Some("1"), None),
            // Weekly: two real ones.
            r("US", "Initial Jobless Clm *", day + 48_600, "", None, Some("205"), None),
            r("US", "Initial Jobless Clm *", day + 7 * 86400 + 48_600, "", None, None, None),
        ]);
        let got: Vec<_> = ev.iter().map(|e| (e.country.as_str(), e.at.is_some(), e.confirmed)).collect();
        assert_eq!(got, [("CH", false, false), ("SG", true, true), ("US", true, true), ("US", true, true)]);
    }

    #[test]
    fn old_results_stay() {
        let at = 1_926_250_200;
        let day = 86400;
        let one = |name: &str, at: i64, actual: Option<&str>| r("US", name, at, "Dec", actual, None, None);
        let old = events(&[one("CPI MM, SA", at - 30 * day, Some("0.2")), one("PPI Final Demand MM", at, Some("0.3")), one("Retail Sales MM", at + day, None), one("Housing Starts Number", at + 9 * day, None)]);
        // The result of one has gone from the list again, one has moved, one is new.
        let fresh = events(&[one("CPI MM, SA", at, Some("0.4")), one("PPI Final Demand MM", at, None), one("Retail Sales MM", at + 2 * day, None)]);
        let all = keep(old, fresh, at - 40 * day, at + 5 * day);
        let got: Vec<_> = all.iter().map(|e| (e.title.as_str(), (e.at.unwrap() - at) / day, e.actual.as_deref())).collect();
        assert_eq!(got, [("CPI m/m", -30, Some("0.2%")), ("CPI m/m", 0, Some("0.4%")), ("PPI m/m", 0, Some("0.3%")), ("Retail Sales m/m", 2, None), ("Housing Starts", 9, None)]);
    }

    #[test]
    fn looks_again_soon_after_a_release() {
        let at = 1_926_250_200;
        let ev = events(&[r("US", "CPI MM, SA", at, "Dec", None, None, None)]);
        assert_eq!(next_look(&ev, at - 600, 1800), 690);
        assert_eq!(next_look(&ev, at - 9000, 1800), 1800);
        assert_eq!((overdue(&ev, at + 30), next_look(&ev, at + 30, 1800)), (None, 60));
        assert_eq!((overdue(&ev, at + 600), next_look(&ev, at + 600, 1800)), (Some(240), 240));
        assert_eq!((overdue(&ev, at + 9000), next_look(&ev, at + 9000, 1800)), (Some(3600), 1800));
        assert_eq!(overdue(&ev, at + 90_000), None);
        let done = events(&[r("US", "CPI MM, SA", at, "Dec", Some("0.1"), None, None)]);
        assert_eq!((overdue(&done, at + 600), next_look(&done, at + 600, 1800)), (None, 1800));
        // One that hardly matters is not chased.
        let small = events(&[r("US", "Chicago PMI", at, "Dec", None, None, None)]);
        assert_eq!(overdue(&small, at + 600), None);
    }

    #[test]
    fn history_shows_what_was_changed_later() {
        let at = 1_926_250_200;
        let month = 30 * 86400;
        let ev = events(&[
            r("US", "New Home Sales-Units", at + month, "Jan", Some("0.51"), Some("0.80"), Some("0.72")),
            r("US", "New Home Sales-Units", at, "Dec", Some("0.72"), Some("0.6"), None),
            r("US", "New Home Sales-Units", at + 2 * month, "Feb", None, Some("0.510"), None),
        ]);
        let h = history(ev);
        let got: Vec<_> = h.iter().map(|p| (p.period.as_deref().unwrap(), p.actual.as_deref(), p.later.as_deref())).collect();
        assert_eq!(got, [("Dec", Some("720K"), Some("800K")), ("Jan", Some("510K"), None), ("Feb", None, None)]);
    }
}
