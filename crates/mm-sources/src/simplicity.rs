//! Unit prices of Simplicity's funds in New Zealand, which Yahoo doesn't have. Simplicity puts a
//! CSV with every price since the start of a fund on its website. A price appears a working day or
//! two after the day that it is of.

use crate::seen::{self, noted};
use crate::yahoo::{Chart, Found, Interval, Meta};
use crate::{Result, SourceError};
use chrono::NaiveDate;
use mm_core::hours::{day_length, day_start};
use mm_core::Bar;

const FILES: &str = "https://d1g0vrcwq8cgqg.cloudfront.net/unit-prices";
const PAGES: &str = "https://simplicity.kiwi";
const NAME: &str = "Simplicity";

pub struct Fund {
    /// Our own: no exchange has these funds.
    pub symbol: &'static str,
    pub name: &'static str,
    file: &'static str,
    page: &'static str,
}

const fn fund(symbol: &'static str, name: &'static str, file: &'static str, page: &'static str) -> Fund {
    Fund { symbol, name, file, page }
}

pub const FUNDS: [Fund; 17] = [
    fund("KS-HIGHGROWTH.SIMP", "Simplicity KiwiSaver High Growth", "highgrowth", "kiwisaver/funds/kiwisaver-high-growth-fund"),
    fund("KS-GROWTH.SIMP", "Simplicity KiwiSaver Growth", "growth", "kiwisaver/funds/kiwisaver-growth-fund"),
    fund("KS-BALANCED.SIMP", "Simplicity KiwiSaver Balanced", "balanced", "kiwisaver/funds/kiwisaver-balanced-fund"),
    fund("KS-CONSERVATIVE.SIMP", "Simplicity KiwiSaver Conservative", "conservative", "kiwisaver/funds/kiwisaver-conservative-fund"),
    fund("KS-DEFAULT.SIMP", "Simplicity KiwiSaver Default", "default", "kiwisaver/funds/kiwisaver-default-fund"),
    fund("KS-DEFENSIVE.SIMP", "Simplicity KiwiSaver Defensive", "defensive", "kiwisaver/funds/kiwisaver-defensive-fund"),
    fund("HIGHGROWTH.SIMP", "Simplicity High Growth", "invhighgrowth", "investment-funds/funds/high-growth-fund"),
    fund("GROWTH.SIMP", "Simplicity Growth", "invgrowth", "investment-funds/funds/growth-fund"),
    fund("BALANCED.SIMP", "Simplicity Balanced", "invbalanced", "investment-funds/funds/balanced-fund"),
    fund("CONSERVATIVE.SIMP", "Simplicity Conservative", "invconservative", "investment-funds/funds/conservative-fund"),
    fund("HOMES-INCOME.SIMP", "Simplicity Homes and Income", "invhomesandincome", "investment-funds/funds/homes-and-income-fund"),
    fund("UNHEDGED-SHARE.SIMP", "Simplicity Unhedged Global Share", "invunhedgedglobalshare", "investment-funds/funds/unhedged-global-share"),
    fund("HEDGED-SHARE.SIMP", "Simplicity Hedged Global Share", "invhedgedglobalshare", "investment-funds/funds/hedged-global-share"),
    fund("HEDGED-BOND.SIMP", "Simplicity Hedged Global Bond", "invhedgedglobalbond", "investment-funds/funds/hedged-global-bond"),
    fund("NZ-SHARE.SIMP", "Simplicity NZ Share", "nzshare", "investment-funds/funds/nz-share"),
    fund("NZ-BOND.SIMP", "Simplicity NZ Bond", "nzbond", "investment-funds/funds/nz-bond"),
    fund("NZ-CASH.SIMP", "Simplicity NZ Cash", "invnzcash", "investment-funds/funds/cash-fund"),
];

pub fn fund_of(symbol: &str) -> Option<&'static Fund> {
    FUNDS.iter().find(|f| f.symbol == symbol)
}

