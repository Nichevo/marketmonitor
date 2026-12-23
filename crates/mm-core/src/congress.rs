//! US Congress members' share trades, from the reports they must file under the STOCK Act
//! (Periodic Transaction Reports). Amounts are only given as ranges ("$1,001 - $15,000"), so
//! totals here use the middle of each range and are estimates.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Buy,
    Sell,
    Exchange,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trade {
    /// "House" or "Senate".
    pub chamber: String,
    /// Name as filed, e.g. "Jane Doe".
    pub member: String,
    /// Two-letter state, with the district for the House ("CA11") when known.
    pub state: String,
    /// "D", "R", "I" or "" when not known.
    pub party: String,
    /// Ticker as filed (BRK.B), and the price symbol it maps to (BRK-B).
    pub ticker: String,
    pub symbol: String,
    pub asset: String,
    pub side: Side,
    /// A partial sale.
    pub partial: bool,
    /// Self, Spouse, Joint, Child.
    pub owner: String,
    /// Trade date and the date the report was filed (YYYY-MM-DD).
    pub traded: String,
    pub filed: String,
    pub low: f64,
    /// Top of the range; for "Over $X" ranges this equals `low`.
    pub high: f64,
    /// The report it came from (House DocID or Senate report id).
    pub doc: String,
}

impl Trade {
    /// The middle of the amount range, the estimate used in totals.
    pub fn mid(&self) -> f64 {
        (self.low + self.high) / 2.0
    }

    /// Days between the trade and the report (the law allows 45).
    pub fn delay_days(&self) -> Option<i64> {
        let a = chrono::NaiveDate::parse_from_str(&self.traded, "%Y-%m-%d").ok()?;
        let b = chrono::NaiveDate::parse_from_str(&self.filed, "%Y-%m-%d").ok()?;
        Some((b - a).num_days())
    }

    /// Puts right a trade date after the report's own date, which is a slip in the report: usually
    /// the year, when a year earlier fits. Otherwise the report's date is the latest it can be.
    pub fn fix_date(&mut self) {
        if self.traded <= self.filed || self.filed.is_empty() {
            return;
        }
        let year_back = chrono::NaiveDate::parse_from_str(&self.traded, "%Y-%m-%d").ok().and_then(|d| d.checked_sub_months(chrono::Months::new(12)));
        let filed = chrono::NaiveDate::parse_from_str(&self.filed, "%Y-%m-%d").ok();
        self.traded = match (year_back, filed) {
            (Some(y), Some(f)) if (0..=60).contains(&(f - y).num_days()) => y.to_string(),
            _ => self.filed.clone(),
        };
    }

    /// A stable key so the same trade is stored once.
    pub fn key(&self) -> String {
        format!("{}|{}|{}|{}|{:?}|{}|{}", self.doc, self.ticker, self.traded, self.owner, self.side, self.low, self.asset.len())
    }
}

/// Parses an amount range: "$1,001 - $15,000", "$1,000,001 -$5,000,000", "Over $50,000,000",
/// "$15,001 -". Returns (low, high).
pub fn parse_amount(s: &str) -> Option<(f64, f64)> {
    let nums: Vec<f64> = s
        .split('$')
        .skip(1)
        .filter_map(|p| {
            let d: String = p.chars().take_while(|c| c.is_ascii_digit() || *c == ',').filter(|c| *c != ',').collect();
            d.parse().ok()
        })
        .collect();
    match nums.as_slice() {
        [a, b, ..] => Some((a.min(*b), a.max(*b))),
        [a] => Some((*a, *a)),
        _ => None,
    }
}

/// Turns a ticker as filed into a price symbol: upper case, class shares with a dash.
pub fn price_symbol(ticker: &str) -> String {
    ticker.trim().to_uppercase().replace(['.', '/'], "-")
}

/// "12/05/2025" → "2025-12-05".
pub fn us_date(s: &str) -> Option<String> {
    let d = chrono::NaiveDate::parse_from_str(s.trim(), "%m/%d/%Y").ok()?;
    Some(d.format("%Y-%m-%d").to_string())
}

