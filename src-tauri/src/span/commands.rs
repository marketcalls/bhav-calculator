//! Tauri commands of the SPAN calculator.
//!
//! The loaded book sits behind a lock as an `Arc`, so a calculation never
//! waits for a new file to load; loads themselves are serialised.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use anyhow::{Context, Result, anyhow, bail};
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use super::book::{References, SpanBook, SpanLeg, SpanResult, SpanStatus};
use super::catalog::SpanSymbol;
use super::model::SpanFile;
use super::parser::{parse_span_bytes, read_span_input, read_span_path};
use super::refdata::{self, NSE_REPORTS_URL, sanitize_file_name, stored_span_files};
use crate::commands::AppState;

const NOTHING_LOADED: &str = "Load a SPAN file first";
/// Stored files tried at start, newest first, before giving up.
const STARTUP_TRIES: usize = 3;

#[derive(Default)]
pub struct SpanState {
    book: RwLock<Option<Arc<SpanBook>>>,
    /// Serialises loads. True once the stored file has been tried at start.
    loading: tokio::sync::Mutex<bool>,
}

impl SpanState {
    fn current(&self) -> Option<Arc<SpanBook>> {
        self.book
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn set(&self, book: SpanBook) -> SpanStatus {
        let status = book.status().clone();
        *self
            .book
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(book));
        status
    }

    fn loaded(&self) -> Result<Arc<SpanBook>, String> {
        self.current().ok_or_else(|| NOTHING_LOADED.to_string())
    }
}

fn to_message(err: anyhow::Error) -> String {
    format!("{err:#}")
}

/// Runs blocking work (reading and parsing a large file) off the async runtime.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| anyhow!("Loading the SPAN file stopped unexpectedly: {err}"))?
}

/// Gathers the reference data for a parsed file and builds the book.
async fn build_book(
    state: &AppState,
    file_name: String,
    file: SpanFile,
    mut warnings: Vec<String>,
) -> Result<SpanBook> {
    let business = file
        .business_day()
        .ok_or_else(|| anyhow!("The SPAN file has no readable business date"))?;
    let pipeline = state.pipeline();
    let span_dir = &pipeline.paths.span_dir;
    // All four may wait on NSE, each within its own time limit, so they run
    // together: a stalled connection costs the longest limit, not their sum.
    let (lots, elm, (trade_date, trade_warnings), closes) = tokio::join!(
        refdata::lot_sizes(pipeline.fetcher(), span_dir),
        refdata::elm_rates(pipeline.fetcher(), span_dir, business),
        refdata::trade_date(pipeline, business, file.is_settlement),
        refdata::business_day_closes(state, business),
    );
    let prices = refdata::underlying_prices(&file, &lots.value, business, closes);
    warnings.extend(lots.warnings);
    warnings.extend(elm.warnings);
    warnings.extend(trade_warnings);
    warnings.extend(prices.warnings);
    let refs = References {
        elm: elm.value.with_indices(lots.value.indices()),
        lots: lots.value,
        lot_source: lots.source,
        elm_source: elm.source,
        prices: prices.value,
        price_source: prices.source,
        trade_date,
        warnings,
    };
    SpanBook::new(file_name, file, refs)
}

