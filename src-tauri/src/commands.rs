//! Commands the React frontend calls through `invoke`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use chrono::{Datelike, Days, NaiveDate};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

use crate::db::{DayCoverage, HolidayCalendar, Overview, PricePage, PriceQuery};
use crate::holidays::EQUITY_SEGMENT;
use crate::parse::STOCK_SERIES;
use crate::pipeline::{DayResult, DayStatus, Pipeline, Stage, exchange_today};

/// Event carrying per-day progress of a running download.
pub const PROGRESS_EVENT: &str = "bhavcopy-progress";

/// Pause between requests to NSE, to stay well clear of its rate limits.
const REQUEST_GAP: Duration = Duration::from_millis(400);

pub struct AppState {
    pipeline: Pipeline,
    running: AtomicBool,
    cancel: AtomicBool,
}

impl AppState {
    pub fn new(pipeline: Pipeline) -> Self {
        Self {
            pipeline,
            running: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
        }
    }

    pub fn pipeline(&self) -> &Pipeline {
        &self.pipeline
    }

    /// True while a bhavcopy download is running.
    pub fn is_downloading(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }
}

/// Clears the running flag when a download ends, also on early return.
struct RunningGuard<'a>(&'a AtomicBool);

impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    index: usize,
    total: usize,
    date: String,
    stage: Option<Stage>,
    result: Option<DayResult>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    total: usize,
    processed: usize,
    saved: usize,
    exists: usize,
    weekend: usize,
    holiday: usize,
    not_published: usize,
    failed: usize,
    rows_stored: i64,
    cancelled: bool,
}

