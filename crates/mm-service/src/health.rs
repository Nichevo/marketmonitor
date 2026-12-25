//! Market health (HEALTH) and sector rotation (ROT): how many companies are behind a market's
//! move, how that has changed over two years, and which sectors are gaining on the rest.

use crate::markets::{analyse, change_of, def_for, Def, Saved, DEFS, OTHER};
use crate::Service;
use anyhow::{anyhow, Result};
use mm_core::breadth::{self, corner, race, trail, verdict, History, Race, Spot, NEAR};
use mm_core::market::{period_index, PERIODS};
use serde::Serialize;

/// Weeks back for "a quarter ago".
const QUARTER: usize = 13;

/// One market's health in a line.
#[derive(Debug, Clone, Serialize)]
pub struct HealthRow {
    pub symbol: String,
    pub label: String,
    pub count: usize,
    pub change: Option<f64>,
    /// The plain average company's move.
    pub average: Option<f64>,
    pub up: usize,
    pub down: usize,
    pub above50: Option<f64>,
    pub above200: Option<f64>,
    /// `above200` a quarter ago.
    pub above200_then: Option<f64>,
    /// Companies at a 52-week high, and at a low.
    pub highs: usize,
    pub lows: usize,
    pub verdict: Option<String>,
    pub quotes_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SectorHealth {
    pub sector: String,
    pub count: usize,
    pub change: Option<f64>,
    pub above50: Option<f64>,
    pub above200: Option<f64>,
    pub highs: usize,
    pub lows: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct HealthView {
    pub period: String,
    pub row: HealthRow,
    /// The ten companies that moved the market most in its own direction, and the points they
    /// added together.
    pub leaders: Vec<(String, Option<f64>)>,
    pub leaders_points: Option<f64>,
    pub sectors: Vec<SectorHealth>,
    pub history: History,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RotationSector {
    pub sector: String,
    pub count: usize,
    pub weight: f64,
    pub corner: &'static str,
    /// The corner it was in a month ago, when that differs.
    pub was: Option<&'static str>,
    /// Weekly spots, oldest first; the last is now.
    pub trail: Vec<Spot>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RotationView {
    pub symbol: String,
    pub label: String,
    /// Weeks in the recent and the longer stretch.
    pub short: usize,
    pub long: usize,
    pub sectors: Vec<RotationSector>,
    pub quotes_at: i64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RaceView {
    pub symbol: String,
    pub label: String,
    /// None until there is enough history.
    pub race: Option<Race>,
    pub quotes_at: i64,
    pub error: Option<String>,
}

/// (share above the 50-day average, above the 200-day, at a high, at a low) for some members.
fn standing<'a>(m: impl Iterator<Item = &'a crate::markets::Share>) -> (Option<f64>, Option<f64>, usize, usize) {
    let (mut a50, mut a200, mut highs, mut lows) = ((0, 0), (0, 0), 0, 0);
    for q in m.map(|m| &m.q) {
        let Some(p) = q.price else { continue };
        for (avg, n) in [(q.avg50, &mut a50), (q.avg200, &mut a200)] {
            if let Some(a) = avg {
                n.0 += usize::from(p > a);
                n.1 += 1;
            }
        }
        highs += usize::from(q.high52.is_some_and(|h| p >= h * (1.0 - NEAR)));
        lows += usize::from(q.low52.is_some_and(|l| p <= l * (1.0 + NEAR)));
    }
    let part = |(n, of): (usize, usize)| (of > 0).then_some(n as f64 / of as f64);
    (part(a50), part(a200), highs, lows)
}

fn row(def: &Def, s: &Saved, p: usize) -> HealthRow {
    let (b, _) = analyse(def, s, p);
    let (above50, above200, highs, lows) = standing(s.members.iter());
    let h = &s.hist.above200;
    HealthRow {
        symbol: def.symbol.into(),
        label: def.label.into(),
        count: s.members.len(),
        change: change_of(&s.index, p).or(b.total.change),
        average: b.average,
        up: b.total.up,
        down: b.total.down,
        above50,
        above200,
        above200_then: h.len().checked_sub(QUARTER + 1).and_then(|i| h[i]),
        highs,
        lows,
        // The members' own move, so both sides of the comparison come from the same prices.
        verdict: b.total.change.zip(b.average).map(|(c, a)| verdict(c, a, b.total.up, b.total.down).to_string()),
        quotes_at: s.quotes_at,
    }
}

fn health(def: &Def, s: &Saved, p: usize, error: Option<String>) -> HealthView {
    let (b, _) = analyse(def, s, p);
    let rising = b.total.change.unwrap_or(0.0) >= 0.0;
    let mut by: Vec<(usize, f64)> = b.contribution.iter().enumerate().filter_map(|(i, c)| Some((i, (*c)?))).collect();
    by.sort_by(|a, b| if rising { b.1.total_cmp(&a.1) } else { a.1.total_cmp(&b.1) });
    by.truncate(10);
    let sectors = b
        .sectors
        .iter()
        .map(|x| {
            let (above50, above200, highs, lows) = standing(s.members.iter().filter(|m| m.q.sector.as_deref().unwrap_or(OTHER) == x.sector));
            SectorHealth { sector: x.sector.clone(), count: x.count, change: x.change, above50, above200, highs, lows }
        })
        .collect();
    HealthView {
        period: PERIODS[p].into(),
        row: row(def, s, p),
        leaders_points: (!by.is_empty()).then(|| by.iter().map(|x| x.1).sum()),
        leaders: by.iter().map(|(i, _)| (s.members[*i].q.symbol.clone(), change_of(&s.members[*i], p))).collect(),
        sectors,
        history: s.hist.clone(),
        error,
    }
}

fn rotation(def: &Def, s: &Saved, short: usize, long: usize, error: Option<String>) -> RotationView {
    let (b, _) = analyse(def, s, 0);
    let mut sectors: Vec<RotationSector> = s
        .hist
        .sectors
        .iter()
        .filter(|(name, _)| name != OTHER)
        .filter_map(|(name, path)| {
            let t = trail(&s.hist, path, short, long, 9);
            let now = corner(t.last()?);
            let x = b.sectors.iter().find(|x| x.sector == *name)?;
            let was = t.len().checked_sub(5).map(|i| corner(&t[i])).filter(|c| *c != now);
            Some(RotationSector { sector: name.clone(), count: x.count, weight: x.weight, corner: now, was, trail: t })
        })
        .collect();
    sectors.sort_by(|a, b| b.trail.last().map(|s| s.long).unwrap_or(0.0).total_cmp(&a.trail.last().map(|s| s.long).unwrap_or(0.0)));
    RotationView { symbol: def.symbol.into(), label: def.label.into(), short, long, sectors, quotes_at: s.quotes_at, error }
}

impl Service {
    async fn market_now(&self, symbol: &str) -> Result<(&'static Def, Saved, Option<String>)> {
        let def = def_for(symbol).ok_or_else(|| anyhow!("There is no member list for {symbol}."))?;
        match self.update_market(def).await {
            (Some(s), e) => Ok((def, s, e)),
            (None, e) => Err(anyhow!("{}: {}", def.label, e.unwrap_or_else(|| "nothing downloaded".into()))),
        }
    }

    /// How many companies are behind a market's move over a period.
    pub async fn market_health(&self, symbol: &str, period: &str) -> Result<HealthView> {
        let (def, s, e) = self.market_now(symbol).await?;
        Ok(health(def, &s, period_index(period), e))
    }

    /// Every downloaded market's health in a line (nothing is fetched).
    pub fn health_board(&self, period: &str) -> Vec<HealthRow> {
        let p = period_index(period);
        DEFS.iter().filter_map(|d| Some(row(d, &self.saved_market(d.symbol)?, p))).collect()
    }

    /// Sectors against their market: over the `long` weeks and over the last `short` ones.
    pub async fn sector_rotation(&self, symbol: &str, short: usize, long: usize) -> Result<RotationView> {
        let long = long.clamp(2, breadth::WEEKS / 2);
        let short = short.clamp(1, long - 1);
        let (def, s, e) = self.market_now(symbol).await?;
        Ok(rotation(def, &s, short, long, e))
    }

    /// How a market's sectors changed places over the last `weeks`, every `step` weeks.
    pub async fn sector_race(&self, symbol: &str, weeks: usize, step: usize) -> Result<RaceView> {
        let (def, s, error) = self.market_now(symbol).await?;
        // The history can be a week or so short of the longest stretch.
        let weeks = weeks.min(s.hist.weeks.len().saturating_sub(1));
        Ok(RaceView { symbol: def.symbol.into(), label: def.label.into(), race: race(&s.hist, weeks, step, OTHER), quotes_at: s.quotes_at, error })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markets::Share;
    use mm_sources::markets::ShareQuote;

    // Made-up companies and figures.
    fn share(symbol: &str, sector: &str, price: f64, before: f64, avg200: f64) -> Share {
        Share {
            q: ShareQuote { symbol: symbol.into(), name: symbol.into(), sector: Some(sector.into()), price: Some(price), prev_close: Some(before), market_cap: Some(price * 10.0), avg200: Some(avg200), high52: Some(12.0), low52: Some(1.0), ..Default::default() },
            ..Default::default()
        }
    }

    #[test]
    fn a_narrow_rise_shows() {
        let s = Saved { members: vec![share("ZZA", "Energy", 12.0, 10.0, 9.0), share("ZZB", "Utilities", 1.0, 1.02, 2.0), share("ZZC", "Utilities", 1.01, 1.03, 2.0)], ..Default::default() };
        let v = health(def_for("^GSPC").unwrap(), &s, 0, None);
        assert_eq!((v.row.up, v.row.down, v.row.highs, v.row.lows), (1, 2, 1, 2));
        assert!((v.row.above200.unwrap() - 1.0 / 3.0).abs() < 1e-9);
        assert_eq!(v.row.above50, None);
        assert_eq!(v.row.verdict.as_deref(), Some("Narrow rise"));
        assert_eq!(v.leaders[0].0, "ZZA");
        assert_eq!(v.sectors.iter().find(|x| x.sector == "Utilities").unwrap().above200, Some(0.0));
    }

    #[test]
    fn rotation_needs_history() {
        let mut s = Saved { members: vec![share("ZZA", "Energy", 12.0, 10.0, 9.0)], ..Default::default() };
        assert!(rotation(def_for("^GSPC").unwrap(), &s, 4, 13, None).sectors.is_empty());
        s.hist = History { weeks: (0..20).collect(), market: vec![100.0; 20], sectors: vec![("Energy".into(), (0..20).map(|i| 100.0 + i as f64).collect())], ..Default::default() };
        let r = rotation(def_for("^GSPC").unwrap(), &s, 4, 13, None);
        assert_eq!((r.sectors[0].corner, r.sectors[0].was, r.sectors[0].trail.len()), ("leading", None, 7));
    }
}
