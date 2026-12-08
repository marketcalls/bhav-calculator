//! Reference data the SPAN calculator needs besides the SPAN file: lot sizes,
//! ELM rates, underlying prices and the trade date. NSE's files are cached in
//! `data/span`, and every piece has an offline fallback, so a SPAN file always
//! loads; the status then says what was used.
//!
//! Also the rules for the uploaded files kept in `data/span`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Datelike, Days, Local, NaiveDate, Weekday};

use super::book::{Source, SourceKind};
use super::catalog::LotTable;
use super::exposure::ElmRates;
use super::model::SpanFile;
use crate::commands::AppState;
use crate::fetch::{Fetched, Fetcher};
use crate::pipeline::{DayStatus, Pipeline, exchange_today};

pub const LOTS_URL: &str = "https://nsearchives.nseindia.com/content/fo/fo_mktlots.csv";
pub const LOTS_FILE: &str = "fo_mktlots.csv";
/// NSE's lot size file compiled into the app, the offline fallback.
pub const BUNDLED_LOTS: &str = include_str!("fo_mktlots.csv");
pub const BUNDLED_LOTS_DATE: &str = "08-Dec-2026";
/// The page where NSE publishes the daily SPAN files.
pub const NSE_REPORTS_URL: &str = "https://www.nseindia.com/all-reports-derivatives";

const LOTS_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const FETCH_TIMEOUT: Duration = Duration::from_secs(20);
const BHAVCOPY_TIMEOUT: Duration = Duration::from_secs(60);
/// Holiday lists used for the trade date, preferred first.
const HOLIDAY_SEGMENTS: [&str; 2] = ["FO", "CM"];
/// Longest run of closed days looked through for the next trading day.
const MAX_CLOSED_DAYS: u64 = 40;
/// ELM rates are read without index symbols; the caller adds them from the lot sizes.
const NO_INDICES: [&str; 0] = [];

/// A piece of reference data, where it came from, and what the user should know.
pub struct Loaded<T> {
    pub value: T,
    pub source: Source,
    pub warnings: Vec<String>,
}

/// File name of NSE's ELM rates for a business date: `ael_07122026.csv`.
pub fn ael_name(date: NaiveDate) -> String {
    format!("ael_{}.csv", date.format("%d%m%Y"))
}

pub fn ael_url(date: NaiveDate) -> String {
    format!(
        "https://nsearchives.nseindia.com/archives/exp_lim/{}",
        ael_name(date)
    )
}

fn day_label(date: NaiveDate) -> String {
    date.format("%d-%b-%Y").to_string()
}

/// Downloads a CSV file from NSE within a time limit. The error is a short reason.
async fn download_csv(fetcher: &Fetcher, url: &str) -> Result<String, String> {
    match tokio::time::timeout(FETCH_TIMEOUT, fetcher.fetch_csv(url)).await {
        Err(_) => Err("NSE did not respond in time".into()),
        Ok(Err(err)) => Err(format!("{err:#}")),
        Ok(Ok(Fetched::Missing)) => Err("NSE has not published it".into()),
        Ok(Ok(Fetched::Found(bytes))) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
    }
}

/// When a cached file was saved, and that time as text.
fn saved_at(path: &Path) -> Option<(SystemTime, String)> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let local: DateTime<Local> = modified.into();
    Some((modified, local.format("%d-%b-%Y %H:%M").to_string()))
}

fn save(path: &Path, text: &str) {
    if let Err(err) = std::fs::write(path, text) {
        log::warn!("could not save {}: {err}", path.display());
    }
}

pub fn bundled_lots() -> LotTable {
    LotTable::parse(BUNDLED_LOTS).unwrap_or_default()
}

