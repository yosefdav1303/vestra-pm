//! Behaviour tests for the local calculation and forecasting engine (#371).
//! Numbers are checked against hand-computed values and, for the forecast, against
//! statsmodels 0.15 ExponentialSmoothing (additive Holt-Winters, fixed alpha/beta/gamma).

use super::calc_engine::{
    CalcResult, Request, Table, avg, column, consistent, exact_totals, growth_mom, growth_yoy,
    holt_winters, linear_regression, max, median, min, moving_average, narrative_matches,
    parse_number, ratio, reconcile, run, sum,
};

const SALES: &[u8] = include_bytes!("fixtures/company_sales_30m_forecast.xlsx");
const FINANCE: &[u8] = include_bytes!("fixtures/finance_jurnal_kas_error.xlsx");

/// Reads one sheet of an .xlsx into a Table. Cell text is kept as stored.
fn sheet(bytes: &[u8], name: &str) -> Table {
    let book =
        umya_spreadsheet::reader::xlsx::read_reader(std::io::Cursor::new(bytes.to_vec()), true)
            .unwrap();
    let ws = book.sheet_by_name(name).unwrap();
    let (cols, rows) = (ws.highest_column(), ws.highest_row());
    let cell = |c: u32, r: u32| {
        ws.cell((c, r))
            .map(|c| c.get_value().to_string())
            .unwrap_or_default()
    };
    Table {
        headers: (1..=cols).map(|c| cell(c, 1)).collect(),
        rows: (2..=rows)
            .map(|r| (1..=cols).map(|c| cell(c, r)).collect())
            .collect(),
    }
}

fn sales() -> Table {
    sheet(SALES, "Penjualan_Bulanan")
}

/// The cash journal without its hardcoded TOTAL row (sheet row 11).
fn journal() -> Table {
    let mut t = sheet(FINANCE, "Jurnal_Kas_Q4_2026");
    t.rows.truncate(9);
    t
}

/// The journal as the persona ground truth corrects it: the duplicate row 4 is dropped,
/// "Rp 28.000.000" is read as a number, and the 3,500,000 listrik moves from Debit to Kredit.
fn journal_corrected() -> Table {
    let mut t = journal();
    t.rows.remove(3);
    for row in &mut t.rows {
        if row[5] == "Rp 28.000.000" {
            row[5] = "28000000".into();
        }
        if row[3].starts_with("Biaya Listrik") {
            row[5] = row[4].clone();
            row[4] = "0".into();
        }
    }
    t
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1e-12)
}

fn omzet() -> Vec<f64> {
    column(&sales(), "Omzet_IDR", None).unwrap()
}

#[test]
fn text_numbers_in_indonesian_format_are_read() {
    assert_eq!(parse_number("Rp 28.000.000"), Some(28_000_000.0));
    assert_eq!(parse_number("12500000"), Some(12_500_000.0));
    assert_eq!(parse_number("1.234,5"), Some(1234.5));
    assert_eq!(parse_number("abc"), None);
}

#[test]
fn aggregates_match_hand_computed_values_on_the_30_month_sales_fixture() {
    let y = omzet();
    assert_eq!(y.len(), 30, "30 months of Omzet_IDR");
    assert_eq!(sum(&y).values, vec![8_118_700_000.0]);
    assert!(close(avg(&y).values[0], 270_623_333.333_333_3, 1e-12), "{:?}", avg(&y));
    assert_eq!(median(&y).values, vec![252_650_000.0]);
    assert_eq!(min(&y).values, vec![184_000_000.0]);
    assert_eq!(max(&y).values, vec![408_000_000.0]);
}

#[test]
fn every_result_names_its_method_and_excel_formula_where_one_exists() {
    let y = omzet();
    let s = sum(&y);
    assert!(!s.method.is_empty(), "sum names its method");
    assert_eq!(avg(&y).excel_formula.as_deref(), Some("=AVERAGE(...)"));
    assert_eq!(s.excel_formula.as_deref(), Some("=SUM(...)"));
    let r = ratio(10.0, 4.0);
    assert_eq!(r.values, vec![2.5]);
    assert!(r.excel_formula.as_deref().is_some_and(|f| f.starts_with('=')), "{r:?}");
}

