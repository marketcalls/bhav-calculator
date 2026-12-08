//! Reads a bhavcopy archive and keeps only the stock prices.
//!
//! Every row of the cash market bhavcopy is tagged as an instrument of type STK,
//! including gold bonds, government securities, REITs and corporate bonds, so the
//! security series is what separates stocks from everything else.

use std::io::{Cursor, Read};

use anyhow::{Context, Result, bail};
use chrono::NaiveDate;
use zip::ZipArchive;

use crate::source::Format;

/// Series that hold equity shares:
/// EQ  normal rolling settlement
/// BE  trade for trade (book entry)
/// BZ  trade for trade, companies not complying with listing rules
/// SM  SME platform
/// ST  SME platform, trade for trade
pub const STOCK_SERIES: &[&str] = &["EQ", "BE", "BZ", "SM", "ST"];

#[derive(Debug, Clone, PartialEq)]
pub struct PriceRow {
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
    /// Traded value in rupees.
    pub turnover: f64,
    pub trades: i64,
}

#[derive(Debug)]
pub struct ParsedBhavcopy {
    pub format: Format,
    /// Data rows in the file, before keeping only stock series.
    pub file_rows: usize,
    /// Stock rows that could not be read and were left out.
    pub skipped_rows: usize,
    pub rows: Vec<PriceRow>,
}

/// Returns the name and content of the CSV file inside a bhavcopy archive.
pub fn extract_csv(zip_bytes: &[u8]) -> Result<(String, Vec<u8>)> {
    let mut archive = ZipArchive::new(Cursor::new(zip_bytes))
        .context("The downloaded file is not a valid zip archive")?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .context("Could not read the zip archive")?;
        let name = entry
            .name()
            .context("The zip archive has an unreadable file name")?
            .into_owned();
        if entry.is_dir() || !name.to_ascii_lowercase().ends_with(".csv") {
            continue;
        }
        let mut content = Vec::with_capacity(usize::try_from(entry.size()).unwrap_or(0));
        entry
            .read_to_end(&mut content)
            .context("Could not unzip the bhavcopy")?;
        return Ok((name, content));
    }
    bail!("The zip archive does not contain a CSV file")
}

struct ColumnNames {
    date: &'static str,
    symbol: &'static str,
    series: &'static str,
    isin: &'static str,
    open: &'static str,
    high: &'static str,
    low: &'static str,
    close: &'static str,
    last: &'static str,
    prev_close: &'static str,
    volume: &'static str,
    turnover: &'static str,
    trades: &'static str,
}

const UDIFF_COLUMNS: ColumnNames = ColumnNames {
    date: "TradDt",
    symbol: "TckrSymb",
    series: "SctySrs",
    isin: "ISIN",
    open: "OpnPric",
    high: "HghPric",
    low: "LwPric",
    close: "ClsPric",
    last: "LastPric",
    prev_close: "PrvsClsgPric",
    volume: "TtlTradgVol",
    turnover: "TtlTrfVal",
    trades: "TtlNbOfTxsExctd",
};

const LEGACY_COLUMNS: ColumnNames = ColumnNames {
    date: "TIMESTAMP",
    symbol: "SYMBOL",
    series: "SERIES",
    isin: "ISIN",
    open: "OPEN",
    high: "HIGH",
    low: "LOW",
    close: "CLOSE",
    last: "LAST",
    prev_close: "PREVCLOSE",
    volume: "TOTTRDQTY",
    turnover: "TOTTRDVAL",
    trades: "TOTALTRADES",
};

struct Columns {
    date: usize,
    symbol: usize,
    series: usize,
    isin: usize,
    open: usize,
    high: usize,
    low: usize,
    close: usize,
    last: usize,
    prev_close: usize,
    volume: usize,
    turnover: usize,
    trades: usize,
}

impl Columns {
    fn resolve(headers: &csv::StringRecord, names: &ColumnNames) -> Result<Self> {
        let find = |name: &str| {
            headers
                .iter()
                .position(|h| h.trim_start_matches('\u{feff}').eq_ignore_ascii_case(name))
                .with_context(|| format!("The bhavcopy has no {name} column"))
        };
        Ok(Self {
            date: find(names.date)?,
            symbol: find(names.symbol)?,
            series: find(names.series)?,
            isin: find(names.isin)?,
            open: find(names.open)?,
            high: find(names.high)?,
            low: find(names.low)?,
            close: find(names.close)?,
            last: find(names.last)?,
            prev_close: find(names.prev_close)?,
            volume: find(names.volume)?,
            turnover: find(names.turnover)?,
            trades: find(names.trades)?,
        })
    }
}