/// One month's trading, estimated in dollars (middle of each range).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Month {
    /// "YYYY-MM".
    pub month: String,
    pub bought: f64,
    pub sold: f64,
    pub buys: usize,
    pub sells: usize,
}

/// Bought and sold per month, oldest first, with empty months filled in.
pub fn by_month(trades: &[Trade]) -> Vec<Month> {
    let mut map: std::collections::BTreeMap<String, Month> = Default::default();
    for t in trades {
        let Some(m) = t.traded.get(..7) else { continue };
        let e = map.entry(m.to_string()).or_insert_with(|| Month { month: m.to_string(), bought: 0.0, sold: 0.0, buys: 0, sells: 0 });
        match t.side {
            Side::Buy => {
                e.bought += t.mid();
                e.buys += 1;
            }
            Side::Sell => {
                e.sold += t.mid();
                e.sells += 1;
            }
            Side::Exchange => {}
        }
    }
    let (Some(first), Some(last)) = (map.keys().next().cloned(), map.keys().last().cloned()) else { return vec![] };
    let mut out = Vec::new();
    let (mut y, mut mo): (i32, u32) = (first[..4].parse().unwrap_or(2000), first[5..7].parse().unwrap_or(1));
    loop {
        let key = format!("{y:04}-{mo:02}");
        out.push(map.remove(&key).unwrap_or(Month { month: key.clone(), bought: 0.0, sold: 0.0, buys: 0, sells: 0 }));
        if key >= last || out.len() > 600 {
            break;
        }
        mo += 1;
        if mo > 12 {
            mo = 1;
            y += 1;
        }
    }
    out
}

/// A member's or a share's totals.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tally {
    pub name: String,
    /// For members: chamber, state and party. For shares: the asset name.
    pub detail: String,
    pub trades: usize,
    pub bought: f64,
    pub sold: f64,
    pub last: String,
    /// Members: their most-traded tickers. Shares: the members who traded it most.
    pub top: Vec<String>,
}

fn tally<F: Fn(&Trade) -> (String, String, String)>(trades: &[Trade], key: F, n: usize) -> Vec<Tally> {
    let mut map: std::collections::HashMap<String, (Tally, std::collections::HashMap<String, usize>)> = Default::default();
    for t in trades {
        let (k, detail, other) = key(t);
        if k.is_empty() {
            continue;
        }
        let e = map.entry(k.clone()).or_insert_with(|| (Tally { name: k, detail, trades: 0, bought: 0.0, sold: 0.0, last: String::new(), top: vec![] }, Default::default()));
        e.0.trades += 1;
        match t.side {
            Side::Buy => e.0.bought += t.mid(),
            Side::Sell => e.0.sold += t.mid(),
            Side::Exchange => {}
        }
        if t.traded > e.0.last {
            e.0.last = t.traded.clone();
        }
        *e.1.entry(other).or_default() += 1;
    }
    let mut out: Vec<Tally> = map
        .into_values()
        .map(|(mut t, counts)| {
            let mut c: Vec<(String, usize)> = counts.into_iter().filter(|(k, _)| !k.is_empty()).collect();
            c.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            t.top = c.into_iter().take(5).map(|(k, _)| k).collect();
            t
        })
        .collect();
    out.sort_by(|a, b| (b.bought + b.sold).total_cmp(&(a.bought + a.sold)).then(b.trades.cmp(&a.trades)).then(a.name.cmp(&b.name)));
    out.truncate(n);
    out
}

/// Members with the most trading (estimated dollars), biggest first.
pub fn by_member(trades: &[Trade], n: usize) -> Vec<Tally> {
    tally(
        trades,
        |t| {
            let party = if t.party.is_empty() { String::new() } else { format!("{}-", t.party) };
            (t.member.clone(), format!("{} {}{}", t.chamber, party, t.state), t.symbol.clone())
        },
        n,
    )
}

