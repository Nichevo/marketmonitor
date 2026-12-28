//! IMF World Economic Outlook figures and forecasts (the IMF's data service for programs, SDMX 3.0,
//! no key): yearly GDP growth, inflation, unemployment and government debt by country, five years
//! ahead.

use crate::seen::{self, noted};
use crate::{Result, SourceError};
use std::collections::BTreeMap;

const BASE: &str = "https://api.imf.org/external/sdmx/3.0/data/dataflow/IMF.RES/WEO/+";
/// The euro area among the IMF's groups of countries, and what the app calls it.
const EURO: (&str, &str) = ("G163", "EURO");

/// The address for yearly figures of several indicators, every country. It always gives every year
/// since 1980: a filter on the period is taken, but changes nothing.
pub fn url(indicators: &[&str]) -> Option<String> {
    let ok = |c: &&str| !c.is_empty() && c.len() <= 20 && c.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    (!indicators.is_empty() && indicators.iter().all(ok)).then(|| format!("{BASE}/*.{}.A", indicators.join("+")))
}

/// Country code -> (year, value), oldest first.
pub type Yearly = BTreeMap<String, Vec<(i32, f64)>>;

/// Reads the table of figures into one [`Yearly`] for each indicator: countries by their
/// three-letter code, and the euro area as `EURO`. Other groups of countries are left out, and
/// years before `from`.
pub fn parse(csv: &str, from: i32) -> Result<BTreeMap<String, Yearly>> {
    let mut lines = csv.trim_start_matches('\u{feff}').lines();
    let head: Vec<&str> = lines.next().unwrap_or_default().split(',').map(|h| h.trim_matches('"')).collect();
    let col = |name: &str| head.iter().position(|h| *h == name).ok_or_else(|| SourceError::Parse(format!("IMF: no column {name}")));
    let (country, indicator, year, value) = (col("COUNTRY")?, col("INDICATOR")?, col("TIME_PERIOD")?, col("OBS_VALUE")?);
    let mut out: BTreeMap<String, Yearly> = BTreeMap::new();
    for line in lines {
        let f: Vec<&str> = line.split(',').map(|x| x.trim_matches('"')).collect();
        let at = |i: usize| f.get(i).copied().unwrap_or_default();
        let place = match at(country) {
            c if c == EURO.0 => EURO.1,
            c if c.len() == 3 && c.chars().all(|c| c.is_ascii_uppercase()) => c,
            _ => continue,
        };
        let (Ok(y), Some(v)) = (at(year).parse::<i32>(), at(value).parse::<f64>().ok().filter(|v| v.is_finite())) else { continue };
        if y < from {
            continue;
        }
        out.entry(at(indicator).into()).or_default().entry(place.into()).or_default().push((y, v));
    }
    for years in out.values_mut().flat_map(|y| y.values_mut()) {
        years.sort_by_key(|x| x.0);
    }
    Ok(out)
}

/// Every indicator asked for, in one download. One without figures is missing from the answer.
pub async fn fetch(client: &reqwest::Client, indicators: &[&str], from: i32) -> Result<BTreeMap<String, Yearly>> {
    noted(&seen::IMF, async {
        let u = url(indicators).ok_or_else(|| SourceError::BadSymbol(indicators.join(" ")))?;
        let r = client
            .get(&u)
            .timeout(std::time::Duration::from_secs(60))
            .header(reqwest::header::USER_AGENT, "MarketMonitor")
            .header(reqwest::header::ACCEPT, "text/csv")
            .send()
            .await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "IMF", status: r.status().as_u16() });
        }
        let got = parse(&r.text().await?, from)?;
        if got.is_empty() {
            return Err(SourceError::Parse("IMF: a table without figures".into()));
        }
        Ok(got)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(
            url(&["NGDP_RPCH", "LUR"]).unwrap(),
            "https://api.imf.org/external/sdmx/3.0/data/dataflow/IMF.RES/WEO/+/*.NGDP_RPCH+LUR.A"
        );
        assert!(url(&["X/.."]).is_none());
        assert!(url(&[]).is_none());
    }

    #[test]
    fn reads_years() {
        let csv = "STRUCTURE[;],STRUCTURE_ID,ACTION,COUNTRY,INDICATOR,FREQUENCY,TIME_PERIOD,OBS_VALUE,SCALE,UPDATED\n\
                   dataflow,IMF.RES:WEO(9.0.0),R,AAA,ZZ_X,A,2031,2.5,0,1/2/2030\n\
                   dataflow,IMF.RES:WEO(9.0.0),R,AAA,ZZ_X,A,2030,1.0,0,1/2/2030\r\n\
                   dataflow,IMF.RES:WEO(9.0.0),R,AAA,ZZ_X,A,2032,,0,\n\
                   dataflow,IMF.RES:WEO(9.0.0),R,CCC,ZZ_X,A,,,0,\n\
                   dataflow,IMF.RES:WEO(9.0.0),R,AAA,ZZ_X,A,1999,4,0,\n\
                   dataflow,IMF.RES:WEO(9.0.0),R,G163,ZZ_X,A,2030,-0.5,0,\n\
                   dataflow,IMF.RES:WEO(9.0.0),R,G001,ZZ_X,A,2030,9,0,\n\
                   dataflow,IMF.RES:WEO(9.0.0),R,BBB,ZZ_Y,A,2030,7,0,\n";
        let got = parse(csv, 2020).unwrap();
        assert_eq!(got["ZZ_X"]["AAA"], [(2030, 1.0), (2031, 2.5)]);
        assert_eq!(got["ZZ_X"]["EURO"], [(2030, -0.5)]);
        assert_eq!((got["ZZ_X"].len(), got["ZZ_Y"].len()), (2, 1), "other groups of countries are left out");
        assert!(parse("<html>Access Denied</html>", 2020).is_err());
    }
}
