//! SPAN margin calculator for NSE F&O.
//!
//! The user uploads NSE Clearing's daily SPAN risk parameter file; the backend
//! parses it ([`parser`]), lists the contracts the way Zerodha's calculator does
//! ([`catalog`]), and prices portfolios with the SPAN algorithm and NSE's
//! exposure margin rules ([`engine`], [`exposure`]). [`book`] ties a parsed
//! file to its reference data; [`refdata`] fetches and caches that data.

pub mod book;
pub mod catalog;
pub(crate) mod commands;
pub mod engine;
pub mod exposure;
pub mod model;
pub mod parser;
pub mod refdata;

pub use book::{References, Source, SourceKind, SpanBook, SpanLeg, SpanResult, SpanStatus};
pub use catalog::{Catalogue, LotTable, SpanSymbol};
pub use engine::{Margin, MarketInputs, Position, commodity_risk, portfolio_margin};
pub use exposure::ElmRates;
pub use model::SpanFile;
pub use parser::{parse_span_bytes, read_span_path};