impl RunSummary {
    fn record(&mut self, result: &DayResult) {
        self.processed += 1;
        match result.status {
            DayStatus::Saved => {
                self.saved += 1;
                self.rows_stored += result.rows.unwrap_or(0);
            }
            DayStatus::Exists => self.exists += 1,
            DayStatus::Weekend => self.weekend += 1,
            DayStatus::Holiday => self.holiday += 1,
            DayStatus::NotPublished => self.not_published += 1,
            DayStatus::Failed => self.failed += 1,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    data_dir: String,
    db_path: String,
    today: String,
    stock_series: Vec<&'static str>,
    overview: Overview,
}

fn parse_day(value: &str, label: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map_err(|_| format!("The {label} date \"{value}\" is not valid."))
}

fn to_message(err: anyhow::Error) -> String {
    format!("{err:#}")
}

#[tauri::command]
pub async fn get_app_info(state: State<'_, AppState>) -> Result<AppInfo, String> {
    let paths = &state.pipeline.paths;
    Ok(AppInfo {
        data_dir: paths.root.display().to_string(),
        db_path: paths.db.display().to_string(),
        today: exchange_today().format("%Y-%m-%d").to_string(),
        stock_series: STOCK_SERIES.to_vec(),
        overview: state.pipeline.db.overview().map_err(to_message)?,
    })
}

/// Downloads and stores every day from `from` to `to`, inclusive. Days after
/// today are dropped. Progress is reported through [`PROGRESS_EVENT`].
#[tauri::command]
pub async fn download_bhavcopy(
    app: AppHandle,
    state: State<'_, AppState>,
    from: String,
    to: String,
    replace: bool,
) -> Result<RunSummary, String> {
    let from = parse_day(&from, "start")?;
    let to = parse_day(&to, "end")?;
    let today = exchange_today();
    if from > to {
        return Err("The start date is after the end date.".into());
    }
    if from > today {
        return Err("The start date is in the future.".into());
    }
    let to = to.min(today);

    if state.running.swap(true, Ordering::SeqCst) {
        return Err("A download is already running.".into());
    }
    let _guard = RunningGuard(&state.running);
    state.cancel.store(false, Ordering::SeqCst);

    let dates: Vec<NaiveDate> =
        std::iter::successors(Some(from), |d| d.checked_add_days(Days::new(1)))
            .take_while(|d| *d <= to)
            .collect();
    let total = dates.len();
    let mut summary = RunSummary {
        total,
        ..RunSummary::default()
    };

    for (index, date) in dates.into_iter().enumerate() {
        if state.cancel.load(Ordering::SeqCst) {
            summary.cancelled = true;
            break;
        }
        let day = date.format("%Y-%m-%d").to_string();
        let on_stage = |stage: Stage| {
            let _ = app.emit(
                PROGRESS_EVENT,
                Progress {
                    index,
                    total,
                    date: day.clone(),
                    stage: Some(stage),
                    result: None,
                },
            );
        };
        let result = state
            .pipeline
            .process_day(date, today, replace, on_stage)
            .await;
        summary.record(&result);
        let pause = result.used_network && index + 1 < total;
        let _ = app.emit(
            PROGRESS_EVENT,
            Progress {
                index,
                total,
                date: day,
                stage: None,
                result: Some(result),
            },
        );
        if pause {
            tokio::time::sleep(REQUEST_GAP).await;
        }
    }
    Ok(summary)
}

/// Asks a running download to stop after the day it is working on.
#[tauri::command]
pub async fn cancel_download(state: State<'_, AppState>) -> Result<bool, String> {
    let running = state.running.load(Ordering::SeqCst);
    if running {
        state.cancel.store(true, Ordering::SeqCst);
    }
    Ok(running)
}

#[tauri::command]
pub async fn get_coverage(
    state: State<'_, AppState>,
    from: String,
    to: String,
) -> Result<Vec<DayCoverage>, String> {
    parse_day(&from, "start")?;
    parse_day(&to, "end")?;
    state.pipeline.db.coverage(&from, &to).map_err(to_message)
}

#[tauri::command]
pub async fn get_recent_days(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Result<Vec<DayCoverage>, String> {
    state
        .pipeline
        .db
        .recent_days(limit.unwrap_or(400))
        .map_err(to_message)
}

#[tauri::command]
pub async fn query_prices(
    state: State<'_, AppState>,
    query: PriceQuery,
) -> Result<PricePage, String> {
    state.pipeline.db.prices(&query).map_err(to_message)
}

/// NSE's holidays for one segment (equities when absent) and year (this year when absent).
#[tauri::command]
pub async fn get_holidays(
    state: State<'_, AppState>,
    segment: Option<String>,
    year: Option<i32>,
) -> Result<HolidayCalendar, String> {
    let today = exchange_today();
    let segment = segment
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty());
    let segment = segment.as_deref().unwrap_or(EQUITY_SEGMENT);
    let year = year.unwrap_or(today.year());
    state
        .pipeline
        .db
        .holiday_calendar(segment, year, today)
        .map_err(to_message)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HolidayRefresh {
    holidays: usize,
    segments: usize,
    years: Vec<i32>,
}

/// Fetches NSE's current holiday list for every segment and stores it.
#[tauri::command]
pub async fn refresh_holidays(state: State<'_, AppState>) -> Result<HolidayRefresh, String> {
    let holidays = state
        .pipeline
        .refresh_holidays()
        .await
        .map_err(to_message)?;
    let mut segments: Vec<&str> = holidays.iter().map(|h| h.segment.as_str()).collect();
    segments.sort_unstable();
    segments.dedup();
    let mut years: Vec<i32> = holidays
        .iter()
        .filter_map(|h| h.day())
        .map(|d| d.year())
        .collect();
    years.sort_unstable();
    years.dedup();
    Ok(HolidayRefresh {
        holidays: holidays.len(),
        segments: segments.len(),
        years,
    })
}

#[tauri::command]
pub async fn open_data_folder(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let root = state.pipeline.paths.root.to_string_lossy().into_owned();
    app.opener()
        .open_path(root, None::<&str>)
        .map_err(|e| format!("Could not open the data folder: {e}"))
}
