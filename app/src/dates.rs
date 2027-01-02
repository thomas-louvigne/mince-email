//! Dates as they are shown, in the time of this computer.

use chrono::{DateTime, Local, NaiveDate};

fn local(date: i64) -> DateTime<Local> { DateTime::from_timestamp(date, 0).unwrap_or_default().with_timezone(&Local) }

/// In a list: the time today, the day this year or in the last six months, else the date.
pub fn short(date: i64) -> String { short_on(local(date), Local::now().date_naive()) }

fn short_on(d: DateTime<Local>, today: NaiveDate) -> String {
    use chrono::Datelike;
    let day = d.date_naive();
    d.format(if day == today { "%H:%M" } else if day.year() == today.year() || (0..180).contains(&(today - day).num_days()) { "%d/%m" } else { "%d/%m/%y" }).to_string()
}

pub fn long(date: i64) -> String { local(date).format("%Y-%m-%d %H:%M").to_string() }

#[cfg(test)]
#[test]
fn shorter_when_closer() {
    let d = local(1_797_502_800);
    let day = d.date_naive();
    assert_eq!(short_on(d, day).len(), 5);
    assert!(short_on(d, day).contains(':'));
    assert_eq!(short_on(d, NaiveDate::from_ymd_opt(2026, 1, 1).unwrap()), "17/12");
    assert_eq!(short_on(d, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()), "17/12");
    assert_eq!(short_on(d, NaiveDate::from_ymd_opt(2027, 7, 1).unwrap()), "17/12/26");
    assert!(long(1_797_502_800).starts_with("2026-12-17"));
    assert!(!short(0).is_empty());
}