/// NSE's lot sizes: the cached copy while it is less than a day old, else a
/// fresh download, else the stale copy, else the list built into the app.
pub(crate) async fn lot_sizes(fetcher: &Fetcher, span_dir: &Path) -> Loaded<LotTable> {
    let path = span_dir.join(LOTS_FILE);
    let cached = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| LotTable::parse(&text).ok())
        .zip(saved_at(&path));
    if let Some((table, (modified, when))) = &cached {
        let age = SystemTime::now()
            .duration_since(*modified)
            .unwrap_or_default();
        if age < LOTS_MAX_AGE {
            return Loaded {
                value: table.clone(),
                source: Source::new(SourceKind::Cache, format!("NSE lot sizes saved {when}")),
                warnings: Vec::new(),
            };
        }
    }
    let downloaded = download_csv(fetcher, LOTS_URL).await.and_then(|text| {
        LotTable::parse(&text)
            .map(|table| (table, text))
            .map_err(|err| err.to_string())
    });
    match (downloaded, cached) {
        (Ok((table, text)), _) => {
            save(&path, &text);
            Loaded {
                value: table,
                source: Source::new(SourceKind::Nse, "NSE lot sizes, downloaded now"),
                warnings: Vec::new(),
            }
        }
        (Err(reason), Some((table, (_, when)))) => Loaded {
            value: table,
            source: Source::new(SourceKind::Cache, format!("NSE lot sizes saved {when}")),
            warnings: vec![format!(
                "Could not refresh the lot sizes from NSE ({reason}), so the copy saved {when} is used."
            )],
        },
        (Err(reason), None) => Loaded {
            value: bundled_lots(),
            source: Source::new(
                SourceKind::Bundled,
                format!("NSE lot sizes of {BUNDLED_LOTS_DATE}, built into the app"),
            ),
            warnings: vec![format!(
                "Could not download the lot sizes from NSE ({reason}), so the list of {BUNDLED_LOTS_DATE} built into the app is used."
            )],
        },
    }
}

/// NSE's ELM rates for the business date: the cached file, else a download,
/// else standard rates. Index symbols are added by the caller.
pub(crate) async fn elm_rates(
    fetcher: &Fetcher,
    span_dir: &Path,
    business: NaiveDate,
) -> Loaded<ElmRates> {
    let name = ael_name(business);
    let path = span_dir.join(&name);
    if let Ok(text) = std::fs::read_to_string(&path)
        && let Ok(rates) = ElmRates::parse_ael(&text, NO_INDICES)
    {
        return Loaded {
            value: rates,
            source: Source::new(
                SourceKind::Cache,
                format!("NSE ELM rates {name}, saved earlier"),
            ),
            warnings: Vec::new(),
        };
    }
    let downloaded = download_csv(fetcher, &ael_url(business))
        .await
        .and_then(|text| {
            ElmRates::parse_ael(&text, NO_INDICES)
                .map(|rates| (rates, text))
                .map_err(|err| err.to_string())
        });
    match downloaded {
        Ok((rates, text)) => {
            save(&path, &text);
            Loaded {
                value: rates,
                source: Source::new(
                    SourceKind::Nse,
                    format!("NSE ELM rates {name}, downloaded now"),
                ),
                warnings: Vec::new(),
            }
        }
        Err(reason) => Loaded {
            value: ElmRates::new(NO_INDICES),
            source: Source::new(
                SourceKind::Default,
                "Standard rates: 2% for indices, 3.5% for stocks, 5.25% for short stock options far out of the money",
            ),
            warnings: vec![format!(
                "Could not get NSE's ELM rates for {} ({reason}), so standard rates are used. Stocks with additional ELM will show too little exposure margin.",
                day_label(business)
            )],
        },
    }
}

/// The EQ closes of a business date, by symbol.
pub(crate) struct Closes {
    pub prices: HashMap<String, f64>,
    /// Why there are none, when `prices` is empty.
    pub reason: String,
}

/// The EQ closes of the business date in `nse.db`; when that day is not
/// stored, its bhavcopy is downloaded first. Needs nothing else that a load
/// fetches, so it runs alongside the lot sizes, ELM rates and holidays.
pub(crate) async fn business_day_closes(state: &AppState, business: NaiveDate) -> Closes {
    let pipeline = state.pipeline();
    let read = |pipeline: &Pipeline| {
        pipeline.db.eq_closes(business).unwrap_or_else(|err| {
            log::warn!("could not read the closes of {business}: {err:#}");
            HashMap::new()
        })
    };
    let mut prices = read(pipeline);
    let mut reason = String::from("not stored");
    if prices.is_empty() {
        if state.is_downloading() {
            reason = "a bhavcopy download is running".into();
        } else {
            let download = pipeline.process_day(business, exchange_today(), false, |_| {});
            match tokio::time::timeout(BHAVCOPY_TIMEOUT, download).await {
                Ok(result) if matches!(result.status, DayStatus::Saved | DayStatus::Exists) => {
                    prices = read(pipeline);
                }
                Ok(result) => reason = result.message,
                Err(_) => reason = "NSE did not respond in time".into(),
            }
        }
    }
    Closes { prices, reason }
}

