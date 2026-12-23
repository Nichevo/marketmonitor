use mm_sources::yahoo::{parse_chart, parse_search};

#[test]
fn chart_answer_is_read() {
    let c = parse_chart(include_str!("fixtures/chart_1d.json"), true).unwrap();
    assert_eq!(c.meta.symbol, "SAMPLE");
    assert_eq!(c.meta.name.as_deref(), Some("Sample Company Inc."));
    assert_eq!(c.meta.price, Some(182.4));
    assert_eq!(c.meta.previous_close, Some(177.36));
    assert_eq!(c.meta.exchange.as_deref(), Some("NasdaqGS"));
    // The bar with a null close is skipped.
    assert_eq!(c.bars.len(), 3);
    assert_eq!(c.bars[2].c, 179.9);
}

fn answer(meta: &str, times: &str, rows: &str, rest: &str) -> String {
    format!(r#"{{"chart":{{"result":[{{"meta":{{"symbol":"SAMPLE",{meta}}},"timestamp":{times},{rest}"indicators":{{"quote":[{{{rows}}}]}}}}],"error":null}}}}"#)
}

#[test]
fn closes_yahoo_leaves_out_are_filled_in() {
    // Three days from 14:30: nothing at all for the second, no close yet for the third.
    let (a, b, c) = (1797863400, 1797949800, 1798036200);
    let rows = r#""open":[10.0,null,12.0],"high":[11.0,null,13.0],"low":[9.0,null,11.5],"close":[10.5,null,null],"volume":[5,null,7]"#;
    let after = answer(&format!(r#""instrumentType":"INDEX","dataGranularity":"1d","regularMarketPrice":12.6,"regularMarketChangePercent":5.0,"regularMarketTime":{}"#, c + 23_400), &format!("[{a},{b},{c}]"), rows, "");
    let got = parse_chart(&after, false).unwrap();
    assert_eq!(got.bars.len(), 2);
    assert_eq!((got.bars[1].t, got.bars[1].h, got.bars[1].c), (c, 13.0, 12.6));
    assert_eq!(got.late_closes.len(), 1);
    assert_eq!(got.late_closes[0].0, b);
    assert!((got.late_closes[0].1 - 12.0).abs() < 1e-9);
    // Crypto's change is over 24 hours, so the day before ends where this one opens.
    let coin = after.replace("INDEX", "CRYPTOCURRENCY");
    assert_eq!(parse_chart(&coin, false).unwrap().late_closes, [(b, 12.0)]);
    // An open and a low of nothing aren't prices.
    let zeros = parse_chart(&answer(r#""dataGranularity":"1d""#, &format!("[{a}]"), r#""open":[0.0],"high":[11.0],"low":[0.0],"close":[10.5]"#, ""), false).unwrap();
    assert_eq!((zeros.bars[0].o, zeros.bars[0].l), (10.5, 10.5));
    // A price from days after the last bar says nothing about it.
    let stale = after.replace(&format!("{}", c + 23_400), &format!("{}", c + 200_000));
    assert_eq!((parse_chart(&stale, false).unwrap().bars.len(), parse_chart(&stale, false).unwrap().late_closes.len()), (1, 0));
}

#[test]
fn stale_previous_close_and_live_bar_are_put_right() {
    let t = 1798036200;
    let rows = r#""open":[10.0,null,12.0],"high":[11.0,null,12.0],"low":[9.0,null,12.0],"close":[10.5,null,12.0],"volume":[5,null,0]"#;
    let a = answer(r#""instrumentType":"INDEX","dataGranularity":"5m","regularMarketPrice":12.0,"previousClose":11.0,"regularMarketChangePercent":-4.0"#, &format!("[{t},{},{}]", t + 300, t + 345), rows, r#""events":{"splits":{"1798036200":{"date":1798036200,"numerator":2,"denominator":1}}},"#);
    let c = parse_chart(&a, true).unwrap();
    assert!((c.meta.previous_close.unwrap() - 12.5).abs() < 1e-9);
    assert_eq!(c.bars.iter().map(|b| (b.t, b.c)).collect::<Vec<_>>(), [(t, 10.5), (t + 300, 12.0)]);
    assert_eq!(c.splits, [t]);
}

#[test]
fn chart_error_is_reported() {
    let e = parse_chart(r#"{"chart":{"result":null,"error":{"code":"Not Found","description":"No data found, symbol may be delisted"}}}"#, false);
    assert!(e.is_err());
}

#[test]
fn search_keeps_shares_only() {
    let f = parse_search(include_str!("fixtures/search.json")).unwrap();
    assert_eq!(f.len(), 2);
    assert_eq!(f[0].symbol, "SMPL.NZ");
    assert_eq!(f[0].name, "Sample Health Corporation Limited");
    assert_eq!(f[0].exchange, "NZSE");
}
