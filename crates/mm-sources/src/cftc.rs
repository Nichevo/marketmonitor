//! Positions in US futures by type of trader: the Commitments of Traders reports of the CFTC, the
//! US futures regulator, from its public data service (no key). Out twice a week since December
//! 2026: on Wednesdays with Monday's positions, on Fridays with Wednesday's.

use crate::seen::{self, noted};
use crate::{Result, SourceError};
use chrono::NaiveDate;
use mm_core::positions::{Held, Report, GROUPS};
use serde_json::Value;
use std::collections::BTreeMap;

const PLACE: &str = "https://publicreporting.cftc.gov/resource";
/// More rows than twenty years of one market have.
const MOST: usize = 5000;

fn dataset(r: Report) -> &'static str {
    match r {
        // Both count futures only, without options.
        Report::Financial => "gpe5-46if",
        Report::Commodity => "72hh-3qpy",
    }
}

/// How each group's columns begin, in the order of [`mm_core::positions::groups`].
fn columns(r: Report) -> [&'static str; GROUPS] {
    match r {
        Report::Financial => ["asset_mgr", "lev_money", "dealer", "other_rept", "nonrept"],
        Report::Commodity => ["m_money", "prod_merc", "swap", "other_rept", "nonrept"],
    }
}

/// A figure whose column's name may end in "_all", or have a second underscore in it: the CFTC's
/// own names differ from group to group.
fn figure(row: &Value, group: &str, side: &str) -> Option<f64> {
    [format!("{group}_positions_{side}"), format!("{group}_positions_{side}_all"), format!("{group}__positions_{side}"), format!("{group}__positions_{side}_all")].iter().find_map(|k| number(&row[k.as_str()]))
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.trim().replace(',', "").parse().ok()).filter(|x| x.is_finite() && *x >= 0.0)
}

/// Every report in an answer, by the market's code and oldest first.
pub fn parse(text: &str, r: Report) -> Result<BTreeMap<String, Vec<Held>>> {
    let v: Value = serde_json::from_str(text).map_err(|e| SourceError::Parse(e.to_string()))?;
    let rows = v.as_array().ok_or_else(|| SourceError::Parse(v["message"].as_str().unwrap_or("not a list of reports").to_string()))?;
    let mut out: BTreeMap<String, Vec<Held>> = BTreeMap::new();
    for row in rows {
        let held = (|| {
            let day = NaiveDate::parse_from_str(row["report_date_as_yyyy_mm_dd"].as_str()?.get(..10)?, "%Y-%m-%d").ok()?;
            let mut h = Held { day: day.signed_duration_since(NaiveDate::default()).num_days(), open: number(&row["open_interest_all"]).filter(|x| *x > 0.0)?, ..Default::default() };
            for (i, g) in columns(r).iter().enumerate() {
                (h.long[i], h.short[i]) = (figure(row, g, "long")?, figure(row, g, "short")?);
            }
            Some((row["cftc_contract_market_code"].as_str()?.trim().to_string(), h))
        })();
        if let Some((code, h)) = held {
            out.entry(code).or_default().push(h);
        }
    }
    if out.is_empty() && !rows.is_empty() {
        return Err(SourceError::Parse("the CFTC's columns have changed".into()));
    }
    for v in out.values_mut() {
        v.sort_by_key(|h| h.day);
        v.dedup_by_key(|h| h.day);
    }
    Ok(out)
}

/// The question for some markets' reports after a day.
fn question(codes: &[&str], after: NaiveDate) -> String {
    let list = codes.iter().filter(|c| c.chars().all(|x| x.is_ascii_alphanumeric() || x == '+')).map(|c| format!("'{c}'")).collect::<Vec<_>>().join(",");
    format!("cftc_contract_market_code in({list}) AND report_date_as_yyyy_mm_dd > '{after}T00:00:00.000'")
}

