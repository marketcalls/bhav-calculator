//! Exposure margin (extreme loss margin, ELM): the part of NSE's initial
//! margin that is not in the SPAN file.
//!
//! - Index derivatives: 2% of the contract value.
//! - Stock derivatives: the rate in NSE's daily ael file (`Total applicable
//!   ELM%`, which includes any additional ELM). Row type OTH is the normal rate,
//!   OTM applies to short stock options more than 30% out of the money.
//! - Futures of one underlying: the quantity bought against the quantity sold
//!   (a calendar spread) pays a third of the rate on the farthest expiry held;
//!   the rest pays the full rate, taken from the farthest expiries first.
//! - Short options pay the rate on the underlying's price, plus another 2% for
//!   index options that expire on the trade date. Bought options pay nothing.

use std::collections::{HashMap, HashSet};

use anyhow::{Result, bail};

use super::engine::{MarketInputs, Position};
use super::model::OptionKind;

pub const INDEX_RATE: f64 = 0.02;
/// Extra rate for short index options on their expiry day.
pub const EXPIRY_DAY_EXTRA: f64 = 0.02;
pub const DEFAULT_STOCK_RATE: f64 = 0.035;
pub const DEFAULT_STOCK_OTM_RATE: f64 = 0.0525;
/// How far out of the money a short stock option must be for the OTM rate.
pub const OTM_THRESHOLD: f64 = 0.30;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StockElm {
    /// Normal rate (row type OTH), as a fraction.
    pub normal: f64,
    /// Rate for far out of the money short options (row type OTM), as a fraction.
    pub otm: f64,
}

pub const DEFAULT_STOCK_ELM: StockElm = StockElm {
    normal: DEFAULT_STOCK_RATE,
    otm: DEFAULT_STOCK_OTM_RATE,
};

/// Exposure margin rates by underlying.
#[derive(Debug, Clone, Default)]
pub struct ElmRates {
    stocks: HashMap<String, StockElm>,
    indices: HashSet<String>,
}

impl ElmRates {
    /// Default rates only: 2% for the given indices, 3.5% (5.25% far out of
    /// the money) for every stock.
    pub fn new<S: AsRef<str>>(indices: impl IntoIterator<Item = S>) -> Self {
        Self {
            stocks: HashMap::new(),
            indices: indices
                .into_iter()
                .map(|s| s.as_ref().trim().to_uppercase())
                .collect(),
        }
    }

    /// Reads NSE's ael file (`ael_DDMMYYYY.csv`).
    pub fn parse_ael<S: AsRef<str>>(
        text: &str,
        indices: impl IntoIterator<Item = S>,
    ) -> Result<Self> {
        let mut rates = Self::new(indices);
        let mut reader = csv::ReaderBuilder::new()
            .flexible(true)
            .trim(csv::Trim::All)
            .from_reader(text.as_bytes());
        let headers = reader.headers()?.clone();
        let column = |name: &str| {
            headers
                .iter()
                .position(|h| h.trim().eq_ignore_ascii_case(name))
        };
        let (Some(symbol), Some(kind), Some(total)) = (
            column("Symbol"),
            column("Instrument Type"),
            column("Total applicable ELM%"),
        ) else {
            bail!("The ELM file from NSE is not in the expected format");
        };
        let mut normal: HashMap<String, f64> = HashMap::new();
        let mut otm: HashMap<String, f64> = HashMap::new();
        for record in reader.records() {
            let Ok(record) = record else { continue };
            let (Some(sym), Some(kind), Some(rate)) =
                (record.get(symbol), record.get(kind), record.get(total))
            else {
                continue;
            };
            let Ok(rate) = rate.parse::<f64>() else {
                continue;
            };
            let sym = sym.to_uppercase();
            match kind.to_uppercase().as_str() {
                "OTH" => normal.insert(sym, rate / 100.0),
                "OTM" => otm.insert(sym, rate / 100.0),
                _ => None,
            };
        }
        if normal.is_empty() {
            bail!("The ELM file from NSE lists no rates");
        }
        for (sym, rate) in &normal {
            let far = otm.get(sym).copied().unwrap_or(*rate);
            rates.stocks.insert(
                sym.clone(),
                StockElm {
                    normal: *rate,
                    otm: far,
                },
            );
        }
        Ok(rates)
    }

    /// Marks the index underlyings, which pay the index rate.
    pub fn with_indices<S: AsRef<str>>(mut self, indices: impl IntoIterator<Item = S>) -> Self {
        self.indices = indices
            .into_iter()
            .map(|s| s.as_ref().trim().to_uppercase())
            .collect();
        self
    }

    /// Sets one stock's rates (fractions).
    pub fn set_stock(&mut self, symbol: &str, rates: StockElm) {
        self.stocks.insert(symbol.trim().to_uppercase(), rates);
    }