/// Keeps a copy of an uploaded file in `data/span` for the next start. The
/// copy is written under a temporary name and renamed when complete, so a
/// failed write (a full disk, say) never leaves a cut-off SPAN file behind
/// for the next start to trip over.
fn store_copy(span_dir: &Path, source: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    std::fs::create_dir_all(span_dir)
        .with_context(|| format!("Could not create {}", span_dir.display()))?;
    let target = span_dir.join(name);
    let same = match (source.canonicalize(), target.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if same {
        return Ok(());
    }
    // Not a .zip or .spn name, so a leftover is never taken for a SPAN file.
    let partial = span_dir.join(format!("{name}.part"));
    let written = std::fs::write(&partial, bytes).and_then(|()| std::fs::rename(&partial, &target));
    if let Err(err) = written {
        let _ = std::fs::remove_file(&partial);
        return Err(anyhow::Error::new(err)
            .context(format!("Could not save a copy in {}", span_dir.display())));
    }
    Ok(())
}

/// An uploaded SPAN file, read, parsed and copied into `data/span`.
struct Upload {
    /// The name it is stored under.
    name: String,
    file: SpanFile,
    warnings: Vec<String>,
}

/// Reads and parses an uploaded `.zip` or `.spn` file, then keeps a copy in
/// `span_dir`. A file that does not parse is never stored. Blocking.
fn stage_upload(span_dir: &Path, source: &Path) -> Result<Upload> {
    let original = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let bytes = read_span_input(source)?;
    let file = parse_span_bytes(&bytes)?;
    if file.business_day().is_none() {
        bail!("The SPAN file has no readable business date");
    }
    let name = sanitize_file_name(&original, bytes.starts_with(b"PK"));
    let mut warnings = Vec::new();
    if let Err(err) = store_copy(span_dir, source, &name, &bytes) {
        log::warn!("{err:#}");
        warnings.push(format!(
            "{}, so it will not load by itself at the next start.",
            to_message(err)
        ));
    }
    Ok(Upload {
        name,
        file,
        warnings,
    })
}

/// The loaded file's status, or else the newest stored file loaded, the
/// first time this is asked. None when nothing could be loaded.
async fn status_or_stored(app: &AppState, span: &SpanState) -> Option<SpanStatus> {
    if let Some(book) = span.current() {
        return Some(book.status().clone());
    }
    let mut tried = span.loading.lock().await;
    if let Some(book) = span.current() {
        return Some(book.status().clone());
    }
    if *tried {
        return None;
    }
    *tried = true;
    let stored = stored_span_files(&app.pipeline().paths.span_dir);
    for path in stored.into_iter().take(STARTUP_TRIES) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let parse_path = path.clone();
        let file = match blocking(move || read_span_path(&parse_path)).await {
            Ok(file) => file,
            Err(err) => {
                log::warn!(
                    "could not load the stored SPAN file {}: {err:#}",
                    path.display()
                );
                continue;
            }
        };
        match build_book(app, name, file, Vec::new()).await {
            Ok(book) => return Some(span.set(book)),
            Err(err) => log::warn!(
                "could not load the stored SPAN file {}: {err:#}",
                path.display()
            ),
        }
    }
    None
}

/// Loads an uploaded file and makes it the loaded one. On any error the file
/// loaded before stays loaded.
async fn load_upload(app: &AppState, span: &SpanState, path: &str) -> Result<SpanStatus> {
    let mut tried = span.loading.lock().await;
    *tried = true;
    let source = PathBuf::from(path.trim());
    let span_dir = app.pipeline().paths.span_dir.clone();
    let upload = blocking(move || stage_upload(&span_dir, &source)).await?;
    let book = build_book(app, upload.name, upload.file, upload.warnings).await?;
    Ok(span.set(book))
}

/// The loaded file, or the newest stored one loaded the first time this is asked.
#[tauri::command]
pub async fn span_status(
    app: State<'_, AppState>,
    span: State<'_, SpanState>,
) -> Result<Option<SpanStatus>, String> {
    Ok(status_or_stored(&app, &span).await)
}

/// Parses an uploaded `.zip` or `.spn` SPAN file and makes it the loaded one.
#[tauri::command]
pub async fn span_load(
    app: State<'_, AppState>,
    span: State<'_, SpanState>,
    path: String,
) -> Result<SpanStatus, String> {
    load_upload(&app, &span, &path).await.map_err(to_message)
}

/// Every contract of the loaded file, for the symbol list.
#[tauri::command]
pub async fn span_symbols(span: State<'_, SpanState>) -> Result<Vec<SpanSymbol>, String> {
    Ok(span.loaded()?.symbols())
}