#[test]
fn ratio_growth_regression_and_moving_average_match_hand_computed_values() {
    let t = sales();
    let y = omzet();
    let opex = column(&t, "Biaya_Operasional_IDR", None).unwrap();
    assert!(!opex.is_empty() && !y.is_empty(), "columns are read");
    let r = ratio(sum(&opex).values[0], sum(&y).values[0]);
    assert_eq!(r.values.len(), 1, "{r:?}");
    assert!(close(r.values[0], 0.192_419_968_714_203, 1e-12), "{r:?}");

    let mom = growth_mom(&y);
    assert_eq!(mom.values.len(), 29, "{mom:?}");
    assert!(close(*mom.values.last().unwrap(), 0.022_044_088_176_352_707, 1e-12), "{mom:?}");
    let yoy = growth_yoy(&y, 12);
    assert_eq!(yoy.values.len(), 18, "{yoy:?}");
    assert!(close(*yoy.values.last().unwrap(), 0.298_535_964_353_914_7, 1e-12), "{yoy:?}");

    // Least squares on x = 0..29.
    let lr = linear_regression(&y);
    let slope = lr.params.iter().find(|(k, _)| k == "slope").map(|p| p.1);
    let intercept = lr.params.iter().find(|(k, _)| k == "intercept").map(|p| p.1);
    assert!(slope.is_some_and(|s| close(s, 6_204_560.622_914_345, 1e-9)), "{lr:?}");
    assert!(intercept.is_some_and(|s| close(s, 180_657_204.301_075_34, 1e-9)), "{lr:?}");

    let ma = moving_average(&y, 3);
    assert_eq!(ma.values.len(), 28);
    assert!(close(ma.values[0], 188_033_333.333_333_34, 1e-12), "{ma:?}");
    assert!(close(*ma.values.last().unwrap(), 379_433_333.333_333_3, 1e-12), "{ma:?}");
}

/// statsmodels 0.15: ExponentialSmoothing(trend="add", seasonal="add", seasonal_periods=12,
/// initialization_method="heuristic").fit(smoothing_level=0.5, smoothing_trend=0.1,
/// smoothing_seasonal=0.3, optimized=False).forecast(12)
const REF_OMZET: [f64; 12] = [
    344_800_523.419_227_7,
    353_242_233.616_263_45,
    437_200_987.854_508_34,
    442_602_441.302_326_3,
    394_304_458.340_415_5,
    402_515_210.618_418_4,
    406_849_867.465_115_6,
    414_628_735.526_632_9,
    422_699_521.763_198_14,
    430_534_130.539_358_1,
    487_611_982.982_095_66,
    491_305_740.535_044_67,
];
const REF_LABA: [f64; 12] = [
    68_685_734.075_524_18,
    71_326_258.685_665_85,
    102_647_224.441_336_57,
    103_999_877.274_159_97,
    84_978_719.824_499_46,
    87_542_079.302_114_55,
    89_217_460.965_421_3,
    91_510_476.976_016_97,
    93_743_460.084_252_03,
    95_984_737.077_600_21,
    117_018_724.221_470_62,
    117_583_940.430_686_58,
];

#[test]
fn holt_winters_forecast_matches_the_statistical_reference_within_0_1_percent() {
    let t = sales();
    for (name, reference) in [("Omzet_IDR", REF_OMZET), ("Laba_Bersih_IDR", REF_LABA)] {
        let y = column(&t, name, None).unwrap();
        let f = holt_winters(&y, 12, 12);
        assert_eq!(f.values.len(), 12, "{name}: 12 months ahead, got {f:?}");
        for (i, (got, want)) in f.values.iter().zip(reference).enumerate() {
            let rel = (got - want).abs() / want.abs();
            assert!(rel <= 0.001, "{name} month {i}: engine {got}, reference {want}, rel err {rel}");
        }
        for key in ["alpha", "beta", "gamma"] {
            assert!(f.params.iter().any(|(k, _)| k == key), "{name}: param {key} missing in {f:?}");
        }
        assert!(!f.method.is_empty());
    }
}