/// The funds with all of these words in their name or symbol. One word has to be Simplicity's own
/// name or the start of a symbol: "growth" alone finds many other things.
pub fn search(query: &str) -> Vec<Found> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let is_ours = |f: &Fund| words.iter().any(|w| w.len() >= 4 && "simplicity".starts_with(w.as_str())) || words.first().is_some_and(|w| w.contains(".simp") && f.symbol.to_lowercase().starts_with(w.as_str()));
    let has = |f: &Fund| words.iter().all(|w| f.name.to_lowercase().contains(w.as_str()) || f.symbol.to_lowercase().contains(w.as_str()));
    FUNDS.iter().filter(|f| is_ours(f) && has(f)).map(|f| Found { symbol: f.symbol.into(), name: f.name.into(), exchange: NAME.into(), kind: "MUTUALFUND".into() }).collect()
}

/// Reads `Date,Price` rows, with dates such as 22-12-2026, into daily bars in order.
fn parse_prices(symbol: &str, csv: &str) -> Result<Vec<Bar>> {
    let mut lines = csv.trim_start_matches('\u{feff}').lines();
    if !lines.next().unwrap_or_default().trim().eq_ignore_ascii_case("date,price") {
        return Err(SourceError::Parse("not a list of unit prices".into()));
    }
    let bar = |line: &str| {
        let (date, price) = line.trim().split_once(',')?;
        let (day, c) = (NaiveDate::parse_from_str(date, "%d-%m-%Y").ok()?, price.parse::<f64>().ok()?);
        // Midnight UTC is on the same date in New Zealand.
        let t = day_start(symbol, day.and_hms_opt(0, 0, 0)?.and_utc().timestamp());
        (c.is_finite() && c > 0.0).then(|| Bar::new(t, c, c, c, c, 0.0))
    };
    let mut bars: Vec<Bar> = lines.filter_map(bar).collect();
    bars.sort_by_key(|b| b.t);
    match bars.is_empty() {
        true => Err(SourceError::Parse("a list without unit prices".into())),
        false => Ok(bars),
    }
}

/// Where the page of a fund says that its prices are, in case they moved.
fn link_in(page: &str) -> Option<String> {
    let links = page.split("href=\"").skip(1).filter_map(|x| x.split('"').next());
    links.filter(|l| l.starts_with("https://") && l.ends_with(".csv") && !l.contains(char::is_whitespace)).map(str::to_string).next()
}

fn chart_of(f: &Fund, bars: Vec<Bar>, interval: Interval) -> Result<Chart> {
    let last = bars.last();
    let meta = Meta {
        symbol: f.symbol.into(),
        name: Some(f.name.into()),
        currency: Some("NZD".into()),
        exchange: Some(NAME.into()),
        kind: Some("MUTUALFUND".into()),
        price: last.map(|b| b.c),
        previous_close: bars.iter().rev().nth(1).map(|b| b.c),
        market_time: last.map(|b| b.t + day_length(f.symbol)),
        ..Meta::default()
    };
    let bars = match interval {
        Interval::D1 => bars,
        // The price now is asked for with 5-minute bars, and there are none.
        Interval::M5 => vec![],
        _ => return Err(SourceError::NoData(f.symbol.into())),
    };
    Ok(Chart { meta, bars, late_closes: vec![], splits: vec![] })
}

async fn text_of(client: &reqwest::Client, url: &str) -> Result<String> {
    let r = client.get(url).send().await?;
    match r.status().is_success() {
        true => Ok(r.text().await?),
        false => Err(SourceError::Status { source_name: NAME, status: r.status().as_u16() }),
    }
}

