//! Shared helpers of the SPAN integration tests.

#![allow(dead_code)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use bhav_downloader_lib::span::{
    ElmRates, LotTable, References, Source, SourceKind, SpanBook, SpanFile, SpanLeg, read_span_path,
};
use chrono::NaiveDate;
use serde::Deserialize;

/// The sample SPAN file, kept in `samples/` at the project root (not in git);
/// the env var SPAN_SAMPLE points elsewhere.
pub const DEFAULT_SAMPLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../samples/nsccl.20261207.s.zip"
);

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

pub fn read_fixture(name: &str) -> String {
    std::fs::read_to_string(fixture(name)).unwrap_or_else(|e| panic!("fixture {name}: {e}"))
}

/// The sample's path, or None (with a note) when it is not on this machine.
pub fn sample_path() -> Option<PathBuf> {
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

/// Parses the sample and reports how long it took.
pub fn parse_sample() -> Option<(SpanFile, Duration)> {
    let path = sample_path()?;
    let started = Instant::now();
    let file = read_span_path(&path).unwrap_or_else(|e| panic!("{}: {e:#}", path.display()));
    Some((file, started.elapsed()))
}

/// A book with the fixture lot sizes and ELM rates and the given prices.
pub fn book(file: SpanFile, trade_date: &str, prices: HashMap<String, f64>) -> SpanBook {
    let lots = LotTable::parse(&read_fixture("fo_mktlots.csv")).unwrap();
    let elm = ElmRates::parse_ael(&read_fixture("ael_07122026.csv"), lots.indices()).unwrap();
    let refs = References {
        lots,
        lot_source: Source::new(SourceKind::Bundled, "test fixture"),
        elm,
        elm_source: Source::new(SourceKind::Cache, "test fixture"),
        prices,
        price_source: Source::new(SourceKind::Bhavcopy, "test fixture"),
        trade_date: NaiveDate::parse_from_str(trade_date, "%Y-%m-%d").unwrap(),
        warnings: Vec::new(),
    };
    SpanBook::new("nsccl.20261207.s.zip", file, refs).unwrap()
}

/// A leg of the fixtures: the calculator's leg plus the contract it must resolve to.
#[derive(Debug, Clone, Deserialize)]
pub struct FixtureLeg {
    #[serde(flatten)]
    pub leg: SpanLeg,
    pub symbol: String,
    /// YYYYMMDD.
    pub expiry: String,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Expected {
    pub span: f64,
    pub exposure: f64,
    pub netoptionvalue: f64,
    pub total: f64,
}

/// Checks that every leg's catalogue key resolves to the fixture's symbol and expiry.
pub fn check_keys(book: &SpanBook, case: &str, legs: &[FixtureLeg]) -> Vec<String> {
    let mut problems = Vec::new();
    for l in legs {
        match book.catalogue.get(&l.leg.scrip) {
            Some(entry)
                if entry.symbol.underlying == l.symbol && entry.period.to_string() == l.expiry => {}
            Some(entry) => problems.push(format!(
                "{case}: {} is {} {} in the catalogue, the fixture says {} {}",
                l.leg.scrip, entry.symbol.underlying, entry.period, l.symbol, l.expiry
            )),
            None => problems.push(format!("{case}: {} is not in the catalogue", l.leg.scrip)),
        }
    }
    problems
}