/// Shares traded most (estimated dollars), biggest first.
pub fn by_symbol(trades: &[Trade], n: usize) -> Vec<Tally> {
    tally(trades, |t| (t.symbol.clone(), t.asset.clone(), t.member.clone()), n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_after_the_report_are_put_right() {
        let fixed = |traded: &str, filed: &str| {
            let mut x = t("Jane Doe", "ZZZQ", Side::Buy, traded, 1.0, 2.0);
            x.filed = filed.into();
            x.fix_date();
            x.traded
        };
        assert_eq!(fixed("2026-02-10", "2026-03-01"), "2026-02-10");
        // The new year's date on last December's trade.
        assert_eq!(fixed("2027-12-28", "2027-01-15"), "2026-12-28");
        assert_eq!(fixed("2026-12-26", "2026-12-10"), "2026-12-10");
    }

    fn t(member: &str, sym: &str, side: Side, traded: &str, low: f64, high: f64) -> Trade {
        Trade {
            chamber: "House".into(),
            member: member.into(),
            state: "ZZ01".into(),
            party: "I".into(),
            ticker: sym.into(),
            symbol: sym.into(),
            asset: format!("{sym} Demo Corp"),
            side,
            partial: false,
            owner: "Self".into(),
            traded: traded.into(),
            filed: "2026-03-01".into(),
            low,
            high,
            doc: "1".into(),
        }
    }

    #[test]
    fn amounts() {
        assert_eq!(parse_amount("$1,001 - $15,000"), Some((1001.0, 15000.0)));
        assert_eq!(parse_amount("$1,000,001 -$5,000,000"), Some((1_000_001.0, 5_000_000.0)));
        assert_eq!(parse_amount("Over $50,000,000"), Some((50_000_000.0, 50_000_000.0)));
        assert_eq!(parse_amount("--"), None);
    }

    #[test]
    fn symbols_and_dates() {
        assert_eq!(price_symbol("brk.b"), "BRK-B");
        assert_eq!(us_date("1/5/2026").as_deref(), Some("2026-01-05"));
        assert_eq!(us_date("2026-01-05"), None);
    }

    #[test]
    fn months_fill_gaps() {
        let tr = [t("A Demo", "ZZZA", Side::Buy, "2025-11-03", 1001.0, 15000.0), t("A Demo", "ZZZA", Side::Sell, "2026-01-20", 15001.0, 50000.0)];
        let m = by_month(&tr);
        assert_eq!(m.iter().map(|x| x.month.as_str()).collect::<Vec<_>>(), ["2025-11", "2025-12", "2026-01"]);
        assert_eq!(m[0].bought, 8000.5);
        assert_eq!(m[2].sold, 32500.5);
        assert_eq!(m[1].buys + m[1].sells, 0);
    }

    #[test]
    fn tallies() {
        let tr = [
            t("A Demo", "ZZZA", Side::Buy, "2026-01-02", 1001.0, 15000.0),
            t("A Demo", "ZZZB", Side::Buy, "2026-01-03", 1001.0, 15000.0),
            t("A Demo", "ZZZA", Side::Sell, "2026-02-03", 1001.0, 15000.0),
            t("B Demo", "ZZZA", Side::Buy, "2026-02-04", 250001.0, 500000.0),
        ];
        let m = by_member(&tr, 10);
        assert_eq!(m[0].name, "B Demo");
        assert_eq!(m[1].trades, 3);
        assert_eq!(m[1].top[0], "ZZZA");
        assert_eq!(m[1].last, "2026-02-03");
        assert_eq!(m[0].detail, "House I-ZZ01");
        let s = by_symbol(&tr, 10);
        assert_eq!(s[0].name, "ZZZA");
        assert_eq!(s[0].trades, 3);
        assert_eq!(s[0].top, ["A Demo", "B Demo"]);
        assert_eq!(tr[0].delay_days(), Some(58));
    }
}