/// All prices of a fund, the way that a chart of a share comes from Yahoo.
pub async fn fetch_chart(client: &reqwest::Client, f: &Fund, interval: Interval) -> Result<Chart> {
    if !matches!(interval, Interval::D1 | Interval::M5) {
        return Err(SourceError::NoData(f.symbol.into()));
    }
    noted(&seen::SIMPLICITY, async {
        let prices = |url: String| async move { parse_prices(f.symbol, &text_of(client, &url).await?) };
        let bars = match prices(format!("{FILES}/{}.csv", f.file)).await {
            // Nothing got through at all, so its page won't either.
            Err(SourceError::Network(e)) => return Err(SourceError::Network(e)),
            Err(e) => {
                let moved = link_in(&text_of(client, &format!("{PAGES}/{}", f.page)).await.unwrap_or_default());
                let got = match moved {
                    Some(link) => prices(link).await,
                    None => Err(e),
                };
                // It is a fund that there is, so whatever is wrong is worth another try.
                got.map_err(|e| SourceError::Parse(e.to_string()))?
            }
            Ok(bars) => bars,
        };
        chart_of(f, bars, interval)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::hours::day_at;
    use std::collections::HashSet;

    const CSV: &str = "Date,Price\r\n22-01-2027,1.25\r\n20-01-2027,1.2\r\n21-01-2027,1.24\r\n25-01-2027,\r\n31-02-2027,3\r\n";

    #[test]
    fn reads_unit_prices_in_order() {
        let bars = parse_prices("NZ-SHARE.SIMP", CSV).unwrap();
        assert_eq!(bars.iter().map(|b| b.c).collect::<Vec<_>>(), [1.2, 1.24, 1.25]);
        // 10:00 in Auckland, on the day that the price is of.
        assert_eq!(bars[0].t, 1_800_392_400);
        assert_eq!(day_at("NZ-SHARE.SIMP", bars[0].t), 1_800_403_200 / 86_400);
        for bad in ["", "Date,Price\n", "<!DOCTYPE html>", "Date,Open\n22-01-2027,1.25"] {
            assert!(parse_prices("NZ-SHARE.SIMP", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn makes_a_chart_with_the_last_price() {
        let f = fund_of("NZ-SHARE.SIMP").unwrap();
        let bars = parse_prices(f.symbol, CSV).unwrap();
        let c = chart_of(f, bars.clone(), Interval::M5).unwrap();
        assert_eq!((c.meta.price, c.meta.previous_close, c.meta.currency.as_deref()), (Some(1.25), Some(1.24), Some("NZD")));
        assert_eq!((c.meta.market_time, c.bars.len()), (Some(bars[2].t + 6 * 3600 + 45 * 60), 0));
        assert_eq!(chart_of(f, bars.clone(), Interval::D1).unwrap().bars, bars);
        assert!(chart_of(f, bars, Interval::H1).unwrap_err().is_final());
    }

    #[test]
    fn finds_the_prices_on_the_page_of_a_fund() {
        let page = r#"<a href="/funds">Funds</a> <a href="https://files.example/prices/demo.csv" class="btn">Download</a> <a href="https://files.example/other.csv">"#;
        assert_eq!(link_in(page).as_deref(), Some("https://files.example/prices/demo.csv"));
        assert_eq!(link_in(r#"<a href="http://files.example/demo.csv"> <a href="/demo.csv">"#), None);
    }

    #[test]
    fn has_a_symbol_for_each_fund() {
        assert!(FUNDS.iter().all(|f| mm_core::symbols::is_valid_symbol(f.symbol) && f.symbol.ends_with(".SIMP")));
        for all in [FUNDS.map(|f| f.symbol), FUNDS.map(|f| f.name), FUNDS.map(|f| f.file)] {
            assert_eq!(all.iter().collect::<HashSet<_>>().len(), FUNDS.len());
        }
        assert!(fund_of("ZZZQ").is_none());
    }

    #[test]
    fn is_found_by_name() {
        let names = |q: &str| search(q).into_iter().map(|f| f.name).collect::<Vec<_>>();
        assert_eq!(names("simplicity").len(), FUNDS.len());
        assert_eq!(names("Simplicity high growth"), ["Simplicity KiwiSaver High Growth", "Simplicity High Growth"]);
        assert_eq!(names("nz-share.simp"), ["Simplicity NZ Share"]);
        assert!(names("growth").is_empty());
        assert!(names("").is_empty());
    }

    /// The real files: `cargo test -p mm-sources simplicity -- --ignored`.
    #[tokio::test]
    #[ignore = "goes online"]
    async fn every_fund_has_prices() {
        let client = crate::client();
        for f in &FUNDS {
            let c = fetch_chart(&client, f, Interval::D1).await.unwrap_or_else(|e| panic!("{}: {e}", f.name));
            println!("{} {} {:?} {:?}", f.symbol, c.bars.len(), c.meta.price, c.meta.market_time);
            let page = text_of(&client, &format!("{PAGES}/{}", f.page)).await.unwrap();
            assert_eq!(link_in(&page), Some(format!("{FILES}/{}.csv", f.file)));
        }
    }
}
