//! Lot sizes and the contract catalogue (Zerodha's symbol list).
//!
//! Underlyings are those in both the SPAN file and NSE's lot size file.
//!
//! - Monthly contracts are the futures expiries. When a month has more than
//!   one futures expiry (NSE lists a Tuesday and a Thursday set), the earliest
//!   is taken. Key `SYMBOL + YY + MON` (`NIFTY26DEC`).
//! - Weekly contracts are option expiries without a futures contract that fall
//!   before the underlying's last futures expiry. Key `SYMBOL + YY + M + DD`
//!   with M = 1 to 9 for January to September, then O, N, D (`NIFTY26D08`).
//! - The lot size is the lot file's column for the contract's month; when that
//!   cell is blank, the nearest earlier month with a value.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::{Result, bail};
use chrono::{Datelike, NaiveDate};
use serde::Serialize;

use super::model::{SpanFile, period_date};

const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];

/// Weekly month codes: 1 to 9, then O, N, D.
const WEEKLY_MONTHS: [char; 12] = ['1', '2', '3', '4', '5', '6', '7', '8', '9', 'O', 'N', 'D'];

/// The line that starts the stock section of the lot size file.
const STOCK_SECTION: &str = "derivatives on individual securities";

/// NSE's F&O lot sizes (`fo_mktlots.csv`).
#[derive(Debug, Clone, Default)]
pub struct LotTable {
    /// Contract month of each value column, as (year, month).
    months: Vec<Option<(i32, u32)>>,
    /// Lot sizes by upper case symbol, one per value column.
    lots: HashMap<String, Vec<Option<u32>>>,
    /// Symbols listed before the stock section.
    indices: BTreeSet<String>,
}

/// Reads a month header such as `DEC-26`.
fn parse_month(text: &str) -> Option<(i32, u32)> {
    let (mon, yy) = text.trim().split_once('-')?;
    let month = MONTHS
        .iter()
        .position(|m| m.eq_ignore_ascii_case(mon.trim()))? as u32
        + 1;
    let yy: i32 = yy.trim().parse().ok()?;
    let year = if yy < 100 { 2000 + yy } else { yy };
    Some((year, month))
}

impl LotTable {
    pub fn parse(text: &str) -> Result<Self> {
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .trim(csv::Trim::All)
            .from_reader(text.as_bytes());
        let mut table = LotTable::default();
        let mut header_seen = false;
        let mut in_stocks = false;
        for record in reader.records() {
            let Ok(record) = record else { continue };
            let first = record.get(0).unwrap_or("");
            let symbol = record.get(1).unwrap_or("");
            if first.to_ascii_lowercase().contains(STOCK_SECTION) {
                in_stocks = true;
            }
            if symbol.eq_ignore_ascii_case("symbol") {
                // A header row: the months of the value columns.
                header_seen = true;
                for (i, cell) in record.iter().skip(2).enumerate() {
                    if let Some(month) = parse_month(cell) {
                        if table.months.len() <= i {
                            table.months.resize(i + 1, None);
                        }
                        table.months[i] = Some(month);
                    }
                }
                continue;
            }
            if !header_seen || symbol.is_empty() {
                continue;
            }
            let symbol = symbol.to_uppercase();
            let lots = record
                .iter()
                .skip(2)
                .map(|cell| cell.parse::<u32>().ok().filter(|lot| *lot > 0))
                .collect();
            if !in_stocks {
                table.indices.insert(symbol.clone());
            }
            table.lots.insert(symbol, lots);
        }
        if table.lots.is_empty() || table.months.iter().all(Option::is_none) {
            bail!("The lot size file from NSE is not in the expected format");
        }
        Ok(table)
    }

    pub fn len(&self) -> usize {
        self.lots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lots.is_empty()
    }

    pub fn contains(&self, symbol: &str) -> bool {
        self.lots.contains_key(symbol)
    }

    /// Index underlyings: the rows before the stock section.
    pub fn indices(&self) -> impl Iterator<Item = &str> {
        self.indices.iter().map(String::as_str)
    }

    pub fn is_index(&self, symbol: &str) -> bool {
        self.indices.contains(symbol)
    }

    /// Lot size of a contract expiring in `year`/`month`: that month's column,
    /// or when blank the nearest earlier month with a value, or failing that
    /// the nearest later one.
    pub fn lot(&self, symbol: &str, year: i32, month: u32) -> Option<u32> {
        let row = self.lots.get(symbol)?;
        let target = (year, month);
        let mut earlier: Option<((i32, u32), u32)> = None;
        let mut later: Option<((i32, u32), u32)> = None;
        for (column, lot) in self.months.iter().zip(row) {
            let (Some(when), Some(lot)) = (column, lot) else {
                continue;
            };
            if *when <= target {
                if earlier.is_none_or(|(w, _)| *when > w) {
                    earlier = Some((*when, *lot));
                }
            } else if later.is_none_or(|(w, _)| *when < w) {
                later = Some((*when, *lot));
            }
        }
        earlier.or(later).map(|(_, lot)| lot)
    }
}

