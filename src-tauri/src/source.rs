//! Where NSE publishes the cash market bhavcopy, and how its files are named.

use chrono::{Datelike, NaiveDate};
use serde::Serialize;

const ARCHIVE_HOST: &str = "https://nsearchives.nseindia.com";

/// The two layouts NSE has used for the equity (cash market) bhavcopy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// UDiFF layout: BhavCopy_NSE_CM_0_0_0_YYYYMMDD_F_0000.csv.zip, available from 2024.
    Udiff,
    /// Original layout: cmDDMONYYYYbhav.csv.zip, discontinued after 5 July 2024.
    Legacy,
}

impl Format {
    pub fn as_str(self) -> &'static str {
        match self {
            Format::Udiff => "udiff",
            Format::Legacy => "legacy",
        }
    }

    /// File name of the zip archive NSE publishes for `date`.
    pub fn zip_name(self, date: NaiveDate) -> String {
        match self {
            Format::Udiff => format!(
                "BhavCopy_NSE_CM_0_0_0_{}_F_0000.csv.zip",
                date.format("%Y%m%d")
            ),
            Format::Legacy => format!(
                "cm{}bhav.csv.zip",
                date.format("%d%b%Y").to_string().to_uppercase()
            ),
        }
    }

    pub fn url(self, date: NaiveDate) -> String {
        match self {
            Format::Udiff => format!("{ARCHIVE_HOST}/content/cm/{}", self.zip_name(date)),
            Format::Legacy => format!(
                "{ARCHIVE_HOST}/content/historical/EQUITIES/{}/{}/{}",
                date.year(),
                date.format("%b").to_string().to_uppercase(),
                self.zip_name(date)
            ),
        }
    }
}

/// Last trading day for which NSE published the legacy layout.
fn last_legacy_day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2024, 7, 5).expect("valid date")
}

/// Layouts to try for a date, most likely first. Both layouts overlap in the
/// first half of 2024, so older dates fall back to UDiFF if the legacy file is missing.
pub fn candidates(date: NaiveDate) -> &'static [Format] {
    if date <= last_legacy_day() {
        &[Format::Legacy, Format::Udiff]
    } else {
        &[Format::Udiff]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn udiff_url_matches_nse_archive() {
        assert_eq!(
            Format::Udiff.url(d(2026, 12, 7)),
            "https://nsearchives.nseindia.com/content/cm/BhavCopy_NSE_CM_0_0_0_20261207_F_0000.csv.zip"
        );
    }

    #[test]
    fn legacy_url_matches_nse_archive() {
        assert_eq!(
            Format::Legacy.url(d(2024, 7, 5)),
            "https://nsearchives.nseindia.com/content/historical/EQUITIES/2024/JUL/cm05JUL2024bhav.csv.zip"
        );
    }

    #[test]
    fn candidates_switch_after_legacy_cutoff() {
        assert_eq!(candidates(d(2024, 7, 5)), &[Format::Legacy, Format::Udiff]);
        assert_eq!(candidates(d(2024, 7, 8)), &[Format::Udiff]);
    }
}