/// Strikes available for a contract and option type (CE or PE), ascending.
#[tauri::command]
pub async fn span_strikes(
    span: State<'_, SpanState>,
    key: String,
    option_type: String,
) -> Result<Vec<f64>, String> {
    span.loaded()?
        .strikes(&key, &option_type)
        .map_err(to_message)
}

/// Margins of the newest leg on its own and of the whole portfolio.
#[tauri::command]
pub async fn span_calculate(
    span: State<'_, SpanState>,
    legs: Vec<SpanLeg>,
) -> Result<SpanResult, String> {
    span.loaded()?.calculate(&legs).map_err(to_message)
}

/// Opens NSE's daily reports page, where the SPAN files are published.
#[tauri::command]
pub async fn open_nse_reports(app: AppHandle) -> Result<(), String> {
    app.opener()
        .open_url(NSE_REPORTS_URL, None::<&str>)
        .map_err(|e| format!("Could not open the browser: {e}"))
}

/// The command path without the UI: a SPAN file is uploaded into a fresh data
/// folder, parsed, stored and priced, then loaded again as at the next start.
/// The data folder already holds what the load would otherwise fetch from NSE
/// (lot sizes, ELM rates, holidays, closing prices), so nothing goes online.
#[cfg(test)]
mod tests {
    use std::time::Instant;

    use chrono::NaiveDate;
    use serde_json::Value;

    use super::*;
    use crate::db::FileRecord;
    use crate::holidays::Holiday;
    use crate::parse::PriceRow;
    use crate::paths::DataPaths;
    use crate::pipeline::Pipeline;
    use crate::span::book::SourceKind;
    use crate::span::refdata::{LOTS_FILE, ael_name};