fn detect_format(headers: &csv::StringRecord) -> Result<Format> {
    let has = |name: &str| {
        headers
            .iter()
            .any(|h| h.trim_start_matches('\u{feff}').eq_ignore_ascii_case(name))
    };
    if has("TckrSymb") {
        Ok(Format::Udiff)
    } else if has("SYMBOL") && has("SERIES") {
        Ok(Format::Legacy)
    } else {
        bail!("The file is not an NSE equity bhavcopy (unknown columns)")
    }
}

/// Parses a bhavcopy CSV in either layout and keeps the rows of [`STOCK_SERIES`].
/// Fails if the file belongs to a different trading day than `expected_date`.
pub fn parse_bhavcopy(csv_bytes: &[u8], expected_date: NaiveDate) -> Result<ParsedBhavcopy> {
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(csv_bytes);

    let headers = reader
        .headers()
        .context("Could not read the CSV header")?
        .clone();
    let format = detect_format(&headers)?;
    let names = match format {
        Format::Udiff => &UDIFF_COLUMNS,
        Format::Legacy => &LEGACY_COLUMNS,
    };
    let col = Columns::resolve(&headers, names)?;

    let mut file_rows = 0;
    let mut skipped_rows = 0;
    let mut date_checked = false;
    let mut rows = Vec::new();

    for record in reader.records() {
        let record = record.context("The CSV file is damaged")?;
        file_rows += 1;

        if !date_checked && let Some(file_date) = parse_date(field(&record, col.date)) {
            if file_date != expected_date {
                bail!("NSE served the bhavcopy for {file_date} instead of {expected_date}");
            }
            date_checked = true;
        }

        let series = field(&record, col.series);
        if !STOCK_SERIES.contains(&series) {
            continue;
        }
        match read_row(&record, &col) {
            Some(row) => rows.push(row),
            None => skipped_rows += 1,
        }
    }

    Ok(ParsedBhavcopy {
        format,
        file_rows,
        skipped_rows,
        rows,
    })
}

fn read_row(record: &csv::StringRecord, col: &Columns) -> Option<PriceRow> {
    let symbol = field(record, col.symbol);
    if symbol.is_empty() {
        return None;
    }
    Some(PriceRow {
        symbol: symbol.to_string(),
        series: field(record, col.series).to_string(),
        isin: field(record, col.isin).to_string(),
        open: number(field(record, col.open))?,
        high: number(field(record, col.high))?,
        low: number(field(record, col.low))?,
        close: number(field(record, col.close))?,
        last: number_or_zero(field(record, col.last))?,
        prev_close: number_or_zero(field(record, col.prev_close))?,
        volume: number_or_zero(field(record, col.volume))? as i64,
        turnover: number_or_zero(field(record, col.turnover))?,
        trades: number_or_zero(field(record, col.trades))? as i64,
    })
}

fn field(record: &csv::StringRecord, index: usize) -> &str {
    record.get(index).unwrap_or("")
}

