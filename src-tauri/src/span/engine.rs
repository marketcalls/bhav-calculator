//! The SPAN margin engine.
//!
//! [`commodity_risk`] is a port of marginism's `algorithm.py`: scan risk,
//! calendar spread charge, short option minimum and net option value of one
//! combined commodity. [`portfolio_margin`] combines those the way Zerodha's
//! SPAN calculator does (checked against 51 live answers):
//!
//! 1. Per underlying, positions expiring on the trade date and all others are
//!    margined as two separate sub-portfolios.
//! 2. Each sub-portfolio's risk is `max(round_half_up(scan) + cal, som)`, with
//!    the scan risk summed in leg order and rounded half up as a float ([`round_scan`]).
//! 3. An underlying holding only bought options has its risk capped at its
//!    net option value.
//! 4. SPAN is the sum of `risk - nov` over the underlyings, floored at zero, so
//!    a long option's value can lower the margin of another underlying.
//!
//! The engine is pure: positions arrive already matched to contracts, and the
//! exposure rates, underlying prices and trade date are inputs.

use std::collections::HashMap;

use serde::Serialize;

use super::exposure::{ElmRates, exposure_margin};
use super::model::{CalendarSpread, Commodity, Contract, SCENARIOS};

/// One open position matched to a contract.
#[derive(Debug, Clone, Copy)]
pub struct Position<'a> {
    /// Upper case code of the combined commodity (the underlying).
    pub underlying: &'a str,
    pub commodity: &'a Commodity,
    pub contract: &'a Contract,
    /// Signed quantity in units: positive bought, negative sold.
    pub qty: f64,
}

impl Position<'_> {
    pub fn is_bought_option(&self) -> bool {
        self.contract.is_option() && self.qty > 0.0
    }
}

/// The raw SPAN figures of one combined commodity, as marginism reports them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CommodityRisk {
    /// Largest loss over the 16 scenarios, at least zero.
    pub scan: f64,
    /// Index of the worst scenario.
    pub worst_scenario: usize,
    pub losses: [f64; SCENARIOS],
    /// Calendar spread charge.
    pub cal: f64,
    /// Short option minimum.
    pub som: f64,
    /// Net option value: sum of qty * price * cvf, positive when net long.
    pub nov: f64,
}

/// What the calculator shows for a set of positions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Margin {
    pub span: f64,
    pub exposure: f64,
    /// Premium receivable.
    pub netoptionvalue: f64,
    /// Spread benefit, always 0 as on Zerodha.
    pub spread: f64,
    pub total: f64,
}

/// Market inputs of the margin calculation.
#[derive(Debug, Clone, Copy)]
pub struct MarketInputs<'a> {
    pub elm: &'a ElmRates,
    /// Underlying price used for short option exposure, by upper case symbol.
    /// Symbols missing here use the SPAN file's underlying price.
    pub prices: &'a HashMap<String, f64>,
    /// The trade date as YYYYMMDD.
    pub trade_date: u32,
}

/// Largest portfolio loss over the 16 scenarios: (scan risk, worst index, losses).
pub fn scan_risk(positions: &[(&Contract, f64)]) -> (f64, usize, [f64; SCENARIOS]) {
    let mut losses = [0.0; SCENARIOS];
    for (contract, qty) in positions {
        for (loss, value) in losses.iter_mut().zip(&contract.risk) {
            *loss += qty * value;
        }
    }
    let mut worst = 0;
    for j in 1..SCENARIOS {
        if losses[j] > losses[worst] {
            worst = j;
        }
    }
    (losses[worst].max(0.0), worst, losses)
}

/// Composite delta weighted net position per expiry.
pub fn net_delta_by_expiry(positions: &[(&Contract, f64)]) -> HashMap<u32, f64> {
    let mut deltas = HashMap::new();
    for (contract, qty) in positions {
        *deltas.entry(contract.expiry).or_insert(0.0) += qty * contract.composite_delta;
    }
    deltas
}