    /// The sample SPAN file, kept in `samples/` at the project root (not in git);
    /// the env var SPAN_SAMPLE points elsewhere.
    const DEFAULT_SAMPLE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../samples/nsccl.20261207.s.zip"
    );

    fn sample() -> Option<PathBuf> {
        let path = std::env::var_os("SPAN_SAMPLE")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_SAMPLE));
        if path.is_file() {
            Some(path)
        } else {
            println!(
                "SPAN sample {} not found; set SPAN_SAMPLE to run this test. Skipped.",
                path.display()
            );
            None
        }
    }

    fn fixture(name: &str) -> String {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join(name);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    fn day(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    fn close_row(symbol: &str, close: f64) -> PriceRow {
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
            volume: 1,
            turnover: close,
            trades: 1,
        }
    }

    /// App state on a new data folder that already holds the reference data
    /// for business date 2026-12-07.
    fn offline_app(root: &Path) -> AppState {
        let pipeline = Pipeline::open(DataPaths::new(root)).unwrap();
        let span_dir = &pipeline.paths.span_dir;
        // Written, not copied, so the lot size file is fresh and not fetched again.
        std::fs::write(span_dir.join(LOTS_FILE), fixture("fo_mktlots.csv")).unwrap();
        std::fs::write(
            span_dir.join(ael_name(day("2026-12-07"))),
            fixture("ael_07122026.csv"),
        )
        .unwrap();
        pipeline
            .db
            .replace_holidays(&[Holiday {
                segment: "FO".into(),
                date: "2026-12-25".into(),
                weekday: "Friday".into(),
                description: "Christmas".into(),
                morning_session: None,
                evening_session: None,
            }])
            .unwrap();
        let csv = root.join("closes.csv");
        pipeline
            .db
            .replace_day(
                day("2026-12-07"),
                &FileRecord {
                    format: "udiff",
                    source_url: "test",
                    zip_path: &csv,
                    csv_path: &csv,
                    file_rows: 2,
                },
                &[close_row("RELIANCE", 1339.0), close_row("SBIN", 1129.8)],
            )
            .unwrap();
        AppState::new(pipeline)
    }

    /// Legs and Zerodha's answer of one case of the golden fixture.
    fn golden(name: &str) -> (Vec<SpanLeg>, Value) {
        let fixture: Value = serde_json::from_str(&fixture("zerodha_golden.json")).unwrap();
        let case = fixture["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == name)
            .unwrap_or_else(|| panic!("no golden case {name}"));
        let legs = serde_json::from_value(case["legs"].clone()).unwrap();
        (legs, case["zerodha"].clone())
    }

    fn assert_margin(case: &str, part: &str, got: &Value, want: &Value) {
        for field in ["span", "exposure", "netoptionvalue", "spread", "total"] {
            let (g, w) = (got[field].as_f64().unwrap(), want[field].as_f64().unwrap());
            assert!(
                (g - w).abs() <= 0.005,
                "{case} {part}.{field}: got {g}, Zerodha {w}"
            );
        }
    }

    #[test]
    fn uploads_prices_and_reloads_the_sample() {
        let Some(sample) = sample() else {
            return;
        };
        let data = tempfile::tempdir().unwrap();
        let app = offline_app(data.path());
        let span = SpanState::default();

        // Upload, as span_load does.
        let started = Instant::now();
        let status =
            tauri::async_runtime::block_on(load_upload(&app, &span, &sample.to_string_lossy()))
                .unwrap();
        println!(
            "loaded the sample in {:.2} s",
            started.elapsed().as_secs_f64()
        );
        assert_eq!(status.file_name, "nsccl.20261207.s.zip");
        assert_eq!(status.business_date, "2026-12-07");
        assert_eq!(status.trade_date, "2026-12-08");
        assert_eq!(status.created_at.as_deref(), Some("2026-12-07 18:17"));
        assert!(status.is_settlement);
        assert_eq!((status.underlyings, status.contracts), (224, 673));
        assert_eq!(status.lot_sizes.kind, SourceKind::Cache);
        assert_eq!(status.elm.kind, SourceKind::Cache);
        assert_eq!(status.prices.kind, SourceKind::Bhavcopy);
        let stored = app.pipeline().paths.span_dir.join("nsccl.20261207.s.zip");
        assert_eq!(
            std::fs::metadata(&stored).unwrap().len(),
            std::fs::metadata(&sample).unwrap().len()
        );

        // The status reaches the frontend in camelCase.
        let json = serde_json::to_value(&status).unwrap();
        for key in [
            "fileName",
            "businessDate",
            "tradeDate",
            "createdAt",
            "isSettlement",
        ] {
            assert!(json.get(key).is_some(), "status has no {key}");
        }
        assert_eq!(json["lotSizes"]["kind"], "cache");
        assert_eq!(json["exchange"], "NFO");

        // span_symbols and span_strikes.
        let book = span.loaded().unwrap();
        let nifty: Vec<String> = book
            .symbols()
            .into_iter()
            .filter(|s| s.underlying == "NIFTY")
            .map(|s| s.key)
            .collect();
        assert_eq!(
            nifty,
            [
                "NIFTY26D08",
                "NIFTY26D15",
                "NIFTY26D22",
                "NIFTY26DEC",
                "NIFTY27105",
                "NIFTY27JAN",
                "NIFTY27FEB"
            ]
        );
        let strikes = book.strikes("NIFTY26DEC", "CE").unwrap();
        assert!(strikes.windows(2).all(|w| w[0] < w[1]));
        assert!(strikes.contains(&26000.0));

        // span_calculate with legs exactly as the frontend sends them.
        let legs: Vec<SpanLeg> = serde_json::from_str(
            r#"[{"exchange":"NFO","product":"FUT","scrip":"NIFTY26DEC","optionType":null,"strike":null,"qty":65,"trade":"buy"},
                {"exchange":"NFO","product":"FUT","scrip":"NIFTY27JAN","optionType":null,"strike":null,"qty":65,"trade":"sell"}]"#,
        )
        .unwrap();
        let (golden_legs, zerodha) = golden("calspread");
        assert_eq!(legs, golden_legs);
        let result = serde_json::to_value(book.calculate(&legs).unwrap()).unwrap();
        assert_margin("calspread", "last", &result["last"], &zerodha["last"]);
        assert_margin("calspread", "total", &result["total"], &zerodha["total"]);
        for case in ["z1", "cal_three", "cal_sd_lj_lf"] {
            let (legs, zerodha) = golden(case);
            let result = serde_json::to_value(book.calculate(&legs).unwrap()).unwrap();
            assert_margin(case, "last", &result["last"], &zerodha["last"]);
            assert_margin(case, "total", &result["total"], &zerodha["total"]);
        }
        let missing: Vec<SpanLeg> = serde_json::from_str(
            r#"[{"exchange":"NFO","product":"OPT","scrip":"NIFTY26DEC","optionType":"CE","strike":26010,"qty":65,"trade":"sell"}]"#,
        )
        .unwrap();
        assert_eq!(
            book.calculate(&missing).map_err(to_message).unwrap_err(),
            "No contract NIFTY 29-DEC-2026 26010 CE in the SPAN file"
        );

        // A file that is not a SPAN file is refused and the loaded one stays.
        let uploads = tempfile::tempdir().unwrap();
        let bad = uploads.path().join("nsccl.20261208.s.zip");
        std::fs::write(&bad, b"PK\x03\x04 not really a zip").unwrap();
        let err = tauri::async_runtime::block_on(load_upload(&app, &span, &bad.to_string_lossy()))
            .map_err(to_message)
            .unwrap_err();
        assert_eq!(err, "The file is not a valid zip archive");
        assert_eq!(
            span.current().unwrap().status().file_name,
            "nsccl.20261207.s.zip"
        );
        assert!(
            !app.pipeline()
                .paths
                .span_dir
                .join("nsccl.20261208.s.zip")
                .exists(),
            "a file that failed to parse must not be stored"
        );

        // The next start loads the stored copy by itself, as span_status does.
        let restarted = SpanState::default();
        let again = tauri::async_runtime::block_on(status_or_stored(&app, &restarted)).unwrap();
        assert_eq!(again, status);
        let result =
            serde_json::to_value(restarted.loaded().unwrap().calculate(&legs).unwrap()).unwrap();
        assert_margin("calspread", "total", &result["total"], &zerodha["total"]);
    }

    #[test]
    fn stored_copies_are_whole_or_absent() {
        let dir = tempfile::tempdir().unwrap();
        let span_dir = dir.path().join("span");
        let source = dir.path().join("upload.zip");
        std::fs::write(&source, b"first").unwrap();
        let name = "nsccl.20261207.s.zip";
        store_copy(&span_dir, &source, name, b"first").unwrap();
        store_copy(&span_dir, &source, name, b"second").unwrap();
        assert_eq!(std::fs::read(span_dir.join(name)).unwrap(), b"second");

        // A copy that cannot be put in place leaves nothing behind.
        std::fs::create_dir(span_dir.join("nsccl.20261208.s.zip")).unwrap();
        assert!(store_copy(&span_dir, &source, "nsccl.20261208.s.zip", b"third").is_err());
        let mut names: Vec<String> = std::fs::read_dir(&span_dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, [name, "nsccl.20261208.s.zip"]);

        // Storing the stored file itself writes nothing.
        let stored = span_dir.join(name);
        store_copy(&span_dir, &stored, name, b"second").unwrap();
        assert_eq!(std::fs::read(&stored).unwrap(), b"second");
    }

    #[test]
    fn nothing_stored_means_no_status() {
        let data = tempfile::tempdir().unwrap();
        let app = offline_app(data.path());
        let span = SpanState::default();
        assert_eq!(
            tauri::async_runtime::block_on(status_or_stored(&app, &span)),
            None
        );
        assert_eq!(span.loaded().err().as_deref(), Some(NOTHING_LOADED));
    }
}