    /// Number of stocks with a rate from NSE.
    pub fn stock_count(&self) -> usize {
        self.stocks.len()
    }

    pub fn is_index(&self, symbol: &str) -> bool {
        self.indices.contains(symbol)
    }

    pub fn stock(&self, symbol: &str) -> StockElm {
        self.stocks
            .get(symbol)
            .copied()
            .unwrap_or(DEFAULT_STOCK_ELM)
    }

    /// Rate for the futures of an underlying.
    pub fn futures_rate(&self, symbol: &str) -> f64 {
        if self.is_index(symbol) {
            INDEX_RATE
        } else {
            self.stock(symbol).normal
        }
    }

    /// Rate for a short option, charged on the underlying price `spot`.
    pub fn short_option_rate(
        &self,
        symbol: &str,
        kind: OptionKind,
        strike: f64,
        spot: f64,
        expires_on_trade_date: bool,
    ) -> f64 {
        if self.is_index(symbol) {
            let extra = if expires_on_trade_date {
                EXPIRY_DAY_EXTRA
            } else {
                0.0
            };
            return INDEX_RATE + extra;
        }
        let far_out = match kind {
            OptionKind::Call => (strike - spot) / spot > OTM_THRESHOLD,
            OptionKind::Put => (spot - strike) / spot > OTM_THRESHOLD,
        };
        let rates = self.stock(symbol);
        if far_out { rates.otm } else { rates.normal }
    }
}

/// The underlying price used for a short option's exposure.
pub fn underlying_price(position: &Position, market: &MarketInputs) -> f64 {
    market
        .prices
        .get(position.underlying)
        .copied()
        .filter(|p| *p != 0.0)
        .unwrap_or(position.commodity.underlying_price)
}

/// A futures position for the exposure rules: (expiry, signed qty, price).
type FutureLeg = (u32, f64, f64);

