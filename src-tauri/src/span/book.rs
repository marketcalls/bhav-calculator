//! A loaded SPAN file with everything needed to price portfolios: the
//! contract catalogue, exposure rates, underlying prices and the trade date.
//! Building one does no input or output, so tests can inject every value.

use std::collections::HashMap;

use anyhow::{Result, anyhow, bail};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::catalog::{Catalogue, LotTable, SpanSymbol};
use super::engine::{Margin, MarketInputs, Position, portfolio_margin};
use super::exposure::ElmRates;
use super::model::{OptionKind, SpanFile, date_period};

/// Where a piece of reference data came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    /// Downloaded from NSE just now.
    Nse,
    /// A copy downloaded from NSE earlier.
    Cache,
    /// The copy compiled into the app.
    Bundled,
    /// Standard values, because NSE's file was not available.
    Default,
    /// Closing prices from the stored bhavcopy.
    Bhavcopy,
    /// The SPAN file itself.
    Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub kind: SourceKind,
    pub detail: String,
}

impl Source {
    pub fn new(kind: SourceKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

/// What the frontend shows about the loaded file.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpanStatus {
    pub file_name: String,
    /// YYYY-MM-DD.
    pub business_date: String,
    /// YYYY-MM-DD.
    pub trade_date: String,
    /// `YYYY-MM-DD HH:MM`.
    pub created_at: Option<String>,
    pub is_settlement: bool,
    pub exchange: &'static str,
    /// Underlyings in the catalogue.
    pub underlyings: usize,
    /// Catalogue entries.
    pub contracts: usize,
    pub lot_sizes: Source,
    pub elm: Source,
    pub prices: Source,
    pub warnings: Vec<String>,
}

/// One row of the calculator, as the frontend sends it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpanLeg {
    pub exchange: String,
    /// FUT or OPT.
    pub product: String,
    /// Catalogue key, for example NIFTY26DEC.
    pub scrip: String,
    /// CE or PE for options.
    #[serde(default)]
    pub option_type: Option<String>,
    #[serde(default)]
    pub strike: Option<f64>,
    /// Units, always positive.
    pub qty: f64,
    /// buy or sell.
    pub trade: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpanResult {
    /// The newest leg on its own.
    pub last: Margin,
    /// The whole portfolio.
    pub total: Margin,
}

/// Reference data gathered for a SPAN file.
#[derive(Debug, Clone)]
pub struct References {
    pub lots: LotTable,
    pub lot_source: Source,
    pub elm: ElmRates,
    pub elm_source: Source,
    /// Underlying prices for short option exposure, by upper case symbol.
    pub prices: HashMap<String, f64>,
    pub price_source: Source,
    pub trade_date: NaiveDate,
    pub warnings: Vec<String>,
}

pub struct SpanBook {
    pub file: SpanFile,
    pub catalogue: Catalogue,
    pub elm: ElmRates,
    pub prices: HashMap<String, f64>,
    pub trade_date: NaiveDate,
    status: SpanStatus,
}

/// `26000`, `1342.5`.
pub fn format_strike(strike: f64) -> String {
    if strike.fract() == 0.0 && strike.abs() < 1e15 {
        format!("{}", strike as i64)
    } else {
        let text = format!("{strike:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn iso(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

impl SpanBook {
    pub fn new(file_name: impl Into<String>, file: SpanFile, refs: References) -> Result<Self> {
        let business = file
            .business_day()
            .ok_or_else(|| anyhow!("The SPAN file has no readable business date"))?;
        let catalogue = Catalogue::build(&file, &refs.lots);
        let mut warnings = Vec::new();
        if !file.clearing_org.eq_ignore_ascii_case("NSCCL") {
            let org = if file.clearing_org.is_empty() {
                "an unknown clearing house".to_string()
            } else {
                file.clearing_org.clone()
            };
            warnings.push(format!(
                "This SPAN file is from {org}, not NSE Clearing (NSCCL), so contracts and lot sizes may not match."
            ));
        }
        if catalogue.is_empty() {
            warnings.push(
                "No contract in this SPAN file is in NSE's lot size list, so there is nothing to choose from."
                    .to_string(),
            );
        }
        warnings.extend(refs.warnings);
        let status = SpanStatus {
            file_name: file_name.into(),
            business_date: iso(business),
            trade_date: iso(refs.trade_date),
            created_at: file.created_at(),
            is_settlement: file.is_settlement,
            exchange: "NFO",
            underlyings: catalogue.underlying_count(),
            contracts: catalogue.len(),
            lot_sizes: refs.lot_source,
            elm: refs.elm_source,
            prices: refs.price_source,
            warnings,
        };
        Ok(Self {
            file,
            catalogue,
            elm: refs.elm,
            prices: refs.prices,
            trade_date: refs.trade_date,
            status,
        })
    }

    pub fn status(&self) -> &SpanStatus {
        &self.status
    }

    pub fn symbols(&self) -> Vec<SpanSymbol> {
        self.catalogue.symbols()
    }

    pub fn market(&self) -> MarketInputs<'_> {
        MarketInputs {
            elm: &self.elm,
            prices: &self.prices,
            trade_date: date_period(self.trade_date),
        }
    }

    /// Strikes of a catalogue contract, ascending.
    pub fn strikes(&self, key: &str, option_type: &str) -> Result<Vec<f64>> {
        let kind = OptionKind::parse(option_type)
            .ok_or_else(|| anyhow!("Choose calls (CE) or puts (PE)"))?;
        let entry = self
            .catalogue
            .get(key)
            .ok_or_else(|| anyhow!("Unknown contract {key}"))?;
        let commodity = self
            .file
            .get(&entry.symbol.underlying)
            .ok_or_else(|| anyhow!("Unknown contract {key}"))?;
        Ok(commodity.strikes(entry.period, kind))
    }

    /// Matches a calculator row to its contract.
    pub fn resolve(&self, leg: &SpanLeg) -> Result<Position<'_>> {
        if !leg.exchange.trim().eq_ignore_ascii_case("NFO") {
            bail!("Only NFO contracts are in an NSE SPAN file");
        }
        if !leg.qty.is_finite() || leg.qty <= 0.0 {
            bail!("Please enter a valid quantity");
        }
        let sign = match leg.trade.trim().to_ascii_lowercase().as_str() {
            "buy" | "b" => 1.0,
            "sell" | "s" => -1.0,
            _ => bail!("Choose buy or sell"),
        };
        let entry = self
            .catalogue
            .get(&leg.scrip)
            .ok_or_else(|| anyhow!("Unknown contract {}", leg.scrip.trim()))?;
        let underlying = entry.symbol.underlying.as_str();
        let commodity = self
            .file
            .commodities
            .get(underlying)
            .ok_or_else(|| anyhow!("Unknown contract {}", leg.scrip.trim()))?;
        let contract = match leg.product.trim().to_ascii_uppercase().as_str() {
            "FUT" => commodity.find_future(entry.period).ok_or_else(|| {
                anyhow!("No contract {} FUT in the SPAN file", entry.symbol.label)
            })?,
            "OPT" => {
                let kind = leg
                    .option_type
                    .as_deref()
                    .and_then(OptionKind::parse)
                    .ok_or_else(|| anyhow!("Choose calls (CE) or puts (PE)"))?;
                let strike = leg
                    .strike
                    .filter(|s| s.is_finite() && *s > 0.0)
                    .ok_or_else(|| anyhow!("Please enter a valid strike price"))?;
                commodity
                    .find_option(entry.period, kind, strike)
                    .ok_or_else(|| {
                        anyhow!(
                            "No contract {} {} {} in the SPAN file",
                            entry.symbol.label,
                            format_strike(strike),
                            kind.suffix()
                        )
                    })?
            }
            other => bail!("Unknown product {other}: choose futures or options"),
        };
        Ok(Position {
            underlying,
            commodity,
            contract,
            qty: sign * leg.qty,
        })
    }

    /// Margins for the newest leg on its own and for the whole portfolio.
    pub fn calculate(&self, legs: &[SpanLeg]) -> Result<SpanResult> {
        let positions = legs
            .iter()
            .map(|leg| self.resolve(leg))
            .collect::<Result<Vec<_>>>()?;
        let market = self.market();
        let last = positions
            .last()
            .map(|p| portfolio_margin(std::slice::from_ref(p), &market))
            .unwrap_or_default();
        Ok(SpanResult {
            last,
            total: portfolio_margin(&positions, &market),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::span::parser::parse_xml;

    #[test]
    fn strike_text() {
        assert_eq!(format_strike(26010.0), "26010");
        assert_eq!(format_strike(1342.5), "1342.5");
        assert_eq!(format_strike(0.05), "0.05");
    }

    fn book() -> SpanBook {
        let file = parse_xml(crate::span::parser::tests::SAMPLE).unwrap();
        let lots = LotTable::parse(
            "UNDERLYING,SYMBOL,DEC-26,JAN-27\nDerivatives on Individual Securities,Symbol,DEC-26,JAN-27\nMAHINDRA,M&M,200,200\n",
        )
        .unwrap();
        let refs = References {
            elm: ElmRates::new(lots.indices()),
            lots,
            lot_source: Source::new(SourceKind::Bundled, "test"),
            elm_source: Source::new(SourceKind::Default, "test"),
            prices: HashMap::new(),
            price_source: Source::new(SourceKind::Span, "test"),
            trade_date: NaiveDate::from_ymd_opt(2026, 12, 8).unwrap(),
            warnings: vec!["note".into()],
        };
        SpanBook::new("nsccl.20261207.s.spn", file, refs).unwrap()
    }

    fn leg(
        product: &str,
        scrip: &str,
        option_type: Option<&str>,
        strike: Option<f64>,
        qty: f64,
        trade: &str,
    ) -> SpanLeg {
        SpanLeg {
            exchange: "NFO".into(),
            product: product.into(),
            scrip: scrip.into(),
            option_type: option_type.map(Into::into),
            strike,
            qty,
            trade: trade.into(),
        }
    }

    #[test]
    fn status_and_catalogue() {
        let book = book();
        let status = book.status();
        assert_eq!(status.business_date, "2026-12-07");
        assert_eq!(status.trade_date, "2026-12-08");
        assert_eq!(status.created_at.as_deref(), Some("2026-12-07 18:17"));
        assert_eq!(status.exchange, "NFO");
        assert_eq!(status.underlyings, 1);
        assert_eq!(status.contracts, 2);
        assert_eq!(status.warnings, ["note"]);
        let json = serde_json::to_value(status).unwrap();
        assert_eq!(json["lotSizes"]["kind"], "bundled");
        assert_eq!(json["isSettlement"], true);
        assert_eq!(book.strikes("M&M26DEC", "CE").unwrap(), vec![3000.0]);
        assert_eq!(book.strikes("M&M26DEC", "PE").unwrap(), vec![2950.5]);
        assert!(book.strikes("NOPE", "CE").is_err());
    }

    #[test]
    fn resolve_errors() {
        let book = book();
        let err = |l: SpanLeg| book.calculate(&[l]).unwrap_err().to_string();
        assert_eq!(
            err(leg(
                "OPT",
                "M&M26DEC",
                Some("CE"),
                Some(3010.0),
                200.0,
                "sell"
            )),
            "No contract M&M 29-DEC-2026 3010 CE in the SPAN file"
        );
        assert_eq!(
            err(leg("OPT", "M&M26DEC", Some("CE"), None, 200.0, "sell")),
            "Please enter a valid strike price"
        );
        assert_eq!(
            err(leg("FUT", "M&M26DEC", None, None, 0.0, "buy")),
            "Please enter a valid quantity"
        );
        assert_eq!(
            err(leg("FUT", "M&M26NOV", None, None, 200.0, "buy")),
            "Unknown contract M&M26NOV"
        );
        let mut bse = leg("FUT", "M&M26DEC", None, None, 200.0, "buy");
        bse.exchange = "BFO".into();
        assert!(err(bse).contains("NFO"));
    }

    #[test]
    fn calculates_last_and_total() {
        let book = book();
        let legs = [
            leg("FUT", "M&M26DEC", None, None, 10.0, "buy"),
            leg("OPT", "m&m26dec", Some("CE"), Some(3000.0), 10.0, "buy"),
        ];
        let result = book.calculate(&legs).unwrap();
        // A bought option alone needs no margin.
        assert_eq!(result.last, Margin::default());
        // Scan risk 10 * 16 + 10 * 1 = 170 is less than the call's value
        // 10 * 55.5 * 1.5 = 832.5, so SPAN is floored at zero.
        assert_eq!(result.total.span, 0.0);
        assert_eq!(result.total.netoptionvalue, 0.0);
        assert!(result.total.exposure > 0.0);
        assert!(book.calculate(&[]).unwrap().total == Margin::default());
    }
}
