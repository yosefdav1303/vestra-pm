//! Local deterministic calculation and forecasting engine (#371).
//!
//! Stub for the test-only commit: every call returns an empty result, so the
//! behaviour tests compile and fail on their asserts until the engine exists.

/// One engine result: the numbers plus the method and formula behind them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CalcResult {
    pub values: Vec<f64>,
    pub method: String,
    pub excel_formula: Option<String>,
    pub params: Vec<(String, f64)>,
}

/// A table the engine reads by column name, as text cells (numbers may be text like "Rp 28.000.000").
#[derive(Debug, Clone, Default)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// What the LLM may ask: an operation name and column/range references. Never code.
#[derive(Debug, Clone, Default)]
pub struct Request {
    pub op: String,
    pub column: String,
    pub other_column: Option<String>,
    pub group_column: Option<String>,
    pub range: Option<String>,
    pub window: Option<usize>,
    pub horizon: Option<usize>,
    pub season: Option<usize>,
}

/// Subtotals per group plus the grand total, exact in whole rupiah.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Totals {
    pub groups: Vec<(String, i128)>,
    pub grand: i128,
    pub excel_formula: Option<String>,
}

/// Debit/credit reconciliation.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reconciliation {
    pub debit: i128,
    pub credit: i128,
    pub balance: i128,
}

pub fn parse_number(_text: &str) -> Option<f64> {
    None
}

pub fn sum(_values: &[f64]) -> CalcResult {
    CalcResult::default()
}

pub fn avg(_values: &[f64]) -> CalcResult {
    CalcResult::default()
}

pub fn median(_values: &[f64]) -> CalcResult {
    CalcResult::default()
}

pub fn min(_values: &[f64]) -> CalcResult {
    CalcResult::default()
}

pub fn max(_values: &[f64]) -> CalcResult {
    CalcResult::default()
}

pub fn ratio(_numerator: f64, _denominator: f64) -> CalcResult {
    CalcResult::default()
}

pub fn growth_mom(_series: &[f64]) -> CalcResult {
    CalcResult::default()
}

pub fn growth_yoy(_series: &[f64], _season: usize) -> CalcResult {
    CalcResult::default()
}

pub fn linear_regression(_series: &[f64]) -> CalcResult {
    CalcResult::default()
}

pub fn moving_average(_series: &[f64], _window: usize) -> CalcResult {
    CalcResult::default()
}

pub fn holt_winters(_series: &[f64], _season: usize, _horizon: usize) -> CalcResult {
    CalcResult::default()
}

pub fn column(_table: &Table, _name: &str, _range: Option<&str>) -> Result<Vec<f64>, String> {
    Ok(Vec::new())
}

pub fn run(_table: &Table, _request: &Request) -> Result<CalcResult, String> {
    Ok(CalcResult::default())
}

pub fn exact_totals(
    _table: &Table,
    _column: &str,
    _group_column: Option<&str>,
    _range: Option<&str>,
) -> Result<Totals, String> {
    Ok(Totals::default())
}

pub fn reconcile(_debit: &[i128], _credit: &[i128]) -> Reconciliation {
    Reconciliation::default()
}

pub fn narrative_matches(_narrative: &str, _results: &[CalcResult]) -> bool {
    true
}

pub fn consistent(_excel: &[f64], _chart: &[f64], _slide: &[f64]) -> bool {
    false
}
