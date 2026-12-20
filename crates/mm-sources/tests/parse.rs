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