/// Intra-commodity (calendar) spread charge.
///
/// Spreads are taken in priority order. A spread between expiries A and B
/// forms only when their net deltas have opposite signs. The number of spreads
/// is the smaller ratio-adjusted leg delta, charged at the spread's rate, and
/// the matched delta is used up so later spreads see the remainder.
pub fn calendar_spread_charge(spreads: &[CalendarSpread], net_delta: &HashMap<u32, f64>) -> f64 {
    let mut remaining = net_delta.clone();
    let mut total = 0.0;
    for spread in spreads {
        // W (weighted price) is not used in NSE files.
        if spread.charge_method != "F" && spread.charge_method != "P" {
            continue;
        }
        if spread.legs.len() < 2 {
            continue;
        }
        let leg_a = spread
            .legs
            .iter()
            .find(|l| l.side == "A")
            .unwrap_or(&spread.legs[0]);
        let leg_b = spread
            .legs
            .iter()
            .find(|l| l.side == "B")
            .unwrap_or(&spread.legs[1]);
        let da = remaining.get(&leg_a.expiry).copied().unwrap_or(0.0);
        let db = remaining.get(&leg_b.expiry).copied().unwrap_or(0.0);
        if da == 0.0 || db == 0.0 {
            continue;
        }
        if (da > 0.0) == (db > 0.0) {
            continue;
        }
        let ratio_a = if leg_a.ratio != 0.0 { leg_a.ratio } else { 1.0 };
        let ratio_b = if leg_b.ratio != 0.0 { leg_b.ratio } else { 1.0 };
        let na = da.abs() / ratio_a;
        let nb = db.abs() / ratio_b;
        let n = if nb < na { nb } else { na };
        if n <= 0.0 {
            continue;
        }
        total += n * spread.rate;
        let sign_a = if da > 0.0 { 1.0 } else { -1.0 };
        let sign_b = if db > 0.0 { 1.0 } else { -1.0 };
        remaining.insert(leg_a.expiry, da - sign_a * n * ratio_a);
        remaining.insert(leg_b.expiry, db - sign_b * n * ratio_b);
    }
    total
}

/// Short option minimum: the rate times the short option units (zero in NSE files).
pub fn short_option_minimum(commodity: &Commodity, positions: &[(&Contract, f64)]) -> f64 {
    if commodity.som_rate <= 0.0 {
        return 0.0;
    }
    let short_units: f64 = positions
        .iter()
        .filter(|(c, q)| c.is_option() && *q < 0.0)
        .map(|(_, q)| q.abs())
        .sum();
    commodity.som_rate * short_units
}

/// Market value of the option positions, positive when net long.
pub fn net_option_value(positions: &[(&Contract, f64)]) -> f64 {
    let mut nov = 0.0;
    for (contract, qty) in positions {
        if contract.is_option() {
            nov += qty * contract.price * contract.cvf;
        }
    }
    nov
}

/// Runs the SPAN algorithm for one combined commodity, as marginism's `compute_commodity`.
pub fn commodity_risk(commodity: &Commodity, positions: &[(&Contract, f64)]) -> CommodityRisk {
    let (scan, worst_scenario, losses) = scan_risk(positions);
    let net_delta = net_delta_by_expiry(positions);
    CommodityRisk {
        scan,
        worst_scenario,
        losses,
        cal: calendar_spread_charge(&commodity.spreads, &net_delta),
        som: short_option_minimum(commodity, positions),
        nov: net_option_value(positions),
    }
}

/// The scan risk rounded half up to whole rupees, as Zerodha charges it.
///
/// Zerodha rounds the floating point sum as it stands, so a loss that is an
/// exact x.50 in paise can come out a hair under the tie and round down:
/// 750 x 162.45 sums to 121837.49999999999 and Zerodha charges 121837. The
/// sum runs over the legs in the order they were added, as Zerodha's does, so
/// the same legs in another order can differ by one rupee (checked live: the
/// golden cases gail_012 and gail_120).
pub fn round_scan(scan: f64) -> f64 {
    round_half_up(scan)
}

/// Rounds half up to whole rupees: 121563.5 becomes 121564.
pub fn round_half_up(value: f64) -> f64 {
    // f64::round takes halves away from zero, which is up for positive values.
    let rounded = value.round();
    if value < 0.0 && rounded - value == -0.5 {
        rounded + 1.0
    } else {
        rounded
    }
}

/// Turns -0.0 into 0.0 so it never reaches the screen.
fn clean(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}