/// Prices for short option exposure: the EQ close of the business date for
/// stocks, the SPAN file's price for indices and for any stock without a close.
pub(crate) fn underlying_prices(
    file: &SpanFile,
    lots: &LotTable,
    business: NaiveDate,
    closes: Closes,
) -> Loaded<HashMap<String, f64>> {
    let label = day_label(business);
    let Closes {
        prices: closes,
        reason,
    } = closes;
    if closes.is_empty() {
        return Loaded {
            value: HashMap::new(),
            source: Source::new(SourceKind::Span, "Underlying prices in the SPAN file"),
            warnings: vec![format!(
                "No bhavcopy for {label} ({reason}), so short stock options use the SPAN file's underlying prices."
            )],
        };
    }
    let mut stocks: Vec<&String> = file
        .commodities
        .keys()
        .filter(|code| lots.contains(code) && !lots.is_index(code))
        .collect();
    stocks.sort();
    let mut prices = HashMap::new();
    let mut missing = Vec::new();
    for symbol in stocks {
        match closes.get(symbol.as_str()) {
            Some(&close) if close > 0.0 => {
                prices.insert(symbol.clone(), close);
            }
            _ => missing.push(symbol.as_str()),
        }
    }
    let mut warnings = Vec::new();
    if !missing.is_empty() {
        let mut names = missing
            .iter()
            .take(5)
            .copied()
            .collect::<Vec<_>>()
            .join(", ");
        if missing.len() > 5 {
            names.push_str(&format!(" and {} more", missing.len() - 5));
        }
        warnings.push(format!(
            "No EQ close on {label} for {names}, so the SPAN file's underlying price is used instead."
        ));
    }
    Loaded {
        value: prices,
        source: Source::new(
            SourceKind::Bhavcopy,
            format!("Stock closes of {label} from the bhavcopy, index prices from the SPAN file"),
        ),
        warnings,
    }
}

/// The trade date with any warning about how it was found.
pub(crate) async fn trade_date(
    pipeline: &Pipeline,
    business: NaiveDate,
    is_settlement: bool,
) -> (NaiveDate, Vec<String>) {
    if !is_settlement {
        return (business, Vec::new());
    }
    let year = business.year();
    let pick = || {
        HOLIDAY_SEGMENTS
            .into_iter()
            .find(|segment| pipeline.db.has_holiday_list(segment, year).unwrap_or(false))
    };
    let mut segment = pick();
    if segment.is_none() {
        match tokio::time::timeout(FETCH_TIMEOUT, pipeline.refresh_holidays()).await {
            Ok(Ok(_)) => segment = pick(),
            Ok(Err(err)) => log::warn!("could not refresh the holiday list: {err:#}"),
            Err(_) => log::warn!("the holiday list did not arrive in time"),
        }
    }
    let mut warnings = Vec::new();
    let holidays: HashSet<NaiveDate> = match segment {
        Some(segment) => {
            let to = business + Days::new(MAX_CLOSED_DAYS);
            pipeline
                .db
                .holidays_between(segment, business, to)
                .unwrap_or_default()
                .iter()
                .filter_map(|h| h.day())
                .collect()
        }
        None => {
            warnings.push(
                "NSE's holiday list is not available, so only weekends were skipped to find the trade date."
                    .to_string(),
            );
            HashSet::new()
        }
    };
    (trade_date_for(business, true, &holidays), warnings)
}

/// The trade date of a SPAN file: the business date for an intraday file; for
/// a settlement file, the next day that is neither a weekend nor a holiday.
pub fn trade_date_for(
    business: NaiveDate,
    is_settlement: bool,
    holidays: &HashSet<NaiveDate>,
) -> NaiveDate {
    if !is_settlement {
        return business;
    }
    let mut day = business;
    for _ in 0..MAX_CLOSED_DAYS {
        let Some(next) = day.succ_opt() else {
            break;
        };
        day = next;
        if !matches!(day.weekday(), Weekday::Sat | Weekday::Sun) && !holidays.contains(&day) {
            return day;
        }
    }
    day
}

/// A safe name for keeping an uploaded file in `data/span`: the file name only,
/// limited to letters, digits, dots, hyphens and underscores, ending in `.zip`
/// or `.spn` to match the content.
pub fn sanitize_file_name(original: &str, is_zip: bool) -> String {
    let base = original.rsplit(['/', '\\']).next().unwrap_or("").trim();
    let mut name: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    name = name.trim_start_matches(['.', '_']).to_string();
    name.truncate(120);
    let extension = if is_zip { ".zip" } else { ".spn" };
    if !name.to_ascii_lowercase().ends_with(extension) {
        if name.is_empty() {
            name.push_str("span");
        }
        name.push_str(extension);
    }
    name
}