/// Exposure margin of a set of positions.
pub fn exposure_margin(positions: &[Position], market: &MarketInputs) -> f64 {
    let mut total = 0.0;
    // Futures by underlying, in order of first appearance.
    let mut futures: Vec<(&str, Vec<FutureLeg>)> = Vec::new();
    for p in positions {
        if p.contract.is_future() {
            let entry = (p.contract.expiry, p.qty, p.contract.price);
            match futures.iter_mut().find(|(u, _)| *u == p.underlying) {
                Some((_, list)) => list.push(entry),
                None => futures.push((p.underlying, vec![entry])),
            }
        } else if let Some(kind) = p.contract.option_kind()
            && p.qty < 0.0
        {
            let spot = underlying_price(p, market);
            let rate = market.elm.short_option_rate(
                p.underlying,
                kind,
                p.contract.strike,
                spot,
                p.contract.expiry == market.trade_date,
            );
            total += rate * spot * -p.qty;
        }
    }
    for (symbol, futs) in futures {
        let rate = market.elm.futures_rate(symbol);
        let long: f64 = futs.iter().map(|f| f.1).filter(|q| *q > 0.0).sum();
        let short: f64 = -futs.iter().map(|f| f.1).filter(|q| *q < 0.0).sum::<f64>();
        let spread = if short < long { short } else { long };
        let farthest = futs
            .iter()
            .copied()
            .reduce(|a, b| if tuple_gt(b, a) { b } else { a })
            .map_or(0.0, |f| f.2);
        total += rate * spread * farthest / 3.0;

        let net = long - short;
        let mut side: Vec<FutureLeg> = futs
            .iter()
            .filter(|f| (f.1 > 0.0) == (net > 0.0) && f.1 != 0.0)
            .map(|f| (f.0, f.1.abs(), f.2))
            .collect();
        // Farthest expiry first.
        side.sort_by(|a, b| {
            if tuple_gt(*a, *b) {
                std::cmp::Ordering::Less
            } else if tuple_gt(*b, *a) {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });
        let mut left = net.abs();
        for (_, qty, price) in side {
            let take = if left < qty { left } else { qty };
            total += rate * take * price;
            left -= take;
        }
    }
    total
}

/// Tuple order as Python compares (expiry, qty, price).
fn tuple_gt(a: FutureLeg, b: FutureLeg) -> bool {
    if a.0 != b.0 {
        return a.0 > b.0;
    }
    if a.1 != b.1 {
        return a.1 > b.1;
    }
    a.2 > b.2
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::span::engine::Position;
    use crate::span::model::{Commodity, Contract, ContractKind};

    const AEL: &str = "Sr No.,Symbol,Instrument Type,Normal ELM Margin%,Additional ELM% for Trade Date 07-Dec-2026,Total applicable ELM%
1,ADANIENSOL,OTH,3.5,15,18.5
2,ADANIENSOL,OTM,5.25,15,20.25
3,RELIANCE,OTH,3.5,0,3.5
4,RELIANCE,OTM,5.25,0,5.25
";

    fn contract(kind: ContractKind, expiry: u32, strike: f64, price: f64) -> Contract {
        Contract {
            kind,
            pf_id: 0,
            contract_id: 0,
            expiry,
            strike,
            price,
            delta: 0.0,
            volatility: 0.0,
            cvf: 1.0,
            risk: [0.0; 16],
            composite_delta: 1.0,
        }
    }

    #[test]
    fn reads_the_ael_file() {
        let rates = ElmRates::parse_ael(AEL, ["NIFTY"]).unwrap();
        assert_eq!(rates.stock_count(), 2);
        assert_eq!(rates.futures_rate("ADANIENSOL"), 0.185);
        assert_eq!(rates.stock("ADANIENSOL").otm, 0.2025);
        assert_eq!(rates.futures_rate("NIFTY"), INDEX_RATE);
        assert_eq!(rates.futures_rate("UNLISTED"), DEFAULT_STOCK_RATE);
        assert!(ElmRates::parse_ael("a,b\n1,2\n", ["NIFTY"]).is_err());
        assert!(
            ElmRates::parse_ael("Symbol,Instrument Type,Total applicable ELM%\n", ["X"]).is_err()
        );
    }

    #[test]
    fn short_option_rates() {
        let rates = ElmRates::parse_ael(AEL, ["NIFTY"]).unwrap();
        let call = OptionKind::Call;
        let put = OptionKind::Put;
        assert_eq!(
            rates.short_option_rate("NIFTY", call, 30000.0, 24000.0, false),
            0.02
        );
        assert_eq!(
            rates.short_option_rate("NIFTY", call, 30000.0, 24000.0, true),
            0.04
        );
        // 1740 is 29.95% above 1339, 1760 is 31.4% above.
        assert_eq!(
            rates.short_option_rate("RELIANCE", call, 1740.0, 1339.0, false),
            0.035
        );
        assert_eq!(
            rates.short_option_rate("RELIANCE", call, 1760.0, 1339.0, true),
            0.0525
        );
        assert_eq!(
            rates.short_option_rate("RELIANCE", put, 920.0, 1339.0, false),
            0.0525
        );
        assert_eq!(
            rates.short_option_rate("RELIANCE", put, 940.0, 1339.0, false),
            0.035
        );
    }

    #[test]
    fn futures_spread_pays_a_third_on_the_farthest_expiry() {
        let commodity = Commodity::new("NIFTY");
        let dec = contract(ContractKind::Future, 20261229, 0.0, 100.0);
        let jan = contract(ContractKind::Future, 20270125, 0.0, 110.0);
        let feb = contract(ContractKind::Future, 20270223, 0.0, 120.0);
        let rates = ElmRates::new(["NIFTY"]);
        let prices = HashMap::new();
        let market = MarketInputs {
            elm: &rates,
            prices: &prices,
            trade_date: 20261208,
        };
        let pos = |contract, qty| Position {
            underlying: "NIFTY",
            commodity: &commodity,
            contract,
            qty,
        };
        let (dec, jan, feb) = (&dec, &jan, &feb);

        // Plain long: full rate on its own price.
        let got = exposure_margin(&[pos(dec, 10.0)], &market);
        assert!((got - 0.02 * 10.0 * 100.0).abs() < 1e-9);

        // Buy 20 Dec, sell 10 Jan: 10 spread at a third of the Jan (farthest)
        // price, 10 net long on Dec at the full rate.
        let got = exposure_margin(&[pos(dec, 20.0), pos(jan, -10.0)], &market);
        let want = 0.02 * 10.0 * 110.0 / 3.0 + 0.02 * 10.0 * 100.0;
        assert!((got - want).abs() < 1e-9, "{got} {want}");

        // Sell 20 Dec, buy 10 Jan, buy 30 Feb: 20 spread on Feb's price; net
        // long 20 comes from Feb first.
        let got = exposure_margin(&[pos(dec, -20.0), pos(jan, 10.0), pos(feb, 30.0)], &market);
        let want = 0.02 * 20.0 * 120.0 / 3.0 + 0.02 * 20.0 * 120.0;
        assert!((got - want).abs() < 1e-9, "{got} {want}");

        // Net long larger than the farthest leg spills to the next expiry.
        let got = exposure_margin(&[pos(dec, -10.0), pos(jan, 30.0), pos(feb, 20.0)], &market);
        let want = 0.02 * 10.0 * 120.0 / 3.0 + 0.02 * 20.0 * 120.0 + 0.02 * 20.0 * 110.0;
        assert!((got - want).abs() < 1e-9, "{got} {want}");
    }
}
