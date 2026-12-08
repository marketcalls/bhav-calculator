//! Data model for the NSE Clearing SPAN risk parameter file (CME SPAN XML, fileFormat 4.00).
//!
//! Every contract in a SPAN file carries a precomputed 16 value risk array, so
//! margin evaluation never needs option pricing: it is arithmetic over those
//! arrays. These types are plain containers for what the parser reads; the
//! SPAN algorithm lives in [`super::engine`].

use std::collections::HashMap;

use chrono::{Datelike, NaiveDate};

/// Number of price and volatility scenarios in a risk array.
pub const SCENARIOS: usize = 16;

/// The 16 SPAN scan scenarios, in file order.
pub const SCENARIO_LABELS: [&str; SCENARIOS] = [
    "price unch / vol up",
    "price unch / vol down",
    "price +1/3 / vol up",
    "price +1/3 / vol down",
    "price -1/3 / vol up",
    "price -1/3 / vol down",
    "price +2/3 / vol up",
    "price +2/3 / vol down",
    "price -2/3 / vol up",
    "price -2/3 / vol down",
    "price +3/3 / vol up",
    "price +3/3 / vol down",
    "price -3/3 / vol up",
    "price -3/3 / vol down",
    "price +extreme (cover)",
    "price -extreme (cover)",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OptionKind {
    Call,
    Put,
}

impl OptionKind {
    /// Reads C, CE, CALL, P, PE or PUT, in any case.
    pub fn parse(code: &str) -> Option<Self> {
        match code.trim().to_ascii_uppercase().as_str() {
            "C" | "CE" | "CALL" => Some(Self::Call),
            "P" | "PE" | "PUT" => Some(Self::Put),
            _ => None,
        }
    }

    /// The trading suffix: CE or PE.
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Call => "CE",
            Self::Put => "PE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractKind {
    /// The underlying itself (phyPf).
    Physical,
    Future,
    Option(OptionKind),
}

/// One tradable contract with its risk array.
#[derive(Debug, Clone)]
pub struct Contract {
    pub kind: ContractKind,
    /// SPAN portfolio id (pfId) of the portfolio holding the contract.
    pub pf_id: i64,
    /// Contract id (cId) within the portfolio.
    pub contract_id: i64,
    /// Period end as YYYYMMDD, 0 when the file gives none (physicals).
    pub expiry: u32,
    /// Strike price, options only.
    pub strike: f64,
    pub price: f64,
    pub delta: f64,
    pub volatility: f64,
    /// Contract value factor (1 for NSE equity derivatives).
    pub cvf: f64,
    /// Loss of one long unit in each scenario. A positive value is a loss.
    pub risk: [f64; SCENARIOS],
    pub composite_delta: f64,
}

impl Contract {
    pub fn option_kind(&self) -> Option<OptionKind> {
        match self.kind {
            ContractKind::Option(kind) => Some(kind),
            _ => None,
        }
    }

    pub fn is_option(&self) -> bool {
        self.option_kind().is_some()
    }

    pub fn is_future(&self) -> bool {
        self.kind == ContractKind::Future
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpreadLeg {
    pub cc: String,
    /// Period end the leg refers to, YYYYMMDD (0 when unreadable).
    pub expiry: u32,
    /// A or B.
    pub side: String,
    pub ratio: f64,
}

/// An intra-commodity (calendar) spread definition.
#[derive(Debug, Clone, PartialEq)]
pub struct CalendarSpread {
    /// Evaluation order (the `spread` number).
    pub priority: i64,
    /// F flat, P per month, W weighted price.
    pub charge_method: String,
    /// Charge per matched spread (per unit of composite delta).
    pub rate: f64,
    pub legs: Vec<SpreadLeg>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct OptionKey {
    expiry: u32,
    kind: OptionKind,
    strike_paise: i64,
}

/// The unit of SPAN margining: the futures and options on one underlying.
#[derive(Debug, Clone)]
pub struct Commodity {
    pub code: String,
    pub name: String,
    pub currency: String,
    pub som_method: String,
    /// Short option minimum charge per short option unit (zero in NSE files).
    pub som_rate: f64,
    pub spot_method: String,
    pub risk_exponent: f64,
    /// Price of the underlying (the first physical's price).
    pub underlying_price: f64,
    pub futures: Vec<Contract>,
    pub options: Vec<Contract>,
    pub physicals: Vec<Contract>,
    /// Calendar spreads in priority order.
    pub spreads: Vec<CalendarSpread>,
    option_index: HashMap<OptionKey, usize>,
}

impl Commodity {
    pub fn new(code: impl Into<String>) -> Self {
        let code = code.into();
        Self {
            name: code.clone(),
            code,
            currency: "INR".into(),
            som_method: "GROSS".into(),
            som_rate: 0.0,
            spot_method: "NORMAL".into(),
            risk_exponent: 0.0,
            underlying_price: 0.0,
            futures: Vec::new(),
            options: Vec::new(),
            physicals: Vec::new(),
            spreads: Vec::new(),
            option_index: HashMap::new(),
        }
    }

    /// Indexes the options by expiry, type and strike. The first option wins
    /// when the file lists one twice, as a linear search would.
    pub fn index_options(&mut self) {
        let mut index = HashMap::with_capacity(self.options.len());
        for (i, option) in self.options.iter().enumerate() {
            if let Some(kind) = option.option_kind() {
                index
                    .entry(OptionKey {
                        expiry: option.expiry,
                        kind,
                        strike_paise: strike_paise(option.strike),
                    })
                    .or_insert(i);
            }
        }
        self.option_index = index;
    }

    pub fn find_future(&self, expiry: u32) -> Option<&Contract> {
        self.futures.iter().find(|f| f.expiry == expiry)
    }

    pub fn find_option(&self, expiry: u32, kind: OptionKind, strike: f64) -> Option<&Contract> {
        let key = OptionKey {
            expiry,
            kind,
            strike_paise: strike_paise(strike),
        };
        self.option_index.get(&key).map(|&i| &self.options[i])
    }

    /// Strikes listed for one expiry and option type, ascending, without repeats.
    pub fn strikes(&self, expiry: u32, kind: OptionKind) -> Vec<f64> {
        let mut paise: Vec<i64> = self
            .options
            .iter()
            .filter(|o| o.expiry == expiry && o.option_kind() == Some(kind))
            .map(|o| strike_paise(o.strike))
            .collect();
        paise.sort_unstable();
        paise.dedup();
        paise.into_iter().map(|p| p as f64 / 100.0).collect()
    }

    /// Every futures and options expiry, ascending.
    pub fn expiries(&self) -> Vec<u32> {
        let mut all: Vec<u32> = self
            .futures
            .iter()
            .chain(&self.options)
            .map(|c| c.expiry)
            .filter(|&e| e != 0)
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }
}

/// A parsed SPAN file.
#[derive(Debug, Clone, Default)]
pub struct SpanFile {
    pub file_format: String,
    /// Creation time as written, for example 202612071817.
    pub created: String,
    /// Business date as written, YYYYMMDD.
    pub business_date: String,
    /// True for an end of day settlement file, false for an intraday file.
    pub is_settlement: bool,
    /// Clearing organisation, NSCCL for NSE Clearing.
    pub clearing_org: String,
    /// Combined commodities by upper case code.
    pub commodities: HashMap<String, Commodity>,
}

impl SpanFile {
    pub fn get(&self, symbol: &str) -> Option<&Commodity> {
        self.commodities.get(&symbol.trim().to_uppercase())
    }

    pub fn business_day(&self) -> Option<NaiveDate> {
        NaiveDate::parse_from_str(self.business_date.trim(), "%Y%m%d").ok()
    }

    /// The creation time as `YYYY-MM-DD HH:MM`, when readable.
    pub fn created_at(&self) -> Option<String> {
        chrono::NaiveDateTime::parse_from_str(self.created.trim(), "%Y%m%d%H%M")
            .ok()
            .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
    }

    pub fn option_count(&self) -> usize {
        self.commodities.values().map(|c| c.options.len()).sum()
    }

    pub fn future_count(&self) -> usize {
        self.commodities.values().map(|c| c.futures.len()).sum()
    }

    pub fn spread_count(&self) -> usize {
        self.commodities.values().map(|c| c.spreads.len()).sum()
    }
}

/// A strike in paise, the key options are stored under.
pub fn strike_paise(strike: f64) -> i64 {
    (strike * 100.0).round() as i64
}

/// Reads an 8 digit YYYYMMDD period code.
pub fn parse_period(text: &str) -> Option<u32> {
    let text = text.trim();
    if text.len() == 8 && text.bytes().all(|b| b.is_ascii_digit()) {
        text.parse().ok()
    } else {
        None
    }
}

/// The calendar date of a YYYYMMDD period code.
pub fn period_date(period: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt((period / 10_000) as i32, period / 100 % 100, period % 100)
}

/// The YYYYMMDD period code of a date.
pub fn date_period(date: NaiveDate) -> u32 {
    date.year() as u32 * 10_000 + date.month() * 100 + date.day()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn option_kind_codes() {
        assert_eq!(OptionKind::parse("ce"), Some(OptionKind::Call));
        assert_eq!(OptionKind::parse(" P "), Some(OptionKind::Put));
        assert_eq!(OptionKind::parse("PUT"), Some(OptionKind::Put));
        assert_eq!(OptionKind::parse("X"), None);
        assert_eq!(OptionKind::Put.suffix(), "PE");
    }

    #[test]
    fn periods_and_dates() {
        assert_eq!(parse_period("20261229"), Some(20261229));
        assert_eq!(parse_period("2026122"), None);
        assert_eq!(parse_period("2026-12-29"), None);
        let date = period_date(20261229).unwrap();
        assert_eq!(date, NaiveDate::from_ymd_opt(2026, 12, 29).unwrap());
        assert_eq!(date_period(date), 20261229);
        assert_eq!(period_date(0), None);
    }

    #[test]
    fn strike_keys_survive_float_noise() {
        assert_eq!(strike_paise(26000.0), 2_600_000);
        assert_eq!(strike_paise(1342.5), 134_250);
        assert_eq!(strike_paise(0.1 + 0.2), 30);
    }
}