/// One contract of the catalogue, as the frontend receives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpanSymbol {
    /// `NIFTY26DEC` or `NIFTY26D08`.
    pub key: String,
    /// `NIFTY 29-DEC-2026`.
    pub label: String,
    pub underlying: String,
    /// YYYY-MM-DD.
    pub expiry: String,
    pub lot: u32,
    pub weekly: bool,
    pub has_futures: bool,
}

#[derive(Debug, Clone)]
pub struct CatalogEntry {
    pub symbol: SpanSymbol,
    /// Expiry as YYYYMMDD.
    pub period: u32,
}

/// The contracts the calculator offers, sorted by underlying, then expiry.
#[derive(Debug, Clone, Default)]
pub struct Catalogue {
    entries: Vec<CatalogEntry>,
    by_key: HashMap<String, usize>,
}

/// `29-DEC-2026`.
pub fn date_label(date: NaiveDate) -> String {
    format!(
        "{:02}-{}-{}",
        date.day(),
        MONTHS[date.month0() as usize],
        date.year()
    )
}

pub fn monthly_key(symbol: &str, date: NaiveDate) -> String {
    format!(
        "{symbol}{:02}{}",
        date.year() % 100,
        MONTHS[date.month0() as usize]
    )
}

pub fn weekly_key(symbol: &str, date: NaiveDate) -> String {
    format!(
        "{symbol}{:02}{}{:02}",
        date.year() % 100,
        WEEKLY_MONTHS[date.month0() as usize],
        date.day()
    )
}

impl Catalogue {
    pub fn build(file: &SpanFile, lots: &LotTable) -> Self {
        let mut underlyings: Vec<&String> = file
            .commodities
            .keys()
            .filter(|code| lots.contains(code))
            .collect();
        underlyings.sort();

        let mut entries = Vec::new();
        for symbol in underlyings {
            let commodity = &file.commodities[symbol];
            let futures: BTreeSet<u32> = commodity
                .futures
                .iter()
                .map(|f| f.expiry)
                .filter(|e| period_date(*e).is_some())
                .collect();
            let Some(&last_future) = futures.last() else {
                continue;
            };
            // The earliest futures expiry of each month.
            let mut monthly: BTreeMap<u32, u32> = BTreeMap::new();
            for &expiry in &futures {
                monthly.entry(expiry / 100).or_insert(expiry);
            }
            let mut contracts: Vec<(u32, bool)> =
                monthly.values().map(|&expiry| (expiry, false)).collect();
            let weekly: BTreeSet<u32> = commodity
                .options
                .iter()
                .map(|o| o.expiry)
                .filter(|e| !futures.contains(e) && *e < last_future && period_date(*e).is_some())
                .collect();
            contracts.extend(weekly.into_iter().map(|expiry| (expiry, true)));
            contracts.sort_unstable();

            for (period, is_weekly) in contracts {
                let Some(date) = period_date(period) else {
                    continue;
                };
                let Some(lot) = lots.lot(symbol, date.year(), date.month()) else {
                    continue;
                };
                let key = if is_weekly {
                    weekly_key(symbol, date)
                } else {
                    monthly_key(symbol, date)
                };
                entries.push(CatalogEntry {
                    symbol: SpanSymbol {
                        key,
                        label: format!("{symbol} {}", date_label(date)),
                        underlying: symbol.clone(),
                        expiry: date.format("%Y-%m-%d").to_string(),
                        lot,
                        weekly: is_weekly,
                        has_futures: !is_weekly,
                    },
                    period,
                });
            }
        }
        let mut by_key = HashMap::with_capacity(entries.len());
        for (i, entry) in entries.iter().enumerate() {
            by_key.entry(entry.symbol.key.clone()).or_insert(i);
        }
        Self { entries, by_key }
    }

    pub fn get(&self, key: &str) -> Option<&CatalogEntry> {
        self.by_key
            .get(&key.trim().to_uppercase())
            .map(|&i| &self.entries[i])
    }

    pub fn entries(&self) -> &[CatalogEntry] {
        &self.entries
    }

