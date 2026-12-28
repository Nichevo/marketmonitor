//! US Congress members' share trades: keeps a local copy of the House and Senate Periodic
//! Transaction Reports (newest first, a few dozen reports a pass) and builds the Congress page.

use crate::Service;
use chrono::{Datelike, Duration, Utc};
use mm_core::congress::{by_member, by_month, by_symbol, Month, Side, Tally, Trade};
use mm_sources::congress::{self as src, HouseFiling, Member, SenateFiling};
use serde::{Deserialize, Serialize};

/// The first year read. Reports go back further, but the STOCK Act's electronic filing is
/// reliable from here.
const FIRST_YEAR: i32 = 2023;
/// Reports read per pass (one a second).
const PER_PASS: usize = 40;
/// How often the lists of reports are checked for new ones.
const INDEX_EVERY: i64 = 6 * 3600;
/// When the Senate's site was last asked for its list.
const SENATE_ASKED: &str = "congress-senate";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pending {
    chamber: String,
    id: String,
    name: String,
    state: String,
    filed: String,
    year: i32,
    path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CongressStatus {
    pub trades: usize,
    pub reports_read: usize,
    /// Reports still to read.
    pub waiting: usize,
    /// Reports filed on paper (scans), which can't be read.
    pub paper: usize,
    pub checked_at: Option<i64>,
    pub error: Option<String>,
    /// Why the Senate's reports can't be had, for as long as that lasts.
    #[serde(default)]
    pub senate: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CongressQuery {
    /// Days back (0 = everything).
    #[serde(default)]
    pub days: i64,
    pub symbol: Option<String>,
    /// Part of a member's name.
    pub member: Option<String>,
    /// "House" or "Senate".
    pub chamber: Option<String>,
    /// "buy" or "sell".
    pub side: Option<String>,
    /// Only shares in the watchlists.
    #[serde(default)]
    pub watched: bool,
    #[serde(default)]
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct CongressView {
    pub trades: Vec<Trade>,
    /// How many matched (the list may be cut).
    pub matched: usize,
    pub months: Vec<Month>,
    pub members: Vec<Tally>,
    pub symbols: Vec<Tally>,
    pub status: CongressStatus,
}

fn party_for(members: &[Member], t: &mut Trade) {
    let last_word = |n: &str| n.split_whitespace().map(|w| w.trim_end_matches(',')).rfind(|w| !matches!(w.trim_end_matches('.'), "Jr" | "Sr" | "II" | "III" | "IV")).unwrap_or("").to_lowercase();
    let last = last_word(&t.member);
    let first = t.member.split_whitespace().next().unwrap_or("").to_lowercase();
    let found = if t.chamber == "House" && t.state.len() >= 3 {
        let (st, d) = t.state.split_at(2);
        let d: u32 = d.parse().unwrap_or(u32::MAX);
        members.iter().find(|m| m.chamber == "House" && m.state == st && (m.district == Some(d) || m.district == Some(0) && d <= 1))
    } else {
        let same: Vec<&Member> = members.iter().filter(|m| m.chamber == t.chamber && m.last.to_lowercase().split([' ', '-']).any(|p| p == last)).collect();
        match same.as_slice() {
            [one] => Some(*one),
            many => many.iter().find(|m| m.first.to_lowercase() == first || m.nickname.to_lowercase() == first).copied(),
        }
    };
    if let Some(m) = found {
        t.party = m.party.clone();
        if t.state.is_empty() {
            t.state = m.state.clone();
        }
    }
}

impl Service {
    fn congress_status(&self) -> CongressStatus {
        let s = self.store();
        let mut st: CongressStatus = s.blob("congress:status").ok().flatten().and_then(|(_, j)| serde_json::from_str(&j).ok()).unwrap_or_default();
        st.trades = s.congress_count().unwrap_or(0);
        st
    }

    fn save_congress_status(&self, st: &CongressStatus) {
        if let Ok(j) = serde_json::to_string(st) {
            let _ = self.store().put_blob("congress:status", Utc::now().timestamp(), &j);
        }
    }

    fn congress_members(&self) -> Vec<Member> {
        self.store().blob("congress:members").ok().flatten().and_then(|(_, j)| src::parse_legislators(&j).ok()).unwrap_or_default()
    }

    /// Looks for new reports (every few hours) and reads up to [`PER_PASS`] of them. Returns how
    /// many trades were added; 0 also when switched off with the setting `congress=off`.
    pub async fn sync_congress(&self) -> usize {
        if self.store().setting("congress").ok().flatten().is_some_and(|v| v == "off") {
            return 0;
        }
        let now = Utc::now().timestamp();
        let mut status = self.congress_status();
        let mut queue: Vec<Pending> = self.store().blob("congress:queue").ok().flatten().and_then(|(_, j)| serde_json::from_str(&j).ok()).unwrap_or_default();

        // The members list (party and state), weekly.
        let members_at = self.store().blob("congress:members").ok().flatten().map(|(at, _)| at);
        if members_at.is_none_or(|at| now - at > 7 * 86400) {
            if let Ok(j) = src::fetch_legislators(&self.client).await {
                let _ = self.store().put_blob("congress:members", now, &j);
            }
        }

        let due = self.store().fetched_at("congress-index").ok().flatten().is_none_or(|at| now - at > INDEX_EVERY);
        let mut errors = Vec::new();
        if due {
            let mut found: Vec<Pending> = Vec::new();
            for year in FIRST_YEAR..=Utc::now().year() {
                // Past years' lists rarely change: read them once a week.
                let key = format!("congress-house-{year}");
                if year < Utc::now().year() - 1 && self.store().fetched_at(&key).ok().flatten().is_some_and(|at| now - at < 7 * 86400) {
                    continue;
                }
                match src::fetch_house_index(&self.client, year).await {
                    Ok(list) => {
                        let _ = self.store().mark_fetch(&key, now);
                        found.extend(list.into_iter().map(|f| Pending { chamber: "House".into(), id: f.doc_id, name: f.name, state: f.state_dst, filed: f.filed, year: f.year, path: String::new() }));
                    }
                    Err(e) => errors.push(format!("House {year}: {e}")),
                }
            }
            // Turned away: once a day is enough to see whether it changed its mind.
            let refused = status.senate.is_some() && self.store().fetched_at(SENATE_ASKED).ok().flatten().is_some_and(|at| now - at < 86_400 - 3600);
            let session = if refused { None } else { Some(src::SenateSession::open().await) };
            if let Some(s) = &session {
                let _ = self.store().mark_fetch(SENATE_ASKED, now);
                status.senate = s.as_ref().err().map(|e| e.to_string());
            }
            match session {
                Some(Ok(sess)) => {
                    let since = format!("01/01/{FIRST_YEAR}");
                    let mut start = 0;
                    loop {
                        match sess.list(start, 100, &since).await {
                            Ok((total, page)) => {
                                let n = page.len();
                                for f in page {
                                    if f.is_paper() {
                                        if self.store().fetched_at(&format!("cg:{}", f.id())).ok().flatten().is_none() {
                                            let _ = self.store().mark_fetch(&format!("cg:{}", f.id()), now);
                                            status.paper += 1;
                                        }
                                        continue;
                                    }
                                    found.push(Pending { chamber: "Senate".into(), id: f.id(), name: f.name, state: String::new(), filed: f.filed, year: 0, path: f.path });
                                }
                                start += n;
                                if n == 0 || start >= total || start > 20_000 {
                                    break;
                                }
                            }
                            Err(e) => {
                                status.senate = Some(e.to_string());
                                errors.push(format!("Senate: {e}"));
                                break;
                            }
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    }
                }
                Some(Err(e)) => errors.push(format!("Senate: {e}")),
                None => {}
            }
            let _ = self.store().mark_fetch("congress-index", now);
            status.checked_at = Some(now);
            for p in found {
                let done = self.store().fetched_at(&format!("cg:{}", p.id)).ok().flatten().is_some();
                if !done && !queue.iter().any(|q| q.id == p.id) {
                    queue.push(p);
                }
            }
            // Newest first, so recent trades show up soon.
            queue.sort_by(|a, b| b.filed.cmp(&a.filed));
        }

        // Read some reports.
        let members = self.congress_members();
        let mut senate: Option<src::SenateSession> = None;
        let mut added = 0;
        let take: Vec<Pending> = queue.iter().take(PER_PASS).cloned().collect();
        for p in &take {
            let mut trades = match p.chamber.as_str() {
                "House" => {
                    let f = HouseFiling { doc_id: p.id.clone(), name: p.name.clone(), state_dst: p.state.clone(), filed: p.filed.clone(), year: p.year };
                    match src::fetch_house_pdf(&self.client, &f).await {
                        Ok(bytes) => match crate::reports::pdf_pages(&bytes) {
                            Ok(pages) => src::parse_house_ptr(&pages.join("\n"), &f),
                            Err(_) => {
                                status.paper += 1;
                                vec![]
                            }
                        },
                        Err(e) => {
                            errors.push(format!("House report {}: {e}", p.id));
                            continue;
                        }
                    }
                }
                _ => {
                    if senate.is_none() {
                        senate = src::SenateSession::open().await.ok();
                    }
                    let Some(sess) = &senate else {
                        errors.push("Senate: could not open the search site".into());
                        break;
                    };
                    let f = SenateFiling { name: p.name.clone(), path: p.path.clone(), filed: p.filed.clone() };
                    match sess.report(&f).await {
                        Ok(t) => t,
                        Err(e) => {
                            errors.push(format!("Senate report: {e}"));
                            continue;
                        }
                    }
                }
            };
            for t in &mut trades {
                party_for(&members, t);
            }
            added += trades.len();
            {
                let mut s = self.store();
                let _ = s.put_congress(&trades);
                let _ = s.mark_fetch(&format!("cg:{}", p.id), now);
            }
            queue.retain(|q| q.id != p.id);
            status.reports_read += 1;
            tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
        }
        if let Ok(j) = serde_json::to_string(&queue) {
            let _ = self.store().put_blob("congress:queue", now, &j);
        }
        status.waiting = queue.len();
        status.error = if errors.is_empty() { None } else { Some(errors.into_iter().take(3).collect::<Vec<_>>().join("; ")) };
        self.save_congress_status(&status);
        added
    }

    /// Reports still waiting to be read (the poller reads faster while there are many).
    pub fn congress_waiting(&self) -> usize {
        self.congress_status().waiting
    }

    /// The Congress page or box: trades matching the query, with monthly totals and the
    /// biggest traders and shares.
    pub fn congress(&self, q: &CongressQuery) -> CongressView {
        let since = if q.days > 0 { (Utc::now() - Duration::days(q.days)).format("%Y-%m-%d").to_string() } else { String::new() };
        let sym = q.symbol.as_deref().filter(|s| !s.is_empty()).map(|s| s.to_uppercase());
        let mut trades = self.store().congress(&since, sym.as_deref()).unwrap_or_default();
        let watched: Vec<String> = if q.watched { self.store().watched_symbols().unwrap_or_default() } else { vec![] };
        let member = q.member.as_deref().map(|m| m.trim().to_lowercase()).filter(|m| !m.is_empty());
        trades.retain(|t| {
            member.as_ref().is_none_or(|m| t.member.to_lowercase().contains(m))
                && q.chamber.as_ref().is_none_or(|c| c.is_empty() || &t.chamber == c)
                && q.side.as_deref().is_none_or(|s| match s {
                    "buy" => t.side == Side::Buy,
                    "sell" => t.side == Side::Sell,
                    _ => true,
                })
                && (!q.watched || watched.contains(&t.symbol))
        });
        let months = by_month(&trades);
        let members = by_member(&trades, 40);
        let symbols = by_symbol(&trades, 40);
        let matched = trades.len();
        trades.truncate(if q.limit == 0 { 1500 } else { q.limit });
        CongressView { trades, matched, months, members, symbols, status: self.congress_status() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trade(chamber: &str, member: &str, state: &str) -> Trade {
        Trade {
            chamber: chamber.into(),
            member: member.into(),
            state: state.into(),
            party: String::new(),
            ticker: "ZZZQ".into(),
            symbol: "ZZZQ".into(),
            asset: "Zedcorp".into(),
            side: Side::Buy,
            partial: false,
            owner: "Self".into(),
            traded: "2026-01-02".into(),
            filed: "2026-01-20".into(),
            low: 1001.0,
            high: 15000.0,
            doc: "1".into(),
        }
    }

    #[test]
    fn parties() {
        let m = |first: &str, last: &str, state: &str, d: Option<u32>, chamber: &str, party: &str| Member { first: first.into(), last: last.into(), nickname: String::new(), state: state.into(), district: d, chamber: chamber.into(), party: party.into() };
        let members = [m("Alex", "Demo", "ZZ", Some(3), "House", "I"), m("Pat", "Example", "ZY", None, "Senate", "D"), m("Kim", "Example", "ZX", None, "Senate", "R")];
        let mut t = trade("House", "Alex Demo", "ZZ03");
        party_for(&members, &mut t);
        assert_eq!(t.party, "I");
        let mut t = trade("Senate", "Pat Example, Jr.", "");
        party_for(&members, &mut t);
        assert_eq!((t.party.as_str(), t.state.as_str()), ("D", "ZY"));
        let mut t = trade("Senate", "Lee Nobody", "");
        party_for(&members, &mut t);
        assert_eq!(t.party, "");
    }

    #[test]
    fn page_filters() {
        let svc = Service::with_store(mm_store::Store::open_in_memory().unwrap(), std::env::temp_dir());
        let mut a = trade("House", "Alex Demo", "ZZ03");
        a.traded = Utc::now().format("%Y-%m-%d").to_string();
        a.filed = a.traded.clone();
        let mut b = trade("Senate", "Pat Example", "ZY");
        b.symbol = "ZZW".into();
        b.side = Side::Sell;
        b.traded = a.traded.clone();
        b.filed = a.traded.clone();
        svc.store().put_congress(&[a, b]).unwrap();
        let v = svc.congress(&CongressQuery { days: 30, ..Default::default() });
        assert_eq!(v.matched, 2);
        assert_eq!(v.members.len(), 2);
        let v = svc.congress(&CongressQuery { side: Some("sell".into()), ..Default::default() });
        assert_eq!(v.trades[0].member, "Pat Example");
        let v = svc.congress(&CongressQuery { symbol: Some("zzzq".into()), ..Default::default() });
        assert_eq!(v.matched, 1);
        let v = svc.congress(&CongressQuery { member: Some("pat".into()), chamber: Some("House".into()), ..Default::default() });
        assert_eq!(v.matched, 0);
    }
}