/// Positions grouped by underlying, in order of first appearance.
fn by_underlying<'p, 'a>(positions: &'p [Position<'a>]) -> Vec<Vec<&'p Position<'a>>> {
    let mut order: Vec<&str> = Vec::new();
    let mut groups: Vec<Vec<&Position>> = Vec::new();
    for position in positions {
        match order.iter().position(|u| *u == position.underlying) {
            Some(i) => groups[i].push(position),
            None => {
                order.push(position.underlying);
                groups.push(vec![position]);
            }
        }
    }
    groups
}

/// The margin Zerodha's SPAN calculator shows for a set of positions.
pub fn portfolio_margin(positions: &[Position], market: &MarketInputs) -> Margin {
    if positions.is_empty() || positions.iter().all(Position::is_bought_option) {
        return Margin::default();
    }
    let mut span_sum = 0.0;
    let mut premium = 0.0;
    for group in by_underlying(positions) {
        let commodity = group[0].commodity;
        let (today, later): (Vec<_>, Vec<_>) = group
            .iter()
            .map(|p| (p.contract, p.qty))
            .partition(|(c, _)| c.expiry == market.trade_date);
        let mut risk = 0.0;
        let mut nov = 0.0;
        for part in [today, later] {
            if part.is_empty() {
                continue;
            }
            let r = commodity_risk(commodity, &part);
            risk += (round_scan(r.scan) + r.cal).max(r.som);
            nov += r.nov;
        }
        if group.iter().all(|p| p.is_bought_option()) {
            risk = risk.min(nov);
            span_sum += risk - nov;
            premium += risk - nov;
        } else {
            span_sum += risk - nov;
            premium += -nov;
        }
    }
    let span = clean(span_sum.max(0.0));
    let exposure = clean(exposure_margin(positions, market));
    Margin {
        span,
        exposure,
        netoptionvalue: clean(premium.max(0.0)),
        spread: 0.0,
        total: span + exposure,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::span::model::{ContractKind, OptionKind, SpreadLeg};

    fn contract(kind: ContractKind, expiry: u32, risk: f64, delta: f64, price: f64) -> Contract {
        Contract {
            kind,
            pf_id: 0,
            contract_id: 0,
            expiry,
            strike: 100.0,
            price,
            delta,
            volatility: 0.0,
            cvf: 1.0,
            risk: [risk; SCENARIOS],
            composite_delta: delta,
        }
    }

    fn spread(priority: i64, a: u32, b: u32, rate: f64) -> CalendarSpread {
        let leg = |expiry, side: &str| SpreadLeg {
            cc: "X".into(),
            expiry,
            side: side.into(),
            ratio: 1.0,
        };
        CalendarSpread {
            priority,
            charge_method: "F".into(),
            rate,
            legs: vec![leg(a, "A"), leg(b, "B")],
        }
    }

    #[test]
    fn rounding_is_half_up() {
        assert_eq!(round_half_up(121563.5), 121564.0);
        assert_eq!(round_half_up(121563.49999), 121563.0);
        assert_eq!(round_half_up(0.49999999999999994), 0.0);
        assert_eq!(round_half_up(-2.5), -2.0);
        assert_eq!(round_half_up(-2.6), -3.0);
    }

    #[test]
    fn scan_ties_round_the_float_sum_in_leg_order() {
        assert_eq!(round_scan(121837.49), 121837.0);
        assert_eq!(round_scan(121837.5), 121838.0);
        assert_eq!(round_scan(0.0), 0.0);

        let commodity = Commodity::new("SBIN");
        let elm = ElmRates::new(["NIFTY"]);
        let prices = HashMap::new();
        let market = market(&elm, &prices);
        let pos = |contract, qty| Position {
            underlying: "SBIN",
            commodity: &commodity,
            contract,
            qty,
        };
        // 162.45 is not exact in binary: 750 units sum to just under the
        // tie, and Zerodha charges 121837 (golden case sbin_tie).
        let one = contract(ContractKind::Future, 20270125, 162.45, 1.0, 0.0);
        let (scan, _, _) = scan_risk(&[(&one, 750.0)]);
        assert!(scan < 121837.5, "{scan}");
        let margin = portfolio_margin(&[pos(&one, 750.0)], &market);
        assert_eq!(margin.span, 121837.0);

        // 10 x 74.07 - 7 x 125.75 + 5 x 161.41 = 667.50 exactly. Each order
        // is charged its own float sum rounded half up, as Zerodha does.
        let a = contract(ContractKind::Future, 20261229, 74.07, 1.0, 0.0);
        let b = contract(ContractKind::Future, 20270125, -125.75, 1.0, 0.0);
        let c = contract(ContractKind::Future, 20270223, 161.41, 1.0, 0.0);
        let (pa, pb, pc) = (pos(&a, 10.0), pos(&b, 7.0), pos(&c, 5.0));
        let orders = [
            [pa, pb, pc],
            [pa, pc, pb],
            [pb, pa, pc],
            [pb, pc, pa],
            [pc, pa, pb],
            [pc, pb, pa],
        ];
        let mut spans = HashSet::new();
        for legs in &orders {
            let pairs: Vec<_> = legs.iter().map(|p| (p.contract, p.qty)).collect();
            let scan = scan_risk(&pairs).0;
            let span = portfolio_margin(legs, &market).span;
            assert_eq!(span, scan.round(), "{scan}");
            spans.insert(span.to_bits());
        }
        assert!(spans.len() > 1, "some orders should land under the tie");
    }

    #[test]
    fn scan_risk_takes_the_worst_scenario() {
        let mut long = contract(ContractKind::Future, 20261229, 0.0, 1.0, 100.0);
        long.risk[3] = 7.0;
        long.risk[9] = -4.0;
        let (scan, worst, losses) = scan_risk(&[(&long, 10.0)]);
        assert_eq!((scan, worst), (70.0, 3));
        assert_eq!(losses[9], -40.0);
        // A short position gains where the long loses; no loss means zero.
        let (scan, worst, _) = scan_risk(&[(&long, -10.0)]);
        assert_eq!((scan, worst), (40.0, 9));
        let flat = contract(ContractKind::Future, 20261229, -1.0, 1.0, 100.0);
        assert_eq!(scan_risk(&[(&flat, 1.0)]).0, 0.0);
    }

    #[test]
    fn calendar_spreads_need_opposite_deltas() {
        let spreads = [spread(1, 1, 2, 10.0), spread(2, 1, 3, 20.0)];
        let deltas = |pairs: &[(u32, f64)]| pairs.iter().copied().collect::<HashMap<_, _>>();
        // 5 long in month 1 against 3 short in month 2: 3 spreads at 10, then
        // the 2 left in month 1 against 4 short in month 3: 2 spreads at 20.
        let charge = calendar_spread_charge(&spreads, &deltas(&[(1, 5.0), (2, -3.0), (3, -4.0)]));
        assert_eq!(charge, 3.0 * 10.0 + 2.0 * 20.0);
        // Same direction: no spread.
        assert_eq!(
            calendar_spread_charge(&spreads, &deltas(&[(1, 5.0), (2, 3.0)])),
            0.0
        );
        // Weighted price spreads are not used by NSE and are skipped.
        let mut weighted = spread(1, 1, 2, 10.0);
        weighted.charge_method = "W".into();
        assert_eq!(
            calendar_spread_charge(&[weighted], &deltas(&[(1, 5.0), (2, -3.0)])),
            0.0
        );
    }

    #[test]
    fn short_option_minimum_counts_short_options() {
        let mut commodity = Commodity::new("X");
        let call = contract(ContractKind::Option(OptionKind::Call), 1, 0.0, 0.5, 10.0);
        let fut = contract(ContractKind::Future, 1, 0.0, 1.0, 100.0);
        let positions = [(&call, -4.0), (&call, 2.0), (&fut, -10.0)];
        assert_eq!(short_option_minimum(&commodity, &positions), 0.0);
        commodity.som_rate = 1.5;
        assert_eq!(short_option_minimum(&commodity, &positions), 6.0);
        assert_eq!(net_option_value(&positions), -4.0 * 10.0 + 2.0 * 10.0);
    }

    fn market<'a>(elm: &'a ElmRates, prices: &'a HashMap<String, f64>) -> MarketInputs<'a> {
        MarketInputs {
            elm,
            prices,
            trade_date: 20261208,
        }
    }

    #[test]
    fn expiry_day_positions_are_margined_apart() {
        let commodity = Commodity::new("NIFTY");
        let elm = ElmRates::new(["NIFTY"]);
        let prices = HashMap::new();
        let market = market(&elm, &prices);
        let today = contract(ContractKind::Future, 20261208, 10.0, 1.0, 100.0);
        let later = contract(ContractKind::Future, 20261229, 10.0, 1.0, 100.0);
        let pos = |contract, qty| Position {
            underlying: "NIFTY",
            commodity: &commodity,
            contract,
            qty,
        };
        // Long today against short later would offset to zero in one
        // portfolio; apart, each pays its own scan risk.
        let margin = portfolio_margin(&[pos(&today, 1.0), pos(&later, -1.0)], &market);
        assert_eq!(margin.span, 10.0 + 0.0);
        let margin = portfolio_margin(&[pos(&today, 1.0), pos(&later, 2.0)], &market);
        assert_eq!(margin.span, 10.0 + 20.0);
    }

    #[test]
    fn long_options_lower_other_margins_but_never_below_zero() {
        let nifty = Commodity::new("NIFTY");
        let bank = Commodity::new("BANKNIFTY");
        let elm = ElmRates::new(["NIFTY", "BANKNIFTY"]);
        let prices = HashMap::new();
        let market = market(&elm, &prices);
        let fut = contract(ContractKind::Future, 20261229, 50.0, 1.0, 100.0);
        let call = contract(
            ContractKind::Option(OptionKind::Call),
            20261229,
            30.0,
            0.5,
            4.0,
        );
        let pos = |underlying, commodity, contract, qty| Position {
            underlying,
            commodity,
            contract,
            qty,
        };
        // Bought options alone: everything is zero.
        let alone = portfolio_margin(&[pos("BANKNIFTY", &bank, &call, 10.0)], &market);
        assert_eq!(alone, Margin::default());

        // With a future elsewhere: the call's risk is capped at its value
        // (min(300, 40) = 40, contribution 0), so SPAN is the future's 500.
        let both = portfolio_margin(
            &[
                pos("NIFTY", &nifty, &fut, 10.0),
                pos("BANKNIFTY", &bank, &call, 10.0),
            ],
            &market,
        );
        assert_eq!(both.span, 500.0);
        assert_eq!(both.netoptionvalue, 0.0);
        assert!((both.exposure - 0.02 * 10.0 * 100.0).abs() < 1e-9);
        assert_eq!(both.total, both.span + both.exposure);
        assert_eq!(both.spread, 0.0);

        // A cheap long call against a short future: risk floors at zero.
        let mut gain = contract(
            ContractKind::Option(OptionKind::Call),
            20261229,
            -80.0,
            0.5,
            9.0,
        );
        gain.risk = [-80.0; SCENARIOS];
        let hedged = portfolio_margin(
            &[
                pos("NIFTY", &nifty, &fut, 1.0),
                pos("NIFTY", &nifty, &gain, 1.0),
            ],
            &market,
        );
        assert_eq!(hedged.span, 0.0);
    }

    #[test]
    fn short_option_premium_is_receivable() {
        let nifty = Commodity::new("NIFTY");
        let elm = ElmRates::new(["NIFTY"]);
        let prices: HashMap<String, f64> = [("NIFTY".to_string(), 1000.0)].into();
        let market = market(&elm, &prices);
        let call = contract(
            ContractKind::Option(OptionKind::Call),
            20261208,
            30.0,
            0.5,
            4.0,
        );
        let margin = portfolio_margin(
            &[Position {
                underlying: "NIFTY",
                commodity: &nifty,
                contract: &call,
                qty: -10.0,
            }],
            &market,
        );
        // Short: scan 0 (the short gains when the long loses 30), SPAN = 0 - (-40).
        assert_eq!(margin.span, 40.0);
        assert_eq!(margin.netoptionvalue, 40.0);
        // Expiry day index option: 2% + 2% of 10 * 1000.
        assert!((margin.exposure - 0.04 * 1000.0 * 10.0).abs() < 1e-9);
    }
}
