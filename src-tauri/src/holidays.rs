//! NSE trading holidays, from the list NSE publishes for each market segment.
//!
//! The equity segment (CM) decides which days have a bhavcopy: none on a
//! holiday, except days NSE marks with "*", which have a special session such
//! as Muhurat trading on Diwali, sometimes even on a weekend.

use std::collections::BTreeMap;

use anyhow::{Context, Result, bail};
use chrono::{Datelike, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};

/// NSE's trading holiday list. NSE moved its site to nseindia.in in 2026; the
/// old address is kept as a fallback in case that changes again.
pub const HOLIDAY_SOURCES: [&str; 2] = [
    "https://www.nseindia.in/api/holiday-master?type=trading",
    "https://www.nseindia.com/api/holiday-master?type=trading",
];

/// The page on NSE's site that shows the list, sent as the referer.
pub const HOLIDAY_PAGE: &str = "https://www.nseindia.in/resources/exchange-communication-holidays";

/// The capital market (equity) segment, the one the bhavcopy comes from.
pub const EQUITY_SEGMENT: &str = "CM";

/// One holiday of one segment, as stored in `market_holidays`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Holiday {
    pub segment: String,
    /// YYYY-MM-DD.
    pub date: String,
    /// Day name, worked out from the date.
    pub weekday: String,
    pub description: String,
    pub morning_session: Option<String>,
    pub evening_session: Option<String>,
}

impl Holiday {
    pub fn day(&self) -> Option<NaiveDate> {
        NaiveDate::parse_from_str(&self.date, "%Y-%m-%d").ok()
    }

    pub fn on_weekend(&self) -> bool {
        self.day()
            .is_some_and(|d| matches!(d.weekday(), Weekday::Sat | Weekday::Sun))
    }

    /// NSE marks a holiday that still has a trading session (Muhurat trading)
    /// with "*", or lists the session times.
    pub fn special_session(&self) -> bool {
        self.description.trim_end().ends_with('*')
            || self.morning_session.is_some()
            || self.evening_session.is_some()
    }
}

#[derive(Deserialize)]
struct RawHoliday {
    #[serde(rename = "tradingDate")]
    trading_date: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    morning_session: Option<serde_json::Value>,
    #[serde(default)]
    evening_session: Option<serde_json::Value>,
}

fn session_text(value: Option<serde_json::Value>) -> Option<String> {
    match value? {
        serde_json::Value::Null => None,
        serde_json::Value::String(text) => Some(text.trim().to_string()).filter(|t| !t.is_empty()),
        other => Some(other.to_string()),
    }
}

/// Reads NSE's holiday JSON: an object with one list per segment code.
pub fn parse_holidays(json: &[u8]) -> Result<Vec<Holiday>> {
    let segments: BTreeMap<String, Vec<RawHoliday>> =
        serde_json::from_slice(json).context("NSE's holiday list is not in the expected format")?;

    let mut holidays: BTreeMap<(String, String), Holiday> = BTreeMap::new();
    for (segment, entries) in segments {
        let segment = segment.trim().to_uppercase();
        if segment.is_empty() {
            continue;
        }
        for entry in entries {
            let date = NaiveDate::parse_from_str(entry.trading_date.trim(), "%d-%b-%Y")
                .with_context(|| {
                    format!(
                        "NSE listed a holiday with an unreadable date \"{}\"",
                        entry.trading_date
                    )
                })?;
            let description = entry
                .description
                .map(|d| d.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|d| !d.is_empty())
                .unwrap_or_else(|| "Holiday".to_string());
            let holiday = Holiday {
                segment: segment.clone(),
                date: date.format("%Y-%m-%d").to_string(),
                weekday: date.format("%A").to_string(),
                description,
                morning_session: session_text(entry.morning_session),
                evening_session: session_text(entry.evening_session),
            };
            // Two entries for one day become one, with both names.
            holidays
                .entry((holiday.segment.clone(), holiday.date.clone()))
                .and_modify(|existing| {
                    if !existing
                        .description
                        .split(" / ")
                        .any(|d| d == holiday.description)
                    {
                        existing.description =
                            format!("{} / {}", existing.description, holiday.description);
                    }
                })
                .or_insert(holiday);
        }
    }

    if !holidays
        .keys()
        .any(|(segment, _)| segment == EQUITY_SEGMENT)
    {
        bail!("NSE's holiday list has no holidays for the equity segment");
    }
    Ok(holidays.into_values().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "CM": [
            {"tradingDate":"26-Jan-2026","weekDay":"Monday","description":"Republic Day","morning_session":null,"evening_session":null,"Sr_no":2},
            {"tradingDate":"08-Nov-2026","weekDay":"Sunday","description":"Diwali Laxmi Pujan*","morning_session":null,"evening_session":null,"Sr_no":17},
            {"tradingDate":"25-Dec-2026","weekDay":"Friday","description":"  Christmas ","morning_session":null,"evening_session":null,"Sr_no":20}
        ],
        "FO": [
            {"tradingDate":"25-Dec-2026","weekDay":"Friday","description":"Christmas","morning_session":"","evening_session":null,"Sr_no":1}
        ],
        "CD": [
            {"tradingDate":"19-Feb-2026","weekDay":"Thursday","description":"Chatrapati Shivaji Maharaj Jayanti","morning_session":"09:00 - 17:00","evening_session":null,"Sr_no":1}
        ]
    }"#;

    #[test]
    fn reads_every_segment() {
        let holidays = parse_holidays(SAMPLE.as_bytes()).unwrap();
        assert_eq!(holidays.len(), 5);

        let christmas = holidays
            .iter()
            .find(|h| h.segment == "CM" && h.date == "2026-12-25")
            .unwrap();
        assert_eq!(christmas.description, "Christmas");
        assert_eq!(christmas.weekday, "Friday");
        assert!(!christmas.on_weekend());
        assert!(!christmas.special_session());

        let diwali = holidays.iter().find(|h| h.date == "2026-11-08").unwrap();
        assert!(diwali.on_weekend());
        assert!(
            diwali.special_session(),
            "the asterisk marks Muhurat trading"
        );

        let fo = holidays.iter().find(|h| h.segment == "FO").unwrap();
        assert_eq!(fo.morning_session, None, "an empty session is no session");

        let cd = holidays.iter().find(|h| h.segment == "CD").unwrap();
        assert_eq!(cd.morning_session.as_deref(), Some("09:00 - 17:00"));
        assert!(cd.special_session());
    }

    #[test]
    fn rejects_a_list_without_equity_holidays() {
        let err = parse_holidays(br#"{"FO": []}"#).unwrap_err();
        assert!(format!("{err:#}").contains("equity"));
        assert!(parse_holidays(b"<html>Access Denied</html>").is_err());
    }

    #[test]
    fn rejects_unreadable_dates() {
        let json = br#"{"CM":[{"tradingDate":"2026-01-26","description":"Republic Day"}]}"#;
        assert!(parse_holidays(json).is_err());
    }
}