#[test]
fn finance_subtotals_grand_total_and_debit_credit_reconciliation_are_exact() {
    let raw = journal();
    // As stored, with the text "Rp 28.000.000" read as a number.
    let debit = exact_totals(&raw, "Debit", Some("Kode_Akun"), None).unwrap();
    let credit = exact_totals(&raw, "Kredit", None, None).unwrap();
    assert_eq!(debit.grand, 258_000_000);
    assert_eq!(credit.grand, 68_000_000);
    // Subtotals per account on Debit: 1101 saldo awal, 4101 penjualan, 5202 listrik salah kolom.
    let mut groups = debit.groups.clone();
    groups.sort();
    assert_eq!(
        groups,
        vec![
            ("1101".to_string(), 150_000_000),
            ("4101".to_string(), 104_500_000),
            ("5101".to_string(), 0),
            ("5201".to_string(), 0),
            ("5202".to_string(), 3_500_000),
            ("5203".to_string(), 0),
        ]
    );
    assert!(debit.excel_formula.as_deref().is_some_and(|f| f.starts_with("=SUM(")), "{debit:?}");

    let fixed = journal_corrected();
    let d = exact_totals(&fixed, "Debit", None, None).unwrap().grand;
    let k = exact_totals(&fixed, "Kredit", None, None).unwrap().grand;
    assert_eq!(d, 254_500_000, "corrected total debit");
    assert_eq!(k, 59_000_000, "corrected total kredit");
    let rec = reconcile(&[d], &[k]);
    assert_eq!(rec.debit - 254_500_000, 0);
    assert_eq!(rec.credit - 59_000_000, 0);
    assert_eq!(rec.balance, 195_500_000, "corrected ending balance");
    assert_eq!(rec.debit - rec.credit - rec.balance, 0);
}

#[test]
fn a_range_reference_limits_the_rows_like_excel() {
    let t = sales();
    // Sheet rows 2..13 are the first 12 months (2024-07..2025-06).
    let first = column(&t, "Omzet_IDR", Some("B2:B13")).unwrap();
    assert_eq!(first.len(), 12);
    assert_eq!(sum(&first).values, vec![2_623_300_000.0]);
}

