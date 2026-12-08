//! Differential test of the SPAN engine against marginism (Python) for random
//! portfolios on the sample file. The oracle and its format are described in
//! tests/fixtures/span_oracle.json; the test is skipped when it is absent.

mod common;

use std::collections::HashMap;

use bhav_downloader_lib::span::commodity_risk;
use common::{Expected, FixtureLeg, book, check_keys, fixture, parse_sample};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Oracle {
    trade_date: String,
    underlying_prices: HashMap<String, f64>,
    cases: Vec<OracleCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OracleCase {
    name: String,
    legs: Vec<FixtureLeg>,
    commodities: HashMap<String, Raw>,
    expected: Expected,
}

#[derive(Deserialize)]
struct Raw {
    scan: f64,
    cal: f64,
    som: f64,
    nov: f64,
}

fn close(got: f64, want: f64) -> bool {
    (got - want).abs() <= 0.01_f64.max(want.abs() * 1e-6)
}

#[test]
fn matches_marginism_oracle() {
    let path = fixture("span_oracle.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        println!("{} not found. Skipped.", path.display());
        return;
    };
    let Some((file, _)) = parse_sample() else {
        return;
    };
    let oracle: Oracle = serde_json::from_str(&text).unwrap();
    let book = book(file, &oracle.trade_date, oracle.underlying_prices.clone());

    let mut problems = Vec::new();
    let mut commodities = 0;
    for case in &oracle.cases {
        problems.extend(check_keys(&book, &case.name, &case.legs));
        let legs: Vec<_> = case.legs.iter().map(|l| l.leg.clone()).collect();
        let positions = match legs
            .iter()
            .map(|l| book.resolve(l))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(p) => p,
            Err(err) => {
                problems.push(format!("{}: {err:#}", case.name));
                continue;
            }
        };
        for (symbol, want) in &case.commodities {
            let mine: Vec<_> = positions
                .iter()
                .filter(|p| p.underlying == symbol)
                .map(|p| (p.contract, p.qty))
                .collect();
            let Some(commodity) = book.file.get(symbol) else {
                problems.push(format!("{}: no commodity {symbol}", case.name));
                continue;
            };
            let got = commodity_risk(commodity, &mine);
            commodities += 1;
            for (field, got, want) in [
                ("scan", got.scan, want.scan),
                ("cal", got.cal, want.cal),
                ("som", got.som, want.som),
                ("nov", got.nov, want.nov),
            ] {
                if !close(got, want) {
                    problems.push(format!(
                        "{} {symbol} {field}: got {got}, marginism {want}",
                        case.name
                    ));
                }
            }
        }
        let total = book.calculate(&legs).unwrap().total;
        for (field, got, want) in [
            ("span", total.span, case.expected.span),
            ("exposure", total.exposure, case.expected.exposure),
            (
                "netoptionvalue",
                total.netoptionvalue,
                case.expected.netoptionvalue,
            ),
            ("total", total.total, case.expected.total),
        ] {
            if (got - want).abs() > 0.005 {
                problems.push(format!("{} {field}: got {got}, expected {want}", case.name));
            }
        }
    }
    println!(
        "checked {} portfolios and {commodities} commodity results",
        oracle.cases.len()
    );
    assert!(
        problems.is_empty(),
        "{} mismatches:\n{}",
        problems.len(),
        problems.join("\n")
    );
}