/// Reports on some markets that came after a day, by code.
pub async fn fetch(client: &reqwest::Client, r: Report, codes: &[&str], after: NaiveDate) -> Result<BTreeMap<String, Vec<Held>>> {
    noted(&seen::CFTC, async {
        let mut url = reqwest::Url::parse(&format!("{PLACE}/{}.json", dataset(r))).map_err(|e| SourceError::Parse(e.to_string()))?;
        url.query_pairs_mut().append_pair("$where", &question(codes, after)).append_pair("$order", "report_date_as_yyyy_mm_dd").append_pair("$limit", &MOST.to_string());
        let a = client.get(url).timeout(std::time::Duration::from_secs(90)).send().await?;
        if !a.status().is_success() {
            return Err(SourceError::Status { source_name: "CFTC", status: a.status().as_u16() });
        }
        parse(&a.text().await?, r)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every figure here is made up.
    #[test]
    fn reads_both_reports() {
        let money = r#"[
            {"report_date_as_yyyy_mm_dd":"2031-01-14T00:00:00.000","cftc_contract_market_code":"ZZ1+","open_interest_all":"1000","asset_mgr_positions_long":"500","asset_mgr_positions_short":"100","lev_money_positions_long":"50","lev_money_positions_short":"300","dealer_positions_long_all":"20","dealer_positions_short_all":"30","other_rept_positions_long":"0","other_rept_positions_short":"0","nonrept_positions_long_all":"90","nonrept_positions_short_all":"40"},
            {"report_date_as_yyyy_mm_dd":"2031-01-07T00:00:00.000","cftc_contract_market_code":"ZZ1+","open_interest_all":"900","asset_mgr_positions_long":"1","asset_mgr_positions_short":"1","lev_money_positions_long":"1","lev_money_positions_short":"1","dealer_positions_long_all":"1","dealer_positions_short_all":"1","other_rept_positions_long":"1","other_rept_positions_short":"1","nonrept_positions_long_all":"1","nonrept_positions_short_all":"1"},
            {"report_date_as_yyyy_mm_dd":"2031-01-07T00:00:00.000","cftc_contract_market_code":"ZZ2","open_interest_all":"0"}]"#;
        let m = parse(money, Report::Financial).unwrap();
        assert_eq!(m.len(), 1);
        let h = &m["ZZ1+"][1];
        assert_eq!((h.open, h.long[0], h.short[1], h.short[2], h.long[4]), (1000.0, 500.0, 300.0, 30.0, 90.0));
        assert!(m["ZZ1+"][0].day == h.day - 7);
        let things = r#"[{"report_date_as_yyyy_mm_dd":"2031-01-14T00:00:00.000","cftc_contract_market_code":"ZZ3","open_interest_all":"100","m_money_positions_long_all":"40","m_money_positions_short_all":"10","prod_merc_positions_long":"5","prod_merc_positions_short":"50","swap_positions_long_all":"6","swap__positions_short_all":"7","other_rept_positions_long":"1","other_rept_positions_short":"2","nonrept_positions_long_all":"3","nonrept_positions_short_all":"4"}]"#;
        let t = &parse(things, Report::Commodity).unwrap()["ZZ3"][0];
        assert_eq!((t.long, t.short), ([40.0, 5.0, 6.0, 1.0, 3.0], [10.0, 50.0, 7.0, 2.0, 4.0]));
    }

    #[test]
    fn trouble_is_said() {
        assert!(parse("[]", Report::Financial).unwrap().is_empty());
        assert!(parse(r#"{"message":"Too many requests"}"#, Report::Financial).unwrap_err().to_string().contains("Too many"));
        assert!(parse(r#"[{"other":"1"}]"#, Report::Financial).unwrap_err().to_string().contains("columns"));
    }

    #[test]
    fn asks_for_known_codes_only() {
        let q = question(&["13874+", "1' OR 'x"], NaiveDate::from_ymd_opt(2031, 1, 7).unwrap());
        assert_eq!(q, "cftc_contract_market_code in('13874+') AND report_date_as_yyyy_mm_dd > '2031-01-07T00:00:00.000'");
    }

    /// The real service: `cargo test -p mm-sources live_cftc -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_cftc() {
        let from = NaiveDate::from_ymd_opt(2006, 1, 1).unwrap();
        for r in [Report::Financial, Report::Commodity] {
            for m in mm_core::positions::MARKETS.iter().filter(|m| m.report == r) {
                let got = fetch(&crate::client(), r, &[m.code], from).await.unwrap();
                let v = got.get(m.code).cloned().unwrap_or_default();
                let day = |h: Option<&Held>| h.map(|h| NaiveDate::default() + chrono::Duration::days(h.day));
                println!("{} {}: {} reports, {:?} to {:?}, {:.1?}", m.code, m.name, v.len(), day(v.first()), day(v.last()), mm_core::positions::weekly(&v).last().map(|w| w.1));
            }
        }
    }
}
