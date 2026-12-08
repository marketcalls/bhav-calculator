//! SQLite storage (data/nse.db).
//!
//! `stock_prices` holds one row per stock, series and trading day. The two small
//! bookkeeping tables record which bhavcopy each day came from and which days NSE
//! has no file for, so repeated range downloads do not ask NSE again.
//! `market_holidays` keeps NSE's published trading holidays for every segment.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use anyhow::{Context, Result};
use chrono::{NaiveDate, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::holidays::{EQUITY_SEGMENT, Holiday};
use crate::parse::PriceRow;

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;

CREATE TABLE IF NOT EXISTS stock_prices (
    trade_date  TEXT    NOT NULL,
    symbol      TEXT    NOT NULL,
    series      TEXT    NOT NULL,
    isin        TEXT    NOT NULL,
    open        REAL    NOT NULL,
    high        REAL    NOT NULL,
    low         REAL    NOT NULL,
    close       REAL    NOT NULL,
    last        REAL    NOT NULL,
    prev_close  REAL    NOT NULL,
    volume      INTEGER NOT NULL,
    turnover    REAL    NOT NULL,
    trades      INTEGER NOT NULL,
    PRIMARY KEY (trade_date, symbol, series)
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS idx_stock_prices_symbol ON stock_prices (symbol, trade_date);

CREATE TABLE IF NOT EXISTS bhavcopy_files (
    trade_date   TEXT    PRIMARY KEY,
    format       TEXT    NOT NULL,
    source_url   TEXT    NOT NULL,
    zip_path     TEXT    NOT NULL,
    csv_path     TEXT    NOT NULL,
    file_rows    INTEGER NOT NULL,
    stored_rows  INTEGER NOT NULL,
    processed_at TEXT    NOT NULL
);

CREATE TABLE IF NOT EXISTS unavailable_days (
    trade_date TEXT PRIMARY KEY,
    checked_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS market_holidays (
    segment         TEXT NOT NULL,
    holiday_date    TEXT NOT NULL,
    weekday         TEXT NOT NULL,
    description     TEXT NOT NULL,
    morning_session TEXT,
    evening_session TEXT,
    fetched_at      TEXT NOT NULL,
    PRIMARY KEY (segment, holiday_date)
) WITHOUT ROWID;
";

pub struct FileRecord<'a> {
    pub format: &'a str,
    pub source_url: &'a str,
    pub zip_path: &'a Path,
    pub csv_path: &'a Path,
    pub file_rows: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub trading_days: i64,
    pub price_rows: i64,
    pub symbols: i64,
    pub first_date: Option<String>,
    pub last_date: Option<String>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayCoverage {
    pub date: String,
    /// Stored price rows, when the day's bhavcopy is in the database.
    pub rows: Option<i64>,
    /// NSE had no bhavcopy for this day when it was downloaded.
    pub unavailable: bool,
    /// The equity market holiday on this day, from NSE's holiday list.
    pub holiday: Option<String>,
    /// The holiday still has a trading session (Muhurat trading), so a bhavcopy exists.
    pub special_session: bool,
}

/// NSE's holidays for one segment and year, with what is needed to show them.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HolidayCalendar {
    pub segment: String,
    pub year: i32,
    pub holidays: Vec<HolidayRecord>,
    /// The first holiday on or after today that falls on a weekday, in any stored year.
    pub next: Option<HolidayRecord>,
    /// Segments and years stored, for choosing another list.
    pub segments: Vec<String>,
    pub years: Vec<i32>,
    /// When the list was last fetched from NSE (RFC 3339), if ever.
    pub fetched_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HolidayRecord {
    #[serde(flatten)]
    pub holiday: Holiday,
    pub on_weekend: bool,
    pub special_session: bool,
}

impl From<Holiday> for HolidayRecord {
    fn from(holiday: Holiday) -> Self {
        Self {
            on_weekend: holiday.on_weekend(),
            special_session: holiday.special_session(),
            holiday,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceQuery {
    /// One trading day (YYYY-MM-DD), or every stored day when absent.
    pub trade_date: Option<String>,
    /// Symbol prefix, case insensitive.
    pub symbol: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceRecord {
    pub trade_date: String,
    pub symbol: String,
    pub series: String,
    pub isin: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub last: f64,
    pub prev_close: f64,
    pub volume: i64,
    pub turnover: f64,
    pub trades: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PricePage {
    pub rows: Vec<PriceRecord>,
    pub total: i64,
}

pub struct Db {
    conn: Mutex<Connection>,
}

fn iso(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)
            .with_context(|| format!("Could not open the database at {}", path.display()))?;
        conn.execute_batch(SCHEMA)
            .context("Could not create the database tables")?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock cannot leave SQLite in a bad state,
        // because every write runs inside a transaction.
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Number of prices stored for a day, if that day has been processed.
    pub fn stored_rows(&self, date: NaiveDate) -> Result<Option<i64>> {
        let rows = self
            .conn()
            .query_row(
                "SELECT stored_rows FROM bhavcopy_files WHERE trade_date = ?1",
                [iso(date)],
                |row| row.get(0),
            )
            .optional()?;
        Ok(rows)
    }

    pub fn is_unavailable(&self, date: NaiveDate) -> Result<bool> {
        let found: Option<i64> = self
            .conn()
            .query_row(
                "SELECT 1 FROM unavailable_days WHERE trade_date = ?1",
                [iso(date)],
                |row| row.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    pub fn mark_unavailable(&self, date: NaiveDate) -> Result<()> {
        self.conn().execute(
            "INSERT OR REPLACE INTO unavailable_days (trade_date, checked_at) VALUES (?1, ?2)",
            params![iso(date), now()],
        )?;
        Ok(())
    }

    /// Replaces everything stored for `date` with `rows`, in one transaction.
    pub fn replace_day(
        &self,
        date: NaiveDate,
        file: &FileRecord<'_>,
        rows: &[PriceRow],
    ) -> Result<()> {
        let day = iso(date);
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM stock_prices WHERE trade_date = ?1", [&day])?;
        {
            let mut insert = tx.prepare_cached(
                "INSERT OR REPLACE INTO stock_prices
                    (trade_date, symbol, series, isin, open, high, low, close, last, prev_close,
                     volume, turnover, trades)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            )?;
            for r in rows {
                insert.execute(params![
                    day,
                    r.symbol,
                    r.series,
                    r.isin,
                    r.open,
                    r.high,
                    r.low,
                    r.close,
                    r.last,
                    r.prev_close,
                    r.volume,
                    r.turnover,
                    r.trades
                ])?;
            }
        }
        tx.execute(
            "INSERT OR REPLACE INTO bhavcopy_files
                (trade_date, format, source_url, zip_path, csv_path, file_rows, stored_rows, processed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                day,
                file.format,
                file.source_url,
                file.zip_path.to_string_lossy(),
                file.csv_path.to_string_lossy(),
                file.file_rows as i64,
                rows.len() as i64,
                now()
            ],
        )?;
        tx.execute("DELETE FROM unavailable_days WHERE trade_date = ?1", [&day])?;
        tx.commit()?;
        Ok(())
    }

    pub fn overview(&self) -> Result<Overview> {
        let conn = self.conn();
        let (trading_days, price_rows, first_date, last_date) = conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(stored_rows), 0), MIN(trade_date), MAX(trade_date)
             FROM bhavcopy_files",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )?;
        let symbols = conn.query_row(
            "SELECT COUNT(*) FROM (SELECT DISTINCT symbol FROM stock_prices)",
            [],
            |row| row.get(0),
        )?;
        Ok(Overview {
            trading_days,
            price_rows,
            symbols,
            first_date,
            last_date,
        })
    }

    /// Stored days, days without a bhavcopy and equity holidays between two
    /// dates (inclusive), oldest first.
    pub fn coverage(&self, from: &str, to: &str) -> Result<Vec<DayCoverage>> {
        fn day(days: &mut BTreeMap<String, DayCoverage>, date: String) -> &mut DayCoverage {
            days.entry(date.clone()).or_insert_with(|| DayCoverage {
                date,
                ..DayCoverage::default()
            })
        }
        let mut days: BTreeMap<String, DayCoverage> = BTreeMap::new();

        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT trade_date, stored_rows FROM bhavcopy_files WHERE trade_date BETWEEN ?1 AND ?2",
        )?;
        for row in stmt.query_map([from, to], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })? {
            let (date, rows) = row?;
            day(&mut days, date).rows = Some(rows);
        }
        let mut stmt = conn.prepare(
            "SELECT trade_date FROM unavailable_days WHERE trade_date BETWEEN ?1 AND ?2",
        )?;
        for date in stmt.query_map([from, to], |row| row.get::<_, String>(0))? {
            day(&mut days, date?).unavailable = true;
        }
        let mut stmt = conn.prepare(&format!(
            "SELECT {HOLIDAY_COLUMNS} FROM market_holidays
             WHERE segment = ?1 AND holiday_date BETWEEN ?2 AND ?3"
        ))?;
        for holiday in stmt.query_map(params![EQUITY_SEGMENT, from, to], holiday_from_row)? {
            let holiday = holiday?;
            let entry = day(&mut days, holiday.date.clone());
            entry.special_session = holiday.special_session();
            entry.holiday = Some(holiday.description);
        }
        Ok(days.into_values().collect())
    }

    /// Most recent stored trading days, newest first.
    pub fn recent_days(&self, limit: u32) -> Result<Vec<DayCoverage>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT trade_date, stored_rows FROM bhavcopy_files ORDER BY trade_date DESC LIMIT ?1",
        )?;
        let days = stmt
            .query_map([limit], |row| {
                Ok(DayCoverage {
                    date: row.get(0)?,
                    rows: row.get(1)?,
                    ..DayCoverage::default()
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(days)
    }

    /// Stores a freshly fetched holiday list. For each segment and year in it,
    /// the stored holidays are replaced, so a holiday NSE moved or dropped goes
    /// too; other years are kept. Returns the number of holidays stored.
    pub fn replace_holidays(&self, holidays: &[Holiday]) -> Result<usize> {
        let fetched_at = now();
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let lists: BTreeSet<(&str, &str)> = holidays
            .iter()
            .map(|h| (h.segment.as_str(), &h.date[..4]))
            .collect();
        for (segment, year) in lists {
            tx.execute(
                "DELETE FROM market_holidays WHERE segment = ?1 AND substr(holiday_date, 1, 4) = ?2",
                params![segment, year],
            )?;
        }
        {
            let mut insert = tx.prepare_cached(
                "INSERT OR REPLACE INTO market_holidays
                    (segment, holiday_date, weekday, description, morning_session, evening_session, fetched_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for h in holidays {
                insert.execute(params![
                    h.segment,
                    h.date,
                    h.weekday,
                    h.description,
                    h.morning_session,
                    h.evening_session,
                    fetched_at
                ])?;
            }
        }
        tx.commit()?;
        Ok(holidays.len())
    }

    /// The equity holiday on `date`, if NSE lists one.
    pub fn equity_holiday(&self, date: NaiveDate) -> Result<Option<Holiday>> {
        let holiday = self
            .conn()
            .query_row(
                &format!("SELECT {HOLIDAY_COLUMNS} FROM market_holidays WHERE segment = ?1 AND holiday_date = ?2"),
                params![EQUITY_SEGMENT, iso(date)],
                holiday_from_row,
            )
            .optional()?;
        Ok(holiday)
    }

    /// Holidays of one segment between two dates, inclusive.
    pub fn holidays_between(
        &self,
        segment: &str,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<Holiday>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {HOLIDAY_COLUMNS} FROM market_holidays
             WHERE segment = ?1 AND holiday_date BETWEEN ?2 AND ?3 ORDER BY holiday_date"
        ))?;
        let holidays = stmt
            .query_map(params![segment, iso(from), iso(to)], holiday_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(holidays)
    }

    /// True when NSE's holiday list for `segment` and `year` is stored.
    pub fn has_holiday_list(&self, segment: &str, year: i32) -> Result<bool> {
        let found: Option<i64> = self
            .conn()
            .query_row(
                "SELECT 1 FROM market_holidays WHERE segment = ?1 AND substr(holiday_date, 1, 4) = ?2 LIMIT 1",
                params![segment, format!("{year:04}")],
                |row| row.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    /// Closing prices of the EQ series on one day, by symbol.
    pub fn eq_closes(&self, date: NaiveDate) -> Result<HashMap<String, f64>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT symbol, close FROM stock_prices WHERE trade_date = ?1 AND series = 'EQ'",
        )?;
        let closes = stmt
            .query_map([iso(date)], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
            })?
            .collect::<rusqlite::Result<HashMap<_, _>>>()?;
        Ok(closes)
    }

    pub fn holiday_calendar(
        &self,
        segment: &str,
        year: i32,
        today: NaiveDate,
    ) -> Result<HolidayCalendar> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {HOLIDAY_COLUMNS} FROM market_holidays
             WHERE segment = ?1 AND substr(holiday_date, 1, 4) = ?2 ORDER BY holiday_date"
        ))?;
        let holidays = stmt
            .query_map(params![segment, format!("{year:04}")], holiday_from_row)?
            .map(|h| h.map(HolidayRecord::from))
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut stmt = conn.prepare(&format!(
            "SELECT {HOLIDAY_COLUMNS} FROM market_holidays
             WHERE segment = ?1 AND holiday_date >= ?2 ORDER BY holiday_date"
        ))?;
        let next = stmt
            .query_map(params![segment, iso(today)], holiday_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .find(|h| !h.on_weekend())
            .map(HolidayRecord::from);

        let segments = conn
            .prepare("SELECT DISTINCT segment FROM market_holidays ORDER BY segment")?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        let years = conn
            .prepare(
                "SELECT DISTINCT CAST(substr(holiday_date, 1, 4) AS INTEGER) FROM market_holidays
                 WHERE segment = ?1 ORDER BY 1",
            )?
            .query_map([segment], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<i32>>>()?;
        let fetched_at =
            conn.query_row("SELECT MAX(fetched_at) FROM market_holidays", [], |row| {
                row.get(0)
            })?;

        Ok(HolidayCalendar {
            segment: segment.to_string(),
            year,
            holidays,
            next,
            segments,
            years,
            fetched_at,
        })
    }

    pub fn prices(&self, query: &PriceQuery) -> Result<PricePage> {
        let trade_date = query.trade_date.as_deref().filter(|d| !d.is_empty());
        let symbol_glob = query
            .symbol
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("{}*", escape_glob(&s.to_uppercase())));
        let limit = query.limit.unwrap_or(200).clamp(1, 5000);

        // GLOB on the uppercase symbol lets SQLite use the indexes for a prefix search.
        let filter = "(?1 IS NULL OR trade_date = ?1) AND (?2 IS NULL OR symbol GLOB ?2)";
        let conn = self.conn();
        let total = conn.query_row(
            &format!("SELECT COUNT(*) FROM stock_prices WHERE {filter}"),
            params![trade_date, symbol_glob],
            |row| row.get(0),
        )?;
        let mut stmt = conn.prepare(&format!(
            "SELECT trade_date, symbol, series, isin, open, high, low, close, last, prev_close,
                    volume, turnover, trades
             FROM stock_prices WHERE {filter}
             ORDER BY trade_date DESC, symbol, series
             LIMIT ?3"
        ))?;
        let rows = stmt
            .query_map(params![trade_date, symbol_glob, limit], |row| {
                Ok(PriceRecord {
                    trade_date: row.get(0)?,
                    symbol: row.get(1)?,
                    series: row.get(2)?,
                    isin: row.get(3)?,
                    open: row.get(4)?,
                    high: row.get(5)?,
                    low: row.get(6)?,
                    close: row.get(7)?,
                    last: row.get(8)?,
                    prev_close: row.get(9)?,
                    volume: row.get(10)?,
                    turnover: row.get(11)?,
                    trades: row.get(12)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(PricePage { rows, total })
    }
}

const HOLIDAY_COLUMNS: &str =
    "segment, holiday_date, weekday, description, morning_session, evening_session";

fn holiday_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Holiday> {
    Ok(Holiday {
        segment: row.get(0)?,
        date: row.get(1)?,
        weekday: row.get(2)?,
        description: row.get(3)?,
        morning_session: row.get(4)?,
        evening_session: row.get(5)?,
    })
}

fn escape_glob(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '*' | '?' | '[' => {
                out.push('[');
                out.push(ch);
                out.push(']');
            }
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(symbol: &str, close: f64) -> PriceRow {
        PriceRow {
            symbol: symbol.into(),
            series: "EQ".into(),
            isin: "INE000000000".into(),
            open: close,
            high: close,
            low: close,
            close,
            last: close,
            prev_close: close,
            volume: 10,
            turnover: close * 10.0,
            trades: 1,
        }
    }

    fn record<'a>(path: &'a Path) -> FileRecord<'a> {
        FileRecord {
            format: "udiff",
            source_url: "https://example",
            zip_path: path,
            csv_path: path,
            file_rows: 5,
        }
    }

    #[test]
    fn replace_day_is_idempotent_and_queryable() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("nse.db")).unwrap();
        let day = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let file = record(dir.path());

        db.mark_unavailable(day).unwrap();
        db.replace_day(
            day,
            &file,
            &[
                row("TCS", 4000.0),
                row("TATASTEEL", 150.0),
                row("INFY", 1800.0),
            ],
        )
        .unwrap();
        db.replace_day(day, &file, &[row("TCS", 4010.0), row("TATASTEEL", 151.0)])
            .unwrap();

        assert_eq!(db.stored_rows(day).unwrap(), Some(2));
        assert!(
            !db.is_unavailable(day).unwrap(),
            "storing a day clears the holiday mark"
        );

        let overview = db.overview().unwrap();
        assert_eq!(overview.trading_days, 1);
        assert_eq!(overview.price_rows, 2);
        assert_eq!(overview.symbols, 2);

        let page = db
            .prices(&PriceQuery {
                trade_date: Some("2026-12-07".into()),
                symbol: Some("ta".into()),
                limit: None,
            })
            .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.rows[0].symbol, "TATASTEEL");
        assert_eq!(page.rows[0].close, 151.0);
    }

    #[test]
    fn coverage_lists_stored_and_unavailable_days() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("nse.db")).unwrap();
        let holiday = NaiveDate::from_ymd_opt(2026, 10, 2).unwrap();
        let stored = NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
        db.mark_unavailable(holiday).unwrap();
        db.replace_day(stored, &record(dir.path()), &[row("TCS", 1.0)])
            .unwrap();

        let days = db.coverage("2026-10-01", "2026-10-31").unwrap();
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].date, "2026-10-01");
        assert_eq!(days[0].rows, Some(1));
        assert!(!days[0].unavailable);
        assert_eq!(days[1].date, "2026-10-02");
        assert_eq!(days[1].rows, None);
        assert!(days[1].unavailable);
    }

    fn holiday(segment: &str, date: &str, description: &str) -> Holiday {
        Holiday {
            segment: segment.into(),
            date: date.into(),
            weekday: NaiveDate::parse_from_str(date, "%Y-%m-%d")
                .unwrap()
                .format("%A")
                .to_string(),
            description: description.into(),
            morning_session: None,
            evening_session: None,
        }
    }

    #[test]
    fn holiday_lists_replace_their_year_only() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("nse.db")).unwrap();
        db.replace_holidays(&[
            holiday("CM", "2025-12-25", "Christmas"),
            holiday("CM", "2026-01-26", "Republic Day"),
            holiday("CM", "2026-03-04", "Holi"),
        ])
        .unwrap();
        // NSE moves Holi: the 2026 list is replaced, 2025 stays.
        db.replace_holidays(&[
            holiday("CM", "2026-01-26", "Republic Day"),
            holiday("CM", "2026-03-03", "Holi"),
            holiday("FO", "2026-03-03", "Holi"),
        ])
        .unwrap();

        let today = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let cal = db.holiday_calendar("CM", 2026, today).unwrap();
        let dates: Vec<_> = cal
            .holidays
            .iter()
            .map(|h| h.holiday.date.as_str())
            .collect();
        assert_eq!(dates, ["2026-01-26", "2026-03-03"]);
        assert_eq!(cal.years, [2025, 2026]);
        assert_eq!(cal.segments, ["CM", "FO"]);
        assert!(cal.fetched_at.is_some());
        assert_eq!(
            db.holiday_calendar("CM", 2025, today)
                .unwrap()
                .holidays
                .len(),
            1
        );
    }

    #[test]
    fn next_holiday_skips_weekends_and_past_days() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("nse.db")).unwrap();
        db.replace_holidays(&[
            holiday("CM", "2026-11-08", "Diwali Laxmi Pujan*"), // Sunday
            holiday("CM", "2026-11-10", "Diwali-Balipratipada"),
            holiday("CM", "2026-12-25", "Christmas"),
        ])
        .unwrap();
        let next = |y, m, d| {
            db.holiday_calendar("CM", 2026, NaiveDate::from_ymd_opt(y, m, d).unwrap())
                .unwrap()
                .next
                .map(|h| h.holiday.date)
        };
        assert_eq!(
            next(2026, 11, 1).as_deref(),
            Some("2026-11-10"),
            "the Sunday holiday is not a closure"
        );
        assert_eq!(
            next(2026, 11, 10).as_deref(),
            Some("2026-11-10"),
            "today counts"
        );
        assert_eq!(next(2026, 12, 8).as_deref(), Some("2026-12-25"));
        assert_eq!(next(2026, 12, 26), None);

        let cal = db
            .holiday_calendar("CM", 2026, NaiveDate::from_ymd_opt(2026, 12, 8).unwrap())
            .unwrap();
        let diwali = &cal.holidays[0];
        assert!(diwali.on_weekend && diwali.special_session);
    }

    #[test]
    fn coverage_names_equity_holidays() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("nse.db")).unwrap();
        db.replace_holidays(&[
            holiday("CM", "2026-12-25", "Christmas"),
            holiday("FO", "2026-12-24", "Not an equity holiday"),
        ])
        .unwrap();
        let days = db.coverage("2026-12-01", "2026-12-31").unwrap();
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].date, "2026-12-25");
        assert_eq!(days[0].holiday.as_deref(), Some("Christmas"));
        assert!(!days[0].unavailable && days[0].rows.is_none() && !days[0].special_session);
    }

    #[test]
    fn eq_closes_and_holiday_ranges() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("nse.db")).unwrap();
        let day = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let mut be = row("SMALLCO", 10.0);
        be.series = "BE".into();
        db.replace_day(day, &record(dir.path()), &[row("RELIANCE", 1339.0), be])
            .unwrap();
        let closes = db.eq_closes(day).unwrap();
        assert_eq!(closes.len(), 1);
        assert_eq!(closes["RELIANCE"], 1339.0);
        assert!(db.eq_closes(day.succ_opt().unwrap()).unwrap().is_empty());

        db.replace_holidays(&[
            holiday("FO", "2026-12-25", "Christmas"),
            holiday("CM", "2026-12-24", "Not F&O"),
        ])
        .unwrap();
        let from = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let to = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let fo = db.holidays_between("FO", from, to).unwrap();
        assert_eq!(fo.len(), 1);
        assert_eq!(fo[0].date, "2026-12-25");
        assert!(db.has_holiday_list("FO", 2026).unwrap());
        assert!(!db.has_holiday_list("FO", 2027).unwrap());
    }

    #[test]
    fn glob_escape() {
        assert_eq!(escape_glob("M&M"), "M&M");
        assert_eq!(escape_glob("A*B?[C"), "A[*]B[?][[]C");
    }
}