/// The first date written as 8 digits (YYYYMMDD) in a file name.
pub fn business_date_in_name(name: &str) -> Option<NaiveDate> {
    let bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i - start == 8
                && let Ok(date) = NaiveDate::parse_from_str(&name[start..i], "%Y%m%d")
            {
                return Some(date);
            }
        } else {
            i += 1;
        }
    }
    None
}

pub fn is_span_file_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".zip") || lower.ends_with(".spn")
}

/// SPAN files kept in `data/span`, newest business date first (then the most
/// recently saved).
pub fn stored_span_files(span_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(span_dir) else {
        return Vec::new();
    };
    let mut files: Vec<(Option<NaiveDate>, SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if !is_span_file_name(&name) {
                return None;
            }
            let modified = e
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            Some((business_date_in_name(&name), modified, e.path()))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    files.into_iter().map(|(_, _, path)| path).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn trade_date_rule() {
        let none = HashSet::new();
        // Monday settlement file: Tuesday.
        assert_eq!(trade_date_for(d(2026, 12, 7), true, &none), d(2026, 12, 8));
        // Friday: the next Monday.
        assert_eq!(trade_date_for(d(2026, 12, 4), true, &none), d(2026, 12, 7));
        // Intraday files are for their own day.
        assert_eq!(trade_date_for(d(2026, 12, 7), false, &none), d(2026, 12, 7));
        // Thursday 24 Dec with Christmas on Friday: Monday 28 Dec.
        let christmas: HashSet<_> = [d(2026, 12, 25)].into();
        assert_eq!(
            trade_date_for(d(2026, 12, 24), true, &christmas),
            d(2026, 12, 28)
        );
        // Holidays in a row and a weekend.
        let run: HashSet<_> = [d(2026, 3, 3), d(2026, 3, 4), d(2026, 3, 9)].into();
        assert_eq!(trade_date_for(d(2026, 3, 2), true, &run), d(2026, 3, 5));
        assert_eq!(trade_date_for(d(2026, 3, 6), true, &run), d(2026, 3, 10));
    }

    #[test]
    fn file_names() {
        assert_eq!(
            sanitize_file_name("nsccl.20261207.s.zip", true),
            "nsccl.20261207.s.zip"
        );
        assert_eq!(
            sanitize_file_name("C:\\Users\\me\\Downloads\\nsccl.20261207.s (1).zip", true),
            "nsccl.20261207.s__1_.zip"
        );
        assert_eq!(sanitize_file_name("../../etc/passwd", false), "passwd.spn");
        assert_eq!(sanitize_file_name("..", true), "span.zip");
        assert_eq!(
            sanitize_file_name("nsccl.20261207.i1.SPN", false),
            "nsccl.20261207.i1.SPN"
        );
        assert_eq!(sanitize_file_name("span", true), "span.zip");
        assert_eq!(
            business_date_in_name("nsccl.20261207.s.zip"),
            Some(d(2026, 12, 7))
        );
        assert_eq!(business_date_in_name("x123456789.spn"), None);
        assert_eq!(business_date_in_name("nsccl.20261399.s.zip"), None);
        assert!(is_span_file_name("a.ZIP") && !is_span_file_name("fo_mktlots.csv"));
    }

    #[test]
    fn newest_stored_file_first() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "nsccl.20261204.s.zip",
            "nsccl.20261207.s.zip",
            "nsccl.20261205.s.spn",
            "fo_mktlots.csv",
            "ael_07122026.csv",
        ] {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        std::fs::create_dir(dir.path().join("nsccl.20261208.s.zip")).unwrap();
        let names: Vec<String> = stored_span_files(dir.path())
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "nsccl.20261207.s.zip",
                "nsccl.20261205.s.spn",
                "nsccl.20261204.s.zip"
            ]
        );
        assert!(stored_span_files(&dir.path().join("missing")).is_empty());
    }

    #[test]
    fn bundled_lot_sizes_parse() {
        let lots = bundled_lots();
        assert!(lots.len() > 150, "{}", lots.len());
        assert_eq!(lots.lot("NIFTY", 2026, 12), Some(65));
        assert_eq!(lots.lot("RELIANCE", 2026, 12), Some(500));
        let indices: Vec<&str> = lots.indices().collect();
        assert_eq!(
            indices,
            [
                "BANKNIFTY",
                "FINNIFTY",
                "MIDCPNIFTY",
                "NIFTY",
                "NIFTYFPI",
                "NIFTYNXT50"
            ]
        );
    }

    #[test]
    fn ael_address() {
        assert_eq!(
            ael_url(d(2026, 12, 7)),
            "https://nsearchives.nseindia.com/archives/exp_lim/ael_07122026.csv"
        );
    }
}
