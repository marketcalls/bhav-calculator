//! The SPAN calculator against 51 live answers of Zerodha's calculator, for
//! the sample file nsccl.20261207.s.zip (see tests/fixtures/zerodha_golden.json).

mod common;

use std::collections::HashMap;
use std::sync::OnceLock;

use bhav_downloader_lib::span::{Margin, SpanBook, SpanLeg};
use common::{Expected, FixtureLeg, book, check_keys, parse_sample, read_fixture};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Golden {
    trade_date: String,
    reference_prices: HashMap<String, serde_json::Value>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    legs: Vec<FixtureLeg>,
    zerodha: Answers,
}

#[derive(Deserialize)]
struct Answers {
    last: serde_json::Value,
    total: serde_json::Value,
}

fn golden() -> Golden {
    serde_json::from_str(&read_fixture("zerodha_golden.json")).unwrap()
}

/// The sample with the golden inputs, parsed once for all tests of this file.
fn sample_book() -> Option<&'static SpanBook> {
    static BOOK: OnceLock<Option<SpanBook>> = OnceLock::new();
    BOOK.get_or_init(|| {
        let (file, took) = parse_sample()?;
        println!("parsed the sample in {:.2} s", took.as_secs_f64());
        let golden = golden();
        let prices = golden
            .reference_prices
            .iter()
            .filter_map(|(k, v)| v.as_f64().map(|p| (k.clone(), p)))
            .collect();
        Some(book(file, &golden.trade_date, prices))
    })
    .as_ref()
}

fn compare(problems: &mut Vec<String>, case: &str, which: &str, got: &Margin, want: &Expected) {
    let fields = [
        ("span", got.span, want.span),
        ("exposure", got.exposure, want.exposure),
        ("netoptionvalue", got.netoptionvalue, want.netoptionvalue),
        ("total", got.total, want.total),
    ];
    for (field, got, want) in fields {
        if (got - want).abs() > 0.005 {
            problems.push(format!("{case} {which} {field}: got {got}, Zerodha {want}"));
        }
    }
    if got.spread != 0.0 {
        problems.push(format!("{case} {which} spread: got {}", got.spread));
    }
}

