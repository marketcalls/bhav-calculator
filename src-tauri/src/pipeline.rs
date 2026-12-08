//! Turns one trading day into stored prices:
//! download the archive into data/bhavcopy/zip, extract the CSV into
//! data/bhavcopy/csv, keep the stock rows and write them to data/nse.db.

use std::fs;

use anyhow::{Context, Result};
use chrono::{Datelike, FixedOffset, NaiveDate, Utc, Weekday};
use serde::Serialize;

use crate::db::{Db, FileRecord};
use crate::fetch::{Fetched, Fetcher};
use crate::holidays::{HOLIDAY_PAGE, HOLIDAY_SOURCES, Holiday, parse_holidays};
use crate::parse::{extract_csv, parse_bhavcopy};
use crate::paths::DataPaths;
use crate::source::{Format, candidates};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DayStatus {
    Saved,
    Exists,
    Weekend,
    Holiday,
    NotPublished,
    Failed,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Downloading,
    Processing,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayResult {
    pub date: String,
    pub status: DayStatus,
    pub message: String,
    pub rows: Option<i64>,
    pub format: Option<Format>,
    /// True when NSE was contacted, so the caller can pause before the next request.
    #[serde(skip)]
    pub used_network: bool,
}

impl DayResult {
    fn new(date: NaiveDate, status: DayStatus, message: impl Into<String>) -> Self {
        Self {
            date: date.format("%Y-%m-%d").to_string(),
            status,
            message: message.into(),
            rows: None,
            format: None,
            used_network: false,
        }
    }
}

/// Today's date on the exchange's clock (IST, UTC+05:30).
pub fn exchange_today() -> NaiveDate {
    let ist = FixedOffset::east_opt(5 * 3600 + 30 * 60).expect("valid offset");
    Utc::now().with_timezone(&ist).date_naive()
}

pub struct Pipeline {
    pub paths: DataPaths,
    pub db: Db,
    fetcher: Fetcher,
}

impl Pipeline {
    pub fn open(paths: DataPaths) -> Result<Self> {
        paths.ensure().with_context(|| {
            format!(
                "Could not create the data folder at {}",
                paths.root.display()
            )
        })?;
        let db = Db::open(&paths.db)?;
        Ok(Self {
            paths,
            db,
            fetcher: Fetcher::new()?,
        })
    }

    pub fn fetcher(&self) -> &Fetcher {
        &self.fetcher
    }

    /// Fetches NSE's trading holiday list for every segment and stores it.
    pub async fn refresh_holidays(&self) -> Result<Vec<Holiday>> {
        let json = self
            .fetcher
            .fetch_json(&HOLIDAY_SOURCES, HOLIDAY_PAGE)
            .await
            .context("Could not get the holiday list from NSE")?;
        let holidays = parse_holidays(&json)?;
        self.db.replace_holidays(&holidays)?;
        Ok(holidays)
    }

    /// Processes one day. Never fails: problems are reported as [`DayStatus::Failed`].
    pub async fn process_day(
        &self,
        date: NaiveDate,
        today: NaiveDate,
        replace: bool,
        on_stage: impl Fn(Stage),
    ) -> DayResult {
        let mut used_network = false;
        let result = self
            .run(date, today, replace, &on_stage, &mut used_network)
            .await;
        let mut result = result
            .unwrap_or_else(|err| DayResult::new(date, DayStatus::Failed, format!("{err:#}")));
        result.used_network = used_network;
        result
    }

    async fn run(
        &self,
        date: NaiveDate,
        today: NaiveDate,
        replace: bool,
        on_stage: &impl Fn(Stage),
        used_network: &mut bool,
    ) -> Result<DayResult> {
        // NSE's holiday list: no bhavcopy on a holiday, unless it has a special
        // session (Muhurat trading), which can even fall on a weekend.
        let holiday = self.db.equity_holiday(date)?;
        let special_session = holiday.as_ref().is_some_and(Holiday::special_session);

        if matches!(date.weekday(), Weekday::Sat | Weekday::Sun) && !special_session {
            return Ok(DayResult::new(
                date,
                DayStatus::Weekend,
                "Weekend, no trading",
            ));
        }
        if date > today {
            return Ok(DayResult::new(
                date,
                DayStatus::NotPublished,
                "This day has not happened yet",
            ));
        }
        if !replace {
            if let Some(rows) = self.db.stored_rows(date)? {
                let mut result = DayResult::new(
                    date,
                    DayStatus::Exists,
                    format!("Already stored, {rows} prices"),
                );
                result.rows = Some(rows);
                return Ok(result);
            }
            if self.db.is_unavailable(date)? {
                return Ok(DayResult::new(
                    date,
                    DayStatus::Holiday,
                    holiday_message(holiday.as_ref()),
                ));
            }
        }
        if let Some(holiday) = &holiday
            && !special_session
        {
            return Ok(DayResult::new(
                date,
                DayStatus::Holiday,
                holiday_message(Some(holiday)),
            ));
        }

        let archive = match self.local_archive(date, replace)? {
            Some(found) => Some(found),
            None => {
                on_stage(Stage::Downloading);
                *used_network = true;
                self.download(date).await?
            }
        };

        let Some((format, zip_bytes)) = archive else {
            if date >= today {
                return Ok(DayResult::new(
                    date,
                    DayStatus::NotPublished,
                    "NSE has not published today's bhavcopy yet. It appears after the market closes.",
                ));
            }
            self.db.mark_unavailable(date)?;
            return Ok(DayResult::new(
                date,
                DayStatus::Holiday,
                holiday_message(holiday.as_ref()),
            ));
        };

        on_stage(Stage::Processing);
        let zip_path = self.paths.zip_path(format, date);
        let (entry_name, csv_bytes) = extract_csv(&zip_bytes)?;
        let csv_path = self.paths.csv_path(date, &entry_name);
        write_file(&csv_path, &csv_bytes)?;

        let parsed = parse_bhavcopy(&csv_bytes, date)?;
        if parsed.rows.is_empty() {
            anyhow::bail!(
                "The bhavcopy has {} rows but none for stocks",
                parsed.file_rows
            );
        }
        let source_url = format.url(date);
        self.db.replace_day(
            date,
            &FileRecord {
                format: parsed.format.as_str(),
                source_url: &source_url,
                zip_path: &zip_path,
                csv_path: &csv_path,
                file_rows: parsed.file_rows,
            },
            &parsed.rows,
        )?;

        let stored = parsed.rows.len() as i64;
        let mut message = format!("Stored {stored} prices from {} rows", parsed.file_rows);
        if parsed.skipped_rows > 0 {
            message.push_str(&format!(
                ", {} unreadable rows left out",
                parsed.skipped_rows
            ));
        }
        if let Some(holiday) = holiday.as_ref().filter(|_| special_session) {
            message.push_str(&format!(", special session on {}", session_name(holiday)));
        }
        let mut result = DayResult::new(date, DayStatus::Saved, message);
        result.rows = Some(stored);
        result.format = Some(parsed.format);
        Ok(result)
    }

    /// An archive downloaded earlier, reused unless the user asked to replace stored days.
    fn local_archive(&self, date: NaiveDate, replace: bool) -> Result<Option<(Format, Vec<u8>)>> {
        if replace {
            return Ok(None);
        }
        for &format in candidates(date) {
            let path = self.paths.zip_path(format, date);
            if path.is_file() {
                let bytes = fs::read(&path)
                    .with_context(|| format!("Could not read {}", path.display()))?;
                return Ok(Some((format, bytes)));
            }
        }
        Ok(None)
    }

    async fn download(&self, date: NaiveDate) -> Result<Option<(Format, Vec<u8>)>> {
        for &format in candidates(date) {
            match self.fetcher.fetch_zip(&format.url(date)).await? {
                Fetched::Found(bytes) => {
                    write_file(&self.paths.zip_path(format, date), &bytes)?;
                    return Ok(Some((format, bytes)));
                }
                Fetched::Missing => continue,
            }
        }
        Ok(None)
    }
}

fn holiday_message(holiday: Option<&Holiday>) -> String {
    match holiday {
        Some(h) if h.special_session() => format!(
            "No bhavcopy on NSE for the special session on {}",
            session_name(h)
        ),
        Some(h) => format!("Market holiday: {}", h.description),
        None => "No bhavcopy on NSE for this day, likely a market holiday".to_string(),
    }
}

/// The holiday's name without NSE's special-session asterisk.
fn session_name(holiday: &Holiday) -> &str {
    holiday
        .description
        .trim_end()
        .trim_end_matches('*')
        .trim_end()
}

fn write_file(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Could not create {}", parent.display()))?;
    }
    fs::write(path, bytes).with_context(|| format!("Could not write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn run(pipeline: &Pipeline, date: NaiveDate, replace: bool) -> DayResult {
        tauri::async_runtime::block_on(pipeline.process_day(date, d(2026, 12, 8), replace, |_| {}))
    }

    #[test]
    fn weekend_needs_no_network() {
        let dir = tempfile::tempdir().unwrap();
        let pipeline = Pipeline::open(DataPaths::new(dir.path())).unwrap();
        let result = run(&pipeline, d(2026, 12, 5), false);
        assert_eq!(result.status, DayStatus::Weekend);
        assert!(!result.used_network);
    }

    fn holiday(date: &str, description: &str) -> Holiday {
        Holiday {
            segment: "CM".into(),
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
    fn listed_holiday_needs_no_network() {
        let dir = tempfile::tempdir().unwrap();
        let pipeline = Pipeline::open(DataPaths::new(dir.path())).unwrap();
        pipeline
            .db
            .replace_holidays(&[holiday("2026-10-02", "Mahatma Gandhi Jayanti")])
            .unwrap();

        for replace in [false, true] {
            let result = run(&pipeline, d(2026, 10, 2), replace);
            assert_eq!(result.status, DayStatus::Holiday);
            assert_eq!(result.message, "Market holiday: Mahatma Gandhi Jayanti");
            assert!(!result.used_network);
        }
    }

    /// A Muhurat trading session on a Sunday still has a bhavcopy, so the day is
    /// processed instead of skipped as a weekend. The archive is already on disk.
    #[test]
    fn special_session_on_a_weekend_is_processed() {
        use std::io::Write;

        let dir = tempfile::tempdir().unwrap();
        let paths = DataPaths::new(dir.path());
        let pipeline = Pipeline::open(paths.clone()).unwrap();
        let sunday = d(2026, 11, 8);
        pipeline
            .db
            .replace_holidays(&[holiday("2026-11-08", "Diwali Laxmi Pujan*")])
            .unwrap();

        let csv = "TradDt,BizDt,Sgmt,Src,FinInstrmTp,FinInstrmId,ISIN,TckrSymb,SctySrs,XpryDt,FininstrmActlXpryDt,\
StrkPric,OptnTp,FinInstrmNm,OpnPric,HghPric,LwPric,ClsPric,LastPric,PrvsClsgPric,UndrlygPric,SttlmPric,OpnIntrst,\
ChngInOpnIntrst,TtlTradgVol,TtlTrfVal,TtlNbOfTxsExctd,SsnId,NewBrdLotQty,Rmks,Rsvd1,Rsvd2,Rsvd3,Rsvd4
2026-11-08,2026-11-08,CM,NSE,STK,2885,INE002A01018,RELIANCE,EQ,,,,,RELIANCE INDUSTRIES LTD,1500,1505,1499,1502,1502,1498,,1502,,,1000,1502000,10,F1,1,,,,,
";
        let zip_path = paths.zip_path(Format::Udiff, sunday);
        std::fs::create_dir_all(zip_path.parent().unwrap()).unwrap();
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        zip.start_file(
            "BhavCopy_NSE_CM_0_0_0_20261108_F_0000.csv",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(csv.as_bytes()).unwrap();
        zip.finish().unwrap();

        let result = run(&pipeline, sunday, false);
        assert_eq!(result.status, DayStatus::Saved, "{}", result.message);
        assert_eq!(result.rows, Some(1));
        assert!(
            result
                .message
                .ends_with("special session on Diwali Laxmi Pujan"),
            "{}",
            result.message
        );
        assert!(!result.used_network);

        // An ordinary Sunday is still skipped.
        assert_eq!(
            run(&pipeline, d(2026, 11, 15), false).status,
            DayStatus::Weekend
        );
    }

    /// Fetches NSE's holiday list. Run with: cargo test -- --ignored
    #[test]
    #[ignore]
    fn fetches_the_real_holiday_list() {
        let dir = tempfile::tempdir().unwrap();
        let pipeline = Pipeline::open(DataPaths::new(dir.path())).unwrap();
        let holidays = tauri::async_runtime::block_on(pipeline.refresh_holidays()).unwrap();
        let equity: Vec<_> = holidays.iter().filter(|h| h.segment == "CM").collect();
        println!("{} holidays, {} for equities", holidays.len(), equity.len());
        assert!(equity.len() >= 10);

        let calendar = pipeline
            .db
            .holiday_calendar("CM", 2026, d(2026, 12, 8))
            .unwrap();
        assert_eq!(
            calendar.holidays.len(),
            equity.iter().filter(|h| h.date.starts_with("2026")).count()
        );
        println!("next: {:?}", calendar.next);
    }

    /// Downloads real files from NSE. Run with: cargo test -- --ignored
    #[test]
    #[ignore]
    fn downloads_and_stores_real_bhavcopies() {
        let dir = tempfile::tempdir().unwrap();
        let paths = DataPaths::new(dir.path());
        let pipeline = Pipeline::open(paths.clone()).unwrap();

        // UDiFF layout.
        let first = run(&pipeline, d(2026, 12, 7), false);
        assert_eq!(first.status, DayStatus::Saved, "{}", first.message);
        assert!(first.rows.unwrap() > 2000, "{}", first.message);
        assert!(paths.zip_path(Format::Udiff, d(2026, 12, 7)).is_file());
        assert!(
            paths
                .csv_dir
                .join("2026")
                .read_dir()
                .unwrap()
                .next()
                .is_some()
        );

        // Second run uses the database.
        let again = run(&pipeline, d(2026, 12, 7), false);
        assert_eq!(again.status, DayStatus::Exists);
        assert!(!again.used_network);

        // Legacy layout.
        let legacy = run(&pipeline, d(2024, 7, 5), false);
        assert_eq!(legacy.status, DayStatus::Saved, "{}", legacy.message);
        assert_eq!(legacy.format, Some(Format::Legacy));

        // Gandhi Jayanti, a Friday: NSE has no file, and the day is remembered.
        let holiday = run(&pipeline, d(2026, 10, 2), false);
        assert_eq!(holiday.status, DayStatus::Holiday, "{}", holiday.message);
        let holiday_again = run(&pipeline, d(2026, 10, 2), false);
        assert_eq!(holiday_again.status, DayStatus::Holiday);
        assert!(!holiday_again.used_network);

        let overview = pipeline.db.overview().unwrap();
        assert_eq!(overview.trading_days, 2);
        println!("overview: {overview:?}");
        println!("udiff: {}", first.message);
        println!("legacy: {}", legacy.message);
    }
}