fn number(value: &str) -> Option<f64> {
    value
        .replace(',', "")
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

fn number_or_zero(value: &str) -> Option<f64> {
    if value.is_empty() || value == "-" {
        Some(0.0)
    } else {
        number(value)
    }
}

/// UDiFF writes 2026-12-07, the legacy layout writes 05-JUL-2024.
fn parse_date(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .or_else(|_| NaiveDate::parse_from_str(value, "%d-%b-%Y"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const UDIFF_SAMPLE: &str = "\
TradDt,BizDt,Sgmt,Src,FinInstrmTp,FinInstrmId,ISIN,TckrSymb,SctySrs,XpryDt,FininstrmActlXpryDt,StrkPric,OptnTp,FinInstrmNm,OpnPric,HghPric,LwPric,ClsPric,LastPric,PrvsClsgPric,UndrlygPric,SttlmPric,OpnIntrst,ChngInOpnIntrst,TtlTradgVol,TtlTrfVal,TtlNbOfTxsExctd,SsnId,NewBrdLotQty,Rmks,Rsvd1,Rsvd2,Rsvd3,Rsvd4
2026-12-07,2026-12-07,CM,NSE,STK,19078,IN0020200104,SGBJUN28,GB,,,,,2.5%GOLDBONDS2028SR-III,12555.01,12900.00,12535.01,12841.04,12839.39,12529.30,,12841.04,,,256,3278484.51,58,F1,1,,,,,
2026-12-07,2026-12-07,CM,NSE,STK,2885,INE002A01018,RELIANCE,EQ,,,,,RELIANCE INDUSTRIES LTD,1500.00,1520.50,1495.10,1512.35,1512.00,1498.80,,1512.35,,,8123456,12285000000.25,250311,F1,1,,,,,
2026-12-07,2026-12-07,CM,NSE,STK,12345,INE000X01011,SMEXYZ,SM,,,,,SME XYZ LTD,45.00,46.00,44.50,45.75,45.80,44.90,,45.75,,,12000,549000.00,12,F1,1,,,,,
";

    const LEGACY_SAMPLE: &str = "\
SYMBOL,SERIES,OPEN,HIGH,LOW,CLOSE,LAST,PREVCLOSE,TOTTRDQTY,TOTTRDVAL,TIMESTAMP,TOTALTRADES,ISIN,
0MOFSL27,N3,990,990,990,990,990,980,50,49500,05-JUL-2024,1,INE338I07099,
TCS,EQ,3990.05,4010,3965.2,3998.4,3999,3985.15,1520345,6078123456.7,05-JUL-2024,98213,INE467B01029,
SOMEBE,BE,12.5,12.9,12.1,12.7,12.7,12.4,3000,38100,05-JUL-2024,25,INE111A01011,
";

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn udiff_keeps_only_stock_series() {
        let parsed = parse_bhavcopy(UDIFF_SAMPLE.as_bytes(), d(2026, 12, 7)).unwrap();
        assert_eq!(parsed.format, Format::Udiff);
        assert_eq!(parsed.file_rows, 3);
        assert_eq!(parsed.skipped_rows, 0);
        let symbols: Vec<_> = parsed.rows.iter().map(|r| r.symbol.as_str()).collect();
        assert_eq!(symbols, ["RELIANCE", "SMEXYZ"]);

        let reliance = &parsed.rows[0];
        assert_eq!(reliance.series, "EQ");
        assert_eq!(reliance.isin, "INE002A01018");
        assert_eq!(reliance.open, 1500.0);
        assert_eq!(reliance.high, 1520.5);
        assert_eq!(reliance.low, 1495.1);
        assert_eq!(reliance.close, 1512.35);
        assert_eq!(reliance.prev_close, 1498.8);
        assert_eq!(reliance.volume, 8_123_456);
        assert_eq!(reliance.trades, 250_311);
    }

    #[test]
    fn legacy_layout_with_trailing_comma() {
        let parsed = parse_bhavcopy(LEGACY_SAMPLE.as_bytes(), d(2024, 7, 5)).unwrap();
        assert_eq!(parsed.format, Format::Legacy);
        assert_eq!(parsed.file_rows, 3);
        let symbols: Vec<_> = parsed.rows.iter().map(|r| r.symbol.as_str()).collect();
        assert_eq!(symbols, ["TCS", "SOMEBE"]);
        assert_eq!(parsed.rows[0].close, 3998.4);
        assert_eq!(parsed.rows[0].volume, 1_520_345);
    }

    #[test]
    fn rejects_file_for_another_day() {
        let err = parse_bhavcopy(UDIFF_SAMPLE.as_bytes(), d(2026, 12, 8)).unwrap_err();
        assert!(err.to_string().contains("instead of"), "{err}");
    }

    #[test]
    fn reads_both_date_styles() {
        assert_eq!(parse_date("2026-12-07"), Some(d(2026, 12, 7)));
        assert_eq!(parse_date("05-JUL-2024"), Some(d(2024, 7, 5)));
    }

    #[test]
    fn rejects_unknown_csv() {
        let err = parse_bhavcopy(b"a,b,c\n1,2,3\n", d(2026, 12, 7)).unwrap_err();
        assert!(
            err.to_string().contains("not an NSE equity bhavcopy"),
            "{err}"
        );
    }
}