#[test]
fn matches_all_zerodha_answers() {
    let Some(book) = sample_book() else { return };
    let golden = golden();
    assert_eq!(golden.cases.len(), 55);
    let mut problems = Vec::new();
    let mut checked = 0;
    for case in &golden.cases {
        problems.extend(check_keys(book, &case.name, &case.legs));
        let legs: Vec<_> = case.legs.iter().map(|l| l.leg.clone()).collect();
        let result = match book.calculate(&legs) {
            Ok(result) => result,
            Err(err) => {
                problems.push(format!("{}: {err:#}", case.name));
                continue;
            }
        };
        for (which, answer, got) in [
            ("last", &case.zerodha.last, &result.last),
            ("total", &case.zerodha.total, &result.total),
        ] {
            if answer.get("span").is_none() {
                continue;
            }
            let want: Expected = serde_json::from_value(answer.clone()).unwrap();
            compare(&mut problems, &case.name, which, got, &want);
            checked += 1;
        }
    }
    println!("checked {checked} answers of {} cases", golden.cases.len());
    assert!(
        problems.is_empty(),
        "{} mismatches:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// Zerodha rounds the float sum of the scan risk, taken over the legs in the
/// order they were added, so an exact x.50 tie can round down and the same
/// legs in another order can differ by one rupee. Values checked live.
#[test]
fn scan_ties_follow_leg_order_like_zerodha() {
    let Some(book) = sample_book() else { return };
    let leg = |scrip: &str, option: Option<(&str, f64)>, qty: u32, trade: &str| -> SpanLeg {
        serde_json::from_value(serde_json::json!({
            "exchange": "NFO",
            "product": if option.is_some() { "OPT" } else { "FUT" },
            "scrip": scrip,
            "optionType": option.map(|o| o.0),
            "strike": option.map(|o| o.1),
            "qty": qty,
            "trade": trade,
        }))
        .unwrap()
    };

    // The worst scenario loses 162.45 a unit: 750 x 162.45 is 121837.50 on
    // paper but just under it as a float, and Zerodha charges 121837.
    let sbin = book
        .calculate(&[leg("SBIN27JAN", None, 750, "buy")])
        .unwrap();
    assert_eq!(sbin.total.span, 121837.0);
    assert_eq!(sbin.last, sbin.total);

    // A scan risk of exactly 992473.50 over three legs.
    let gail = [
        leg("GAIL26DEC", None, 3550, "buy"),
        leg("GAIL26DEC", Some(("CE", 182.5)), 3550, "sell"),
        leg("GAIL27JAN", None, 35500, "sell"),
    ];
    for (order, want) in [([0, 1, 2], 1_050_817.25), ([1, 2, 0], 1_050_818.25)] {
        let legs: Vec<SpanLeg> = order.iter().map(|&i| gail[i].clone()).collect();
        let total = book.calculate(&legs).unwrap().total;
        assert!(
            (total.span - want).abs() < 0.005,
            "order {order:?}: span {} want {want}",
            total.span
        );
    }
}

#[test]
fn sample_file_counts() {
    let Some(book) = sample_book() else { return };
    let file = &book.file;
    assert_eq!(file.business_date, "20261207");
    assert!(file.is_settlement);
    assert_eq!(file.clearing_org, "NSCCL");
    assert_eq!(file.created_at().as_deref(), Some("2026-12-07 18:17"));
    assert_eq!(file.commodities.len(), 247);
    assert_eq!(file.option_count(), 145_996);
    assert_eq!(file.future_count(), 1_348);
    // 3,774 dSpread blocks, less the empty interSpreads template.
    assert_eq!(file.spread_count(), 3_773);
    let nifty = file.get("NIFTY").unwrap();
    assert_eq!(nifty.underlying_price, 25921.2);
    assert_eq!(file.get("M&M").unwrap().code, "M&M");
    let status = book.status();
    assert_eq!(status.business_date, "2026-12-07");
    assert_eq!(status.trade_date, "2026-12-08");
    println!(
        "catalogue: {} underlyings, {} contracts",
        status.underlyings, status.contracts
    );
}

#[test]
fn catalogue_matches_zerodha_lists() {
    let Some(book) = sample_book() else { return };
    let nifty: Vec<_> = book
        .symbols()
        .into_iter()
        .filter(|s| s.underlying == "NIFTY")
        .collect();
    let keys: Vec<&str> = nifty.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(
        keys,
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
    assert!(nifty.iter().all(|s| s.lot == 65));
    assert!(nifty[0].weekly && !nifty[0].has_futures);
    assert!(!nifty[3].weekly && nifty[3].has_futures);
    assert_eq!(nifty[3].label, "NIFTY 29-DEC-2026");
    assert_eq!(nifty[4].label, "NIFTY 05-JAN-2027");

    let reliance = book.catalogue.get("RELIANCE26DEC").unwrap();
    assert_eq!(reliance.symbol.expiry, "2026-12-29");
    assert_eq!(reliance.symbol.label, "RELIANCE 29-DEC-2026");
    assert_eq!(reliance.symbol.lot, 500);
    let reliance: Vec<_> = book
        .symbols()
        .into_iter()
        .filter(|s| s.underlying == "RELIANCE")
        .map(|s| s.key)
        .collect();
    assert_eq!(
        reliance,
        ["RELIANCE26DEC", "RELIANCE27JAN", "RELIANCE27FEB"]
    );

    // Test commodities and BSE indices are not in NSE's lot size file.
    assert!(
        book.symbols()
            .iter()
            .all(|s| !s.underlying.contains("NSETEST"))
    );
    assert!(book.catalogue.get("SENSEX26DEC").is_none());

    let strikes = book.strikes("NIFTY26DEC", "CE").unwrap();
    assert!(strikes.windows(2).all(|w| w[0] < w[1]));
    assert!(strikes.contains(&26000.0));
    let err = book
        .calculate(&[bhav_downloader_lib::span::SpanLeg {
            exchange: "NFO".into(),
            product: "OPT".into(),
            scrip: "NIFTY26DEC".into(),
            option_type: Some("CE".into()),
            strike: Some(26010.0),
            qty: 65.0,
            trade: "sell".into(),
        }])
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "No contract NIFTY 29-DEC-2026 26010 CE in the SPAN file"
    );
}

/// Parse time of the 53.6 MB sample. Run in a release build with:
/// cargo test --release --test span_golden -- --ignored --nocapture
#[test]
#[ignore]
fn parse_timing() {
    let mut best = f64::MAX;
    for _ in 0..3 {
        let Some((file, took)) = parse_sample() else {
            return;
        };
        assert_eq!(file.option_count(), 145_996);
        best = best.min(took.as_secs_f64());
        println!("parsed the sample in {:.3} s", took.as_secs_f64());
    }
    println!("best of 3: {best:.3} s");
    if !cfg!(debug_assertions) {
        assert!(best < 3.0, "parsing took {best:.3} s");
    }
}