    pub fn symbols(&self) -> Vec<SpanSymbol> {
        self.entries.iter().map(|e| e.symbol.clone()).collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Number of distinct underlyings.
    pub fn underlying_count(&self) -> usize {
        let mut count = 0;
        let mut last: Option<&str> = None;
        for entry in &self.entries {
            if last != Some(entry.symbol.underlying.as_str()) {
                count += 1;
                last = Some(&entry.symbol.underlying);
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::span::model::{Commodity, Contract, ContractKind, OptionKind};

    const LOTS: &str = "UNDERLYING                          ,SYMBOL    ,DEC-26     ,JAN-27     ,FEB-27     ,MAR-27     ,JUN-27     \n\
NIFTY 50                            ,NIFTY     ,65         ,65         ,65         ,65         ,65         \n\
NIFTY BANK                          ,BANKNIFTY ,30         ,30         ,35         ,           ,           \n\
Derivatives on Individual Securities,Symbol    ,DEC-26     ,JAN-27     ,FEB-27     ,           ,           \n\
APOLLO HOSPITALS ENTER. L           ,APOLLOHOSP,125        ,75         ,75         ,           ,           \n\
MAHINDRA & MAHINDRA LTD             ,M&M       ,200        ,           ,200        ,           ,           \n";

    #[test]
    fn lot_table_sections_and_months() {
        let lots = LotTable::parse(LOTS).unwrap();
        assert_eq!(lots.len(), 4);
        assert_eq!(lots.indices().collect::<Vec<_>>(), ["BANKNIFTY", "NIFTY"]);
        assert!(!lots.is_index("APOLLOHOSP"));
        assert_eq!(lots.lot("APOLLOHOSP", 2026, 12), Some(125));
        assert_eq!(lots.lot("APOLLOHOSP", 2027, 1), Some(75));
        // Blank January cell: the nearest earlier month.
        assert_eq!(lots.lot("M&M", 2027, 1), Some(200));
        // Months past the last column, and months without a column.
        assert_eq!(lots.lot("BANKNIFTY", 2027, 9), Some(35));
        assert_eq!(lots.lot("NIFTY", 2027, 4), Some(65));
        // Before the first column: the earliest value.
        assert_eq!(lots.lot("APOLLOHOSP", 2026, 11), Some(125));
        assert_eq!(lots.lot("UNKNOWN", 2026, 12), None);
        assert!(LotTable::parse("not,a lot file\n1,2\n").is_err());
    }

    #[test]
    fn keys_and_labels() {
        let d = |y, m, day| NaiveDate::from_ymd_opt(y, m, day).unwrap();
        assert_eq!(monthly_key("NIFTY", d(2026, 12, 29)), "NIFTY26DEC");
        assert_eq!(weekly_key("NIFTY", d(2026, 12, 8)), "NIFTY26D08");
        assert_eq!(weekly_key("NIFTY", d(2027, 1, 5)), "NIFTY27105");
        assert_eq!(weekly_key("NIFTY", d(2026, 10, 13)), "NIFTY26O13");
        assert_eq!(weekly_key("NIFTY", d(2026, 11, 3)), "NIFTY26N03");
        assert_eq!(date_label(d(2027, 1, 5)), "05-JAN-2027");
    }

    fn contract(kind: ContractKind, expiry: u32) -> Contract {
        Contract {
            kind,
            pf_id: 0,
            contract_id: 0,
            expiry,
            strike: 100.0,
            price: 1.0,
            delta: 0.0,
            volatility: 0.0,
            cvf: 1.0,
            risk: [0.0; 16],
            composite_delta: 0.0,
        }
    }

    #[test]
    fn catalogue_from_futures_and_options() {
        let call = ContractKind::Option(OptionKind::Call);
        let mut file = SpanFile::default();
        let mut nifty = Commodity::new("NIFTY");
        nifty.futures = [20261229, 20270125]
            .map(|e| contract(ContractKind::Future, e))
            .to_vec();
        nifty.options = [20261208, 20261229, 20270105, 20270125, 20270330]
            .map(|e| contract(call, e))
            .to_vec();
        let mut mm = Commodity::new("M&M");
        // Tuesday and Thursday sets: only the earliest of each month is listed.
        mm.futures = [20261229, 20261231, 20270125, 20270128]
            .map(|e| contract(ContractKind::Future, e))
            .to_vec();
        mm.options = [20261229, 20261231].map(|e| contract(call, e)).to_vec();
        let mut test = Commodity::new("011NSETEST");
        test.futures = vec![contract(ContractKind::Future, 20261229)];
        for c in [nifty, mm, test] {
            file.commodities.insert(c.code.clone(), c);
        }

        let lots = LotTable::parse(LOTS).unwrap();
        let catalogue = Catalogue::build(&file, &lots);
        let keys: Vec<&str> = catalogue
            .entries()
            .iter()
            .map(|e| e.symbol.key.as_str())
            .collect();
        assert_eq!(
            keys,
            [
                "M&M26DEC",
                "M&M27JAN",
                "NIFTY26D08",
                "NIFTY26DEC",
                "NIFTY27105",
                "NIFTY27JAN"
            ]
        );
        assert_eq!(catalogue.underlying_count(), 2);
        let jan = catalogue.get("m&m27jan").unwrap();
        assert_eq!(jan.period, 20270125);
        assert_eq!(jan.symbol.lot, 200);
        assert_eq!(jan.symbol.label, "M&M 25-JAN-2027");
        let weekly = catalogue.get("NIFTY27105").unwrap();
        assert!(weekly.symbol.weekly && !weekly.symbol.has_futures);
        assert_eq!(weekly.symbol.expiry, "2027-01-05");
        assert!(catalogue.get("011NSETEST26DEC").is_none());
    }
}