#[test]
fn the_llm_calls_the_engine_by_column_reference_and_code_is_refused() {
    let t = sales();
    let ok = run(
        &t,
        &Request {
            op: "sum".into(),
            column: "Omzet_IDR".into(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(ok.values, vec![8_118_700_000.0]);

    for bad in ["__import__('os').system('id')", "sum(Omzet_IDR); DROP", "eval"] {
        let refused = run(
            &t,
            &Request {
                op: bad.into(),
                column: "Omzet_IDR".into(),
                ..Default::default()
            },
        );
        assert!(refused.is_err(), "op {bad:?} must be refused");
    }
    let bad_column = run(
        &t,
        &Request {
            op: "sum".into(),
            column: "Omzet_IDR+1".into(),
            ..Default::default()
        },
    );
    assert!(bad_column.is_err(), "a column that is not a plain column name is refused");
}

#[test]
fn the_engine_does_not_change_workspace_files() {
    let dir = std::env::temp_dir().join(format!("vestra-calc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("company_sales_30m_forecast.xlsx");
    std::fs::write(&path, SALES).unwrap();
    let before = std::fs::read(&path).unwrap();
    let t = sales();
    let _ = run(
        &t,
        &Request {
            op: "holt_winters".into(),
            column: "Omzet_IDR".into(),
            horizon: Some(12),
            season: Some(12),
            ..Default::default()
        },
    );
    let _ = exact_totals(&t, "Omzet_IDR", None, None);
    assert_eq!(std::fs::read(&path).unwrap(), before, "workspace file unchanged");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no new file written");
}

#[test]
fn a_narrative_with_a_total_different_from_the_engine_is_caught() {
    let y = omzet();
    let total = sum(&y);
    let good = "Total omzet 30 bulan adalah Rp 8.118.700.000, rata-rata naik.";
    let bad = "Total omzet 30 bulan adalah Rp 8.200.000.000, rata-rata naik.";
    assert!(narrative_matches(good, std::slice::from_ref(&total)), "same total passes");
    assert!(!narrative_matches(bad, std::slice::from_ref(&total)), "different total is caught");
}

#[test]
fn excel_chart_and_slide_numbers_come_from_the_same_engine_result() {
    let t = sales();
    let f = run(
        &t,
        &Request {
            op: "holt_winters".into(),
            column: "Omzet_IDR".into(),
            horizon: Some(12),
            season: Some(12),
            ..Default::default()
        },
    )
    .unwrap();
    // What #370 would write to Excel, #369 would draw, and the slide narrative would quote.
    let excel = f.values.clone();
    let chart = f.values.clone();
    let slide = f.values.clone();
    assert_eq!(excel.len(), 12);
    assert!(consistent(&excel, &chart, &slide));
    let mut wrong = slide.clone();
    wrong[3] += 1_000_000.0;
    assert!(!consistent(&excel, &chart, &wrong), "a changed slide number is inconsistent");
    let _: &CalcResult = &f;
}


fn checked(cases: &[(&str, f64, bool)]) {
    let mut wrong = Vec::new();
    for &(text, value, want) in cases {
        let results = [CalcResult { values: vec![value], ..Default::default() }];
        let got = narrative_matches(text, &results);
        if got != want {
            wrong.push(format!("{text:?} with engine {value}: got {got}, want {want}"));
        }
    }
    assert!(wrong.is_empty(), "narrative mismatches:\n{}", wrong.join("\n"));
}

#[test]
fn qa1_narrative_reads_units_negatives_percentages_and_decimals() {
    assert_eq!(parse_number("1,2 juta"), Some(1_200_000.0));
    assert_eq!(parse_number("1,2 jt"), Some(1_200_000.0));
    assert_eq!(parse_number("2 miliar"), Some(2_000_000_000.0));
    assert_eq!(parse_number("50 rb"), Some(50_000.0));
    assert_eq!(parse_number("-Rp1.200.000"), Some(-1_200_000.0));
    assert_eq!(parse_number("minus Rp1.200.000"), Some(-1_200_000.0));
    assert_eq!(parse_number("(Rp1.200.000)"), Some(-1_200_000.0));
    assert_eq!(parse_number("12,5%"), Some(0.125));
    assert_eq!(parse_number(",33"), Some(0.33));
    checked(&[
        ("Total omzet Rp1,2 juta.", 1_200_000.0, true),
        ("Total omzet 1,2 jt.", 1_200_000.0, true),
        ("Total omzet Rp8,1 miliar.", 8_118_700_000.0, true),
        ("Total omzet 50 rb.", 50_000.0, true),
        ("Total omzet 60 rb.", 50_000.0, false),
        ("Total selisih -Rp1.200.000.", -1_200_000.0, true),
        ("Total selisih −Rp1.200.000.", -1_200_000.0, true),
        ("Total selisih Rp-1.200.000.", -1_200_000.0, true),
        ("Total selisih minus Rp1.200.000.", -1_200_000.0, true),
        ("Total selisih (Rp1.200.000).", -1_200_000.0, true),
        ("Total selisih -Rp1,2 juta.", -1_200_000.0, true),
        ("Total selisih -Rp1.200.000.", 1_200_000.0, false),
        ("Total selisih Rp1.200.000.", -1_200_000.0, false),
        ("Total margin 12,5%.", 0.125, true),
        ("Total margin 14%.", 0.125, false),
        ("Total margin ,33.", 0.33, true),
        ("Total margin ,34%.", 0.0034, true),
    ]);
}

#[test]
fn qa2_unreadable_english_numbers_are_rejected_not_skipped() {
    for text in ["9,999,999", "IDR 9,999,999", "Rp 1,200,000", "1,200,000 IDR"] {
        assert_eq!(parse_number(text), None, "{text}");
    }
    let t = Table {
        headers: vec!["Nilai".into()],
        rows: vec![vec!["IDR 9,999,999".into()]],
    };
    let err = column(&t, "Nilai", None);
    assert!(err.is_err(), "unreadable cell must be reported: {err:?}");
    checked(&[
        ("Total omzet IDR 9,999,999.", 1_200_000.0, false),
        ("Total omzet 9,999,999.", 1_200_000.0, false),
        ("Total omzet Rp 9,999,999.", 1_200_000.0, false),
        ("Total omzet IDR 1,200,000.", 1_200_000.0, false),
        ("Omzet bulan ini IDR 9,999,999.", 1_200_000.0, false),
        ("Total omzet 30 bulan IDR 8,118,700,000 dan Rp 8.118.700.000.", 8_118_700_000.0, false),
    ]);
}

#[test]
fn qa3_every_sentence_with_money_is_checked() {
    checked(&[
        ("Omzet bulan ini Rp 8.118.700.000.", 8_118_700_000.0, true),
        ("Omzet bulan ini Rp 8.200.000.000.", 8_118_700_000.0, false),
        ("Omzet bulan ini IDR 8.200.000.000.", 8_118_700_000.0, false),
        ("Omzet bulan ini 8.200.000.000 rupiah.", 8_118_700_000.0, false),
        ("Omzet bulan ini 8,2 miliar.", 8_118_700_000.0, false),
        ("Omzet 8.118.700.000 IDR. Penjualan naik jadi Rp 9.000.000.000.", 8_118_700_000.0, false),
        ("Omzet Rp 8.118.700.000 dan lagi Rp 8.200.000.000.", 8_118_700_000.0, false),
        ("Omzet meningkat dan pelanggan cukup puas.", 8_118_700_000.0, true),
    ]);
}

#[test]
fn qa4_years_and_month_counts_are_not_values() {
    checked(&[
        ("Total omzet 8.118.700.000 pada 2026.", 8_118_700_000.0, true),
        ("Total omzet 8.118.700.000 selama 30 bulan.", 8_118_700_000.0, true),
        ("Total omzet pada 2026 adalah 8.118.700.000.", 8_118_700_000.0, true),
        ("Total omzet 2024-2026 adalah 8.118.700.000 dalam 30 bulan.", 8_118_700_000.0, true),
        ("Total omzet Desember 2026 adalah 8.200.000.000 selama 30 bulan.", 8_118_700_000.0, false),
        ("Total omzet 2026.", 8_118_700_000.0, true),
        ("Total omzet selama 30 bulan.", 8_118_700_000.0, true),
        ("Total omzet Rp 2026.", 8_118_700_000.0, false),
    ]);
}

#[test]
fn qa5_indonesian_thousands_and_decimal_separators_are_distinguished() {
    assert_eq!(parse_number("1.200"), Some(1200.0));
    assert_eq!(parse_number("1,200"), Some(1.2));
    assert_eq!(parse_number("1,2"), Some(1.2));
    assert_eq!(parse_number("Rp 1.200"), Some(1200.0));
    assert_eq!(parse_number("-5.000"), Some(-5000.0));
    assert_eq!(parse_number("1.200.000,50"), Some(1_200_000.5));
    assert_eq!(parse_number("1,200.00"), None);
    checked(&[
        ("Harga satuan Rp 1.200.", 1200.0, true),
        ("Harga satuan Rp 1.200.", 1.2, false),
        ("Total Rp 1,200.", 1.2, true),
        ("Total Rp 1,200.", 1200.0, false),
    ]);
}

#[test]
fn qa6_empty_input_and_division_by_zero_never_give_nan_or_infinity() {
    let empty: [f64; 0] = [];
    let cases = [
        ("sum", sum(&empty)),
        ("avg", avg(&empty)),
        ("median", median(&empty)),
        ("min", min(&empty)),
        ("max", max(&empty)),
        ("ratio", ratio(5.0, 0.0)),
        ("ratio 0/0", ratio(0.0, 0.0)),
        ("mom", growth_mom(&[0.0, 10.0])),
        ("yoy", growth_yoy(&[0.0, 1.0, 10.0], 2)),
        ("linear", linear_regression(&empty)),
        ("linear one", linear_regression(&[3.0])),
        ("moving", moving_average(&empty, 3)),
        ("holt", holt_winters(&empty, 12, 3)),
    ];
    let mut bad = Vec::new();
    for (name, r) in &cases {
        if r.values.iter().chain(r.params.iter().map(|p| &p.1)).any(|v| !v.is_finite()) {
            bad.push(format!("{name}: non-finite {r:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    for (name, r) in cases.iter().filter(|(n, _)| *n != "sum") {
        assert!(r.values.is_empty(), "{name}: {r:?}");
        assert!(r.method.contains("error"), "{name} explains the error: {r:?}");
    }
    assert!(cases[0].1.values == vec![0.0] && cases[0].1.values[0].is_sign_positive(), "{:?}", cases[0].1);

    for (op, rows) in [
        ("avg", vec![]),
        ("growth_mom", vec!["0", "10"]),
        ("ratio", vec!["5", "0"]),
    ] {
        let t = Table {
            headers: vec!["A".into(), "B".into()],
            rows: rows.iter().map(|v| vec![v.to_string(), "0".into()]).collect(),
        };
        let out = run(&t, &Request { op: op.into(), column: "A".into(), other_column: Some("B".into()), ..Default::default() });
        assert!(out.is_err(), "{op}: {out:?}");
    }
    assert_eq!(avg(&[2.0, 4.0]).values, vec![3.0]);
    assert_eq!(ratio(6.0, 3.0).values, vec![2.0]);
}

#[test]
fn qa7_narrative_accepts_whole_rupiah_rounding_but_not_a_different_rupiah() {
    let a = avg(&[270_623_333.0, 270_623_333.0, 270_623_334.0]);
    assert_eq!(a.values.len(), 1);
    checked(&[
        ("Total rata-rata omzet Rp270.623.333.", a.values[0], true),
        ("Total rata-rata omzet Rp 270.623.333,33.", a.values[0], true),
        ("Total rata-rata omzet Rp270.623.334.", a.values[0], false),
        ("Total rata-rata omzet Rp100,5.", 100.5, true),
        ("Total rata-rata omzet Rp101.", 100.5, true),
        ("Total rata-rata omzet Rp-101.", -100.5, true),
        ("Total rata-rata omzet Rp100.", 100.25, true),
        ("Total rata-rata omzet Rp100,3.", 100.21, false),
    ]);
}

#[test]
fn engine_rejects_header_out_of_bounds_reversed_cross_column_and_duplicate_refs(){
 let t=Table{headers:vec!["A".into(),"B".into()],rows:vec![vec!["1".into(),"10".into()],vec!["2".into(),"20".into()]]};
 for range in ["A1:A2","A2:A4","A3:A2","A4:A5","A2:B3","AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA2:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA3"]{
  assert!(column(&t,"A",Some(range)).is_err(),"{range}");
  assert!(exact_totals(&t,"A",None,Some(range)).is_err(),"{range}");
 }
 let duplicate=Table{headers:vec!["A".into(),"A".into()],rows:t.rows.clone()};
 assert!(column(&duplicate,"A",None).is_err());
}
#[test]
fn engine_missing_cells_are_not_zero_or_silently_removed(){
 let t=Table{headers:vec!["Value".into()],rows:vec![vec!["3".into()],vec!["".into()],vec!["4".into()]]};
 assert!(column(&t,"Value",None).is_err());
 assert!(exact_totals(&t,"Value",None,None).is_err());
 assert!(run(&t,&Request{op:"sum".into(),column:"Value".into(),..Default::default()}).is_err());
}
#[test]
fn ratio_uses_same_requested_rows_and_valid_excel_formula(){
 let t=Table{headers:vec!["A".into(),"B".into()],rows:vec![vec!["3".into(),"6".into()],vec!["4".into(),"8".into()],vec!["100".into(),"100".into()]]};
 let result=run(&t,&Request{op:"ratio".into(),column:"A".into(),other_column:Some("B".into()),range:Some("A2:A3".into()),..Default::default()}).unwrap();
 assert_eq!(result.values,vec![0.5]);
 assert_eq!(result.excel_formula.as_deref(),Some("=SUM(A2:A3)/SUM(B2:B3)"));
}
#[test]
fn exact_integer_totals_do_not_round_through_float_or_overflow(){
 let t=Table{headers:vec!["Amount".into()],rows:vec![vec!["9007199254740993".into()],vec!["2".into()]]};
 assert_eq!(exact_totals(&t,"Amount",None,None).unwrap().grand,9007199254740995i128);
 let overflow=Table{headers:t.headers,rows:vec![vec![i128::MAX.to_string()],vec!["1".into()]]};
 assert!(exact_totals(&overflow,"Amount",None,None).is_err());
}

#[test]
fn strict_workbook_calculation_refuses_formula_and_typed_decimal_totals(){
 let dir=tempfile::tempdir().unwrap();let path=dir.path().join("synthetic.xlsx");
 for formula in [false,true]{
  let mut book=umya_spreadsheet::new_file();
  let ws=book.active_sheet_mut();ws.set_name("Data");ws.cell_mut("A1").set_value_string("Revenue");
  if formula{ws.cell_mut("A2").set_formula("1+1");}else{ws.cell_mut("A2").set_value_number(1.234);}
  umya_spreadsheet::writer::xlsx::write(&book,&path).unwrap();
  let table=super::calc_engine::workbook(&path).unwrap();
  let plan=super::calc_engine::plan("/calc sum | Revenue").unwrap();
  assert!(table.calculate(&plan).is_err());
  if !formula{
   let plan=super::calc_engine::plan("/calc avg | Revenue").unwrap();
   assert!(table.calculate(&plan).unwrap().result.contains("1.234"),"typed numeric decimal may not be interpreted as 1234");
  }
 }
}

#[test]
fn natural_planner_cannot_choose_unmentioned_column_partial_range_or_multiple_metrics(){
 let t=Table{headers:vec!["Revenue".into(),"Cost".into()],rows:vec![vec!["100".into(),"70".into()],vec!["120".into(),"80".into()]]};
 let plan=super::calc_engine::plan(r#"{"op":"sum","column":"Revenue","range":"A2:A3"}"#).unwrap();
 assert!(super::calc_engine::natural_scope("Hitung total Revenue dari workbook ini",&t,&plan).is_ok());
 assert!(super::calc_engine::natural_scope("Hitung total Revenue dan rata-rata Cost",&t,&plan).is_err());
 assert!(super::calc_engine::natural_scope("Hitung total Cost",&t,&plan).is_err());
 assert!(super::calc_engine::natural_scope("Hitung data workbook ini",&t,&plan).is_err());
 let partial=super::calc_engine::plan(r#"{"op":"sum","column":"Revenue","range":"A2:A2"}"#).unwrap();
 assert!(super::calc_engine::natural_scope("Hitung total Revenue dari workbook ini",&t,&partial).is_err());
 assert!(super::calc_engine::natural_scope("Hitung total Revenue pada A2:A2",&t,&partial).is_ok());
}
