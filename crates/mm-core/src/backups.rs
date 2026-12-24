//! When to make a backup and which old ones to keep. A backup's name says when it was made, in the
//! PC's own time: `marketmonitor-2031-02-05-031200.db`.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};
use std::collections::HashSet;

const HEAD: &str = "marketmonitor-";
const TAIL: &str = ".db";

pub fn name_of(at: NaiveDateTime) -> String {
    format!("{HEAD}{}{TAIL}", at.format("%Y-%m-%d-%H%M%S"))
}

/// When a file was made, from its name. `None` for any other file.
pub fn made_at(name: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(name.strip_prefix(HEAD)?.strip_suffix(TAIL)?, "%Y-%m-%d-%H%M%S").ok()
}

/// The time to name a new backup after: now, or the first second after it that has none. One made
/// in the same second must never take another's place.
pub fn free(made: &[NaiveDateTime], now: NaiveDateTime) -> NaiveDateTime {
    let mut at = now;
    while made.iter().any(|m| name_of(*m) == name_of(at)) {
        at += Duration::seconds(1);
    }
    at
}

/// One a day: due when none has been made today. A PC that is off at night makes it when it is on.
pub fn due(made: &[NaiveDateTime], today: NaiveDate) -> bool {
    !made.iter().any(|m| m.date() == today)
}

/// The backups no longer needed. Kept: all of the last 7 days, then the newest of each week for 8
/// weeks, then the newest of each month for a year. The newest is always kept, however old.
pub fn surplus(made: &[NaiveDateTime], today: NaiveDate) -> Vec<NaiveDateTime> {
    let mut list = made.to_vec();
    list.sort();
    list.reverse();
    let (mut weeks, mut months) = (HashSet::new(), HashSet::new());
    let mut out = Vec::new();
    for (i, m) in list.iter().enumerate() {
        let age = (today - m.date()).num_days();
        let week = m.date().iso_week();
        // The newest of a week or month comes first, so later ones find it taken.
        let first_of_week = weeks.insert((week.year(), week.week()));
        let first_of_month = months.insert((m.year(), m.month()));
        let keep = i == 0 || age < 7 || (age < 63 && first_of_week) || (age < 366 && first_of_month);
        if !keep {
            out.push(*m);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn names_say_when() {
        assert_eq!(name_of(t("2031-02-05 03:12")), "marketmonitor-2031-02-05-031200.db");
        assert_eq!(made_at("marketmonitor-2031-02-05-031200.db"), Some(t("2031-02-05 03:12")));
        assert_eq!(made_at("marketmonitor.db"), None);
        assert_eq!(made_at("marketmonitor-notes.db"), None);
        assert_eq!(made_at("marketmonitor-2031-02-05-031200.db.part"), None);
    }

    #[test]
    fn a_name_is_used_once() {
        let now = t("2031-02-05 03:12");
        assert_eq!(free(&[], now), now);
        assert_eq!(free(&[now, now + Duration::seconds(1)], now), now + Duration::seconds(2));
    }

    #[test]
    fn one_a_day() {
        let today = t("2031-02-05 00:00").date();
        assert!(due(&[], today));
        assert!(due(&[t("2031-02-04 23:59")], today));
        assert!(!due(&[t("2031-02-04 23:59"), t("2031-02-05 00:10")], today));
    }

    #[test]
    fn old_ones_thin_out() {
        let today = t("2031-06-30 00:00").date();
        // One every day for 400 days.
        let all: Vec<_> = (0..400).map(|n| t("2031-06-30 03:00") - Duration::days(n)).collect();
        let gone: HashSet<_> = surplus(&all, today).into_iter().collect();
        let kept: Vec<_> = all.iter().filter(|m| !gone.contains(m)).collect();
        assert!(kept[..7].iter().enumerate().all(|(n, m)| **m == all[n]), "the last week stays whole");
        assert!((20..=28).contains(&kept.len()), "{} kept", kept.len());
        assert!((today - kept[kept.len() - 1].date()).num_days() > 300);
        // Doing it every day ends up the same as doing it once.
        let mut daily: Vec<NaiveDateTime> = vec![];
        for m in all.iter().rev() {
            daily.push(*m);
            let old: HashSet<_> = surplus(&daily, m.date()).into_iter().collect();
            daily.retain(|x| !old.contains(x));
        }
        assert!(daily.len() >= 20 && (today - daily[0].date()).num_days() > 300, "{} left", daily.len());
        // The only one there is stays, however old.
        assert!(surplus(&[t("2029-01-01 03:00")], today).is_empty());
    }
}
