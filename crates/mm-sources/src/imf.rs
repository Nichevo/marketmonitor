//! IMF World Economic Outlook figures and forecasts (DataMapper API, no key): yearly GDP growth,
//! inflation, unemployment and government debt by country, five years ahead.

use crate::seen::{self, noted};
use crate::{Result, SourceError};
use serde_json::Value;
use std::collections::BTreeMap;

const BASE: &str = "https://www.imf.org/external/datamapper/api/v1";

fn code_ok(c: &str) -> bool {
    !c.is_empty() && c.len() <= 20 && c.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The address for one indicator and several countries (IMF codes such as NZL, USA, EURO), or
/// for every country when none are named.
pub fn url(indicator: &str, countries: &[&str]) -> Option<String> {
    if !code_ok(indicator) || !countries.iter().all(|c| code_ok(c)) {
        return None;
    }
    Some([&[BASE, indicator], countries].concat().join("/"))
}

/// Country code -> (year, value), oldest first.
pub type Yearly = BTreeMap<String, Vec<(i32, f64)>>;

/// Reads `{"values":{"IND":{"NZL":{"2024":1.2,...}}}}`.
pub fn parse(body: &str, indicator: &str) -> Result<Yearly> {
    let v: Value = serde_json::from_str(body).map_err(|e| SourceError::Parse(e.to_string()))?;
    let Some(by_country) = v["values"][indicator].as_object() else {
        return Err(SourceError::NoData(indicator.into()));
    };
    let mut out = Yearly::new();
    for (c, years) in by_country {
        let mut ys: Vec<(i32, f64)> = years
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(y, x)| Some((y.parse().ok()?, x.as_f64().filter(|x| x.is_finite())?)))
            .collect();
        ys.sort_by_key(|x| x.0);
        if !ys.is_empty() {
            out.insert(c.clone(), ys);
        }
    }
    Ok(out)
}

pub async fn fetch(client: &reqwest::Client, indicator: &str, countries: &[&str]) -> Result<Yearly> {
    noted(&seen::IMF, async {
        let u = url(indicator, countries).ok_or_else(|| SourceError::BadSymbol(indicator.into()))?;
        let ask = || client.get(&u).timeout(std::time::Duration::from_secs(30));
        let mut r = ask().send().await?;
        if !r.status().is_success() {
            // The site turns away programs that call themselves a browser at times: say what we are.
            r = ask().header(reqwest::header::USER_AGENT, "MarketMonitor").send().await?;
        }
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "IMF", status: r.status().as_u16() });
        }
        parse(&r.text().await?, indicator)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(url("NGDP_RPCH", &["NZL", "EURO"]).unwrap(), "https://www.imf.org/external/datamapper/api/v1/NGDP_RPCH/NZL/EURO");
        assert!(url("X/..", &["NZL"]).is_none());
        assert_eq!(url("X", &[]).unwrap(), "https://www.imf.org/external/datamapper/api/v1/X");
    }

    #[test]
    fn reads_years() {
        let j = r#"{"values":{"ZZZ_X":{"AAA":{"2031":2.5,"2030":1.0,"2032":null},"BBB":{}}},"api":{"version":"1"}}"#;
        let y = parse(j, "ZZZ_X").unwrap();
        assert_eq!(y["AAA"], vec![(2030, 1.0), (2031, 2.5)]);
        assert!(!y.contains_key("BBB"));
        assert!(parse(r#"{"values":{}}"#, "ZZZ_X").is_err());
    }
}
