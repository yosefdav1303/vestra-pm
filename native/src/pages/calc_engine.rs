//! Local deterministic calculation and forecasting engine (#371).
//!
//! Pure functions over numbers and tables: no file is written and no code from the
//! LLM is run. The LLM only names an operation and column/range references
//! (`run`). Every result carries its method, and an Excel formula where one exists,
//! so Excel (#370), charts/PPTX (#369) and the narrative quote the same numbers.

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

/// Fixed Holt-Winters smoothing parameters (no optimizer, so the result is deterministic).
pub const HW_ALPHA: f64 = 0.5;
pub const HW_BETA: f64 = 0.1;
pub const HW_GAMMA: f64 = 0.3;

fn result(values: Vec<f64>, method: &str, excel: Option<String>) -> CalcResult {
    CalcResult {
        values,
        method: method.to_owned(),
        excel_formula: excel,
        params: Vec::new(),
    }
}

/// Reads a number, also when written as Indonesian text: "Rp 28.000.000", "1.234,5".
pub fn parse_number(text: &str) -> Option<f64> {
    let mut s: String = text.trim().trim_start_matches("Rp").trim().replace(' ', "");
    if s.is_empty() {
        return None;
    }
    let negative = s.starts_with('-');
    if negative {
        s.remove(0);
    }
    let digits_groups = |parts: &[&str]| {
        parts[0].len() <= 3
            && !parts[0].is_empty()
            && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
            && parts[1..].iter().all(|p| p.len() == 3)
    };
    let normalized = if s.contains(',') {
        // Comma is the decimal mark; dots are thousands separators.
        let (int, frac) = s.split_once(',')?;
        let parts: Vec<&str> = int.split('.').collect();
        if !(parts.len() == 1 && parts[0].chars().all(|c| c.is_ascii_digit()) || digits_groups(&parts))
            || !frac.chars().all(|c| c.is_ascii_digit())
        {
            return None;
        }
        format!("{}.{frac}", parts.concat())
    } else if s.contains('.') {
        let parts: Vec<&str> = s.split('.').collect();
        if parts.len() > 2 && digits_groups(&parts) {
            parts.concat()
        } else {
            s.clone()
        }
    } else {
        s.clone()
    };
    let value: f64 = normalized.parse().ok()?;
    value.is_finite().then_some(if negative { -value } else { value })
}

pub fn sum(values: &[f64]) -> CalcResult {
    result(vec![values.iter().sum()], "sum = Σ xᵢ", Some("=SUM(...)".into()))
}

pub fn avg(values: &[f64]) -> CalcResult {
    let v = if values.is_empty() {
        f64::NAN
    } else {
        values.iter().sum::<f64>() / values.len() as f64
    };
    result(vec![v], "average = Σ xᵢ / n", Some("=AVERAGE(...)".into()))
}

pub fn median(values: &[f64]) -> CalcResult {
    let mut s = values.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len();
    let v = if n == 0 {
        f64::NAN
    } else if n % 2 == 1 {
        s[n / 2]
    } else {
        (s[n / 2 - 1] + s[n / 2]) / 2.0
    };
    result(vec![v], "median = middle value of the sorted data", Some("=MEDIAN(...)".into()))
}

pub fn min(values: &[f64]) -> CalcResult {
    let v = values.iter().copied().fold(f64::INFINITY, f64::min);
    result(vec![v], "min", Some("=MIN(...)".into()))
}

pub fn max(values: &[f64]) -> CalcResult {
    let v = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    result(vec![v], "max", Some("=MAX(...)".into()))
}

pub fn ratio(numerator: f64, denominator: f64) -> CalcResult {
    result(vec![numerator / denominator], "ratio = a / b", Some("=a/b".into()))
}

fn growth(series: &[f64], lag: usize) -> Vec<f64> {
    if lag == 0 || series.len() <= lag {
        return Vec::new();
    }
    (lag..series.len())
        .map(|t| (series[t] - series[t - lag]) / series[t - lag])
        .collect()
}

pub fn growth_mom(series: &[f64]) -> CalcResult {
    result(
        growth(series, 1),
        "MoM growth = (xₜ − xₜ₋₁) / xₜ₋₁",
        Some("=(xₜ-xₜ₋₁)/xₜ₋₁".into()),
    )
}

pub fn growth_yoy(series: &[f64], season: usize) -> CalcResult {
    result(
        growth(series, season),
        "YoY growth = (xₜ − xₜ₋ₛ) / xₜ₋ₛ",
        Some("=(xₜ-xₜ₋ₛ)/xₜ₋ₛ".into()),
    )
}

/// Least squares line on x = 0..n-1. values = fitted line is not returned; params hold slope/intercept.
pub fn linear_regression(series: &[f64]) -> CalcResult {
    let n = series.len() as f64;
    let mean_x = (n - 1.0) / 2.0;
    let mean_y = series.iter().sum::<f64>() / n;
    let (mut sxy, mut sxx) = (0.0, 0.0);
    for (i, y) in series.iter().enumerate() {
        let dx = i as f64 - mean_x;
        sxy += dx * (y - mean_y);
        sxx += dx * dx;
    }
    let slope = sxy / sxx;
    let intercept = mean_y - slope * mean_x;
    let mut r = result(
        vec![slope, intercept],
        "linear regression (least squares): y = intercept + slope · x, x = 0..n−1",
        Some("=INTERCEPT(...)+SLOPE(...)*x".into()),
    );
    r.params = vec![("slope".into(), slope), ("intercept".into(), intercept)];
    r
}

pub fn moving_average(series: &[f64], window: usize) -> CalcResult {
    let values = if window == 0 || series.len() < window {
        Vec::new()
    } else {
        (window..=series.len())
            .map(|end| series[end - window..end].iter().sum::<f64>() / window as f64)
            .collect()
    };
    let mut r = result(
        values,
        "moving average = mean of the last w values",
        Some("=AVERAGE(...)".into()),
    );
    r.params = vec![("window".into(), window as f64)];
    r
}

/// Heuristic initial level, trend and additive seasonal indices (Hyndman, as in statsmodels).
fn hw_init(y: &[f64], m: usize) -> Option<(f64, f64, Vec<f64>)> {
    let n = y.len();
    if n < 10 || n < 2 * m || m < 2 {
        return None;
    }
    let min_obs = 10 + 2 * (m / 2);
    if n < min_obs {
        return None;
    }
    let mut k = (5.min(n / m)).max((min_obs as f64 / m as f64).ceil() as usize);
    k = k.min(n / m);
    let len = m * k;
    // Centered moving average of the trend.
    let mut trend = vec![f64::NAN; len];
    if m % 2 == 1 {
        let h = m / 2;
        for (i, t) in trend.iter_mut().enumerate() {
            if i >= h && i + h < len {
                *t = y[i - h..=i + h].iter().sum::<f64>() / m as f64;
            }
        }
    } else {
        let h = m / 2;
        // rolling(m, center=True): window [i-h, i+h-1]; then shift(-1) and rolling(2).
        let mut roll = vec![f64::NAN; len];
        for i in 0..len {
            if i >= h && i + h <= len {
                roll[i] = y[i - h..i + h].iter().sum::<f64>() / m as f64;
            }
        }
        for i in 1..len {
            if roll[i].is_finite() && roll[i - 1].is_finite() {
                trend[i - 1] = (roll[i] + roll[i - 1]) / 2.0;
            }
        }
    }
    let mut sums = vec![0.0; m];
    let mut counts = vec![0usize; m];
    for i in 0..len {
        if trend[i].is_finite() {
            sums[i % m] += y[i] - trend[i];
            counts[i % m] += 1;
        }
    }
    let mut seasonal: Vec<f64> = (0..m).map(|j| sums[j] / counts[j] as f64).collect();
    let mean = seasonal.iter().sum::<f64>() / m as f64;
    for s in &mut seasonal {
        *s -= mean;
    }
    let trend_values: Vec<f64> = trend.iter().copied().filter(|t| t.is_finite()).collect();
    if trend_values.len() < 10 {
        return None;
    }
    // Least squares on the first 10 trend values with x = 1..10.
    let (mut sx, mut sy, mut sxy, mut sxx) = (0.0, 0.0, 0.0, 0.0);
    for (i, t) in trend_values[..10].iter().enumerate() {
        let x = i as f64 + 1.0;
        sx += x;
        sy += t;
        sxy += x * t;
        sxx += x * x;
    }
    let slope = (10.0 * sxy - sx * sy) / (10.0 * sxx - sx * sx);
    let intercept = (sy - slope * sx) / 10.0;
    Some((intercept, slope, seasonal))
}

/// Additive Holt-Winters forecast with fixed alpha/beta/gamma.
pub fn holt_winters(series: &[f64], season: usize, horizon: usize) -> CalcResult {
    let mut r = result(
        Vec::new(),
        "Holt-Winters additive: lₜ = α(yₜ − sₜ₋ₘ) + (1−α)(lₜ₋₁ + bₜ₋₁); bₜ = β(lₜ − lₜ₋₁) + (1−β)bₜ₋₁; sₜ = γ(yₜ − lₜ₋₁ − bₜ₋₁) + (1−γ)sₜ₋ₘ; ŷₙ₊ₕ = lₙ + h·bₙ + sₙ₊ₕ₋ₘ",
        None,
    );
    r.params = vec![
        ("alpha".into(), HW_ALPHA),
        ("beta".into(), HW_BETA),
        ("gamma".into(), HW_GAMMA),
        ("season".into(), season as f64),
    ];
    let Some((mut level, mut trend, initial)) = hw_init(series, season) else {
        return r;
    };
    // Seasonal values by time index: negative indices hold the initial ones.
    let mut seasonal: Vec<f64> = initial;
    for (t, &y) in series.iter().enumerate() {
        let s_old = seasonal[t];
        let new_level = HW_ALPHA * (y - s_old) + (1.0 - HW_ALPHA) * (level + trend);
        let new_trend = HW_BETA * (new_level - level) + (1.0 - HW_BETA) * trend;
        let new_season = HW_GAMMA * (y - level - trend) + (1.0 - HW_GAMMA) * s_old;
        level = new_level;
        trend = new_trend;
        seasonal.push(new_season);
    }
    let n = series.len();
    r.values = (1..=horizon)
        .map(|h| level + h as f64 * trend + seasonal[n - 1 + h % season])
        .collect();
    r
}

fn column_index(table: &Table, name: &str) -> Result<usize, String> {
    table
        .headers
        .iter()
        .position(|h| h == name)
        .ok_or_else(|| format!("Unknown column: {name}"))
}

fn column_letters(letters: &str) -> Option<usize> {
    if letters.is_empty() || !letters.chars().all(|c| c.is_ascii_uppercase()) {
        return None;
    }
    let mut n = 0usize;
    for c in letters.chars() {
        n = n * 26 + (c as usize - 'A' as usize + 1);
    }
    Some(n - 1)
}

/// Parses "B2:B13" into (column index, first sheet row, last sheet row).
fn parse_range(range: &str) -> Option<(usize, usize, usize, usize)> {
    let (a, b) = range.split_once(':')?;
    let split = |s: &str| {
        let at = s.find(|c: char| c.is_ascii_digit())?;
        Some((column_letters(&s[..at])?, s[at..].parse::<usize>().ok()?))
    };
    let (c1, r1) = split(a)?;
    let (c2, r2) = split(b)?;
    (r1 >= 1 && r2 >= r1).then_some((c1, r1, c2, r2))
}

/// Numbers of one column, optionally limited to an Excel range like "B2:B13" (row 1 is the header).
pub fn column(table: &Table, name: &str, range: Option<&str>) -> Result<Vec<f64>, String> {
    let idx = column_index(table, name)?;
    let (from, to) = match range {
        None => (0, table.rows.len()),
        Some(range) => {
            let (c1, r1, c2, r2) = parse_range(range).ok_or_else(|| format!("Bad range: {range}"))?;
            if c1 != idx || c2 != idx {
                return Err(format!("Range {range} is not in column {name}"));
            }
            (r1.saturating_sub(2), (r2 - 1).min(table.rows.len()))
        }
    };
    let mut out = Vec::new();
    for row in &table.rows[from.min(table.rows.len())..to] {
        let text = row.get(idx).map(String::as_str).unwrap_or("");
        if text.trim().is_empty() {
            continue;
        }
        out.push(parse_number(text).ok_or_else(|| format!("Not a number in {name}: {text}"))?);
    }
    Ok(out)
}

/// Exact whole-rupiah value of a cell.
fn exact(text: &str) -> Option<i128> {
    let v = parse_number(text)?;
    (v.fract() == 0.0).then_some(v as i128)
}

/// Excel column letters for a 0-based index.
fn letters(mut idx: usize) -> String {
    let mut s = Vec::new();
    idx += 1;
    while idx > 0 {
        s.push(b'A' + ((idx - 1) % 26) as u8);
        idx = (idx - 1) / 26;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// Subtotals per group and the grand total of a column, exact in whole rupiah.
pub fn exact_totals(
    table: &Table,
    column_name: &str,
    group_column: Option<&str>,
    range: Option<&str>,
) -> Result<Totals, String> {
    let idx = column_index(table, column_name)?;
    let group_idx = group_column.map(|g| column_index(table, g)).transpose()?;
    let (from, to) = match range {
        None => (0, table.rows.len()),
        Some(range) => {
            let (c1, r1, _, r2) = parse_range(range).ok_or_else(|| format!("Bad range: {range}"))?;
            if c1 != idx {
                return Err(format!("Range {range} is not in column {column_name}"));
            }
            (r1.saturating_sub(2), (r2 - 1).min(table.rows.len()))
        }
    };
    let mut totals = Totals::default();
    for row in &table.rows[from.min(table.rows.len())..to] {
        let text = row.get(idx).map(String::as_str).unwrap_or("");
        let value = if text.trim().is_empty() {
            0
        } else {
            exact(text).ok_or_else(|| format!("Not a whole number in {column_name}: {text}"))?
        };
        totals.grand += value;
        if let Some(g) = group_idx {
            let key = row.get(g).cloned().unwrap_or_default();
            match totals.groups.iter_mut().find(|(k, _)| *k == key) {
                Some(entry) => entry.1 += value,
                None => totals.groups.push((key, value)),
            }
        }
    }
    let col = letters(idx);
    let last = to + 1;
    totals.excel_formula = Some(format!("=SUM({col}{}:{col}{last})", from + 2));
    Ok(totals)
}

pub fn reconcile(debit: &[i128], credit: &[i128]) -> Reconciliation {
    let debit: i128 = debit.iter().sum();
    let credit: i128 = credit.iter().sum();
    Reconciliation {
        debit,
        credit,
        balance: debit - credit,
    }
}

/// Runs one request that names an operation and column references. Anything else is refused.
pub fn run(table: &Table, request: &Request) -> Result<CalcResult, String> {
    const OPS: [&str; 12] = [
        "sum",
        "avg",
        "median",
        "min",
        "max",
        "ratio",
        "growth_mom",
        "growth_yoy",
        "linear_regression",
        "moving_average",
        "holt_winters",
        "subtotal",
    ];
    if !OPS.contains(&request.op.as_str()) {
        return Err(format!("Unknown operation: {}", request.op));
    }
    let values = column(table, &request.column, request.range.as_deref())?;
    let season = request.season.unwrap_or(12);
    let mut out = match request.op.as_str() {
        "sum" => sum(&values),
        "avg" => avg(&values),
        "median" => median(&values),
        "min" => min(&values),
        "max" => max(&values),
        "ratio" => {
            let other = request
                .other_column
                .as_deref()
                .ok_or("ratio needs other_column")?;
            let b = column(table, other, None)?;
            ratio(values.iter().sum(), b.iter().sum())
        }
        "growth_mom" => growth_mom(&values),
        "growth_yoy" => growth_yoy(&values, season),
        "linear_regression" => linear_regression(&values),
        "moving_average" => moving_average(&values, request.window.unwrap_or(3)),
        "holt_winters" => holt_winters(&values, season, request.horizon.unwrap_or(12)),
        _ => {
            let totals = exact_totals(
                table,
                &request.column,
                request.group_column.as_deref(),
                request.range.as_deref(),
            )?;
            let mut r = result(
                std::iter::once(totals.grand as f64)
                    .chain(totals.groups.iter().map(|g| g.1 as f64))
                    .collect(),
                "subtotal per group and grand total (exact)",
                totals.excel_formula,
            );
            r.method = format!("{}: {}", r.method, request.group_column.clone().unwrap_or_default());
            r
        }
    };
    // Put the real range into the Excel formula when the caller gave one.
    if let (Some(formula), Some(range)) = (&out.excel_formula, &request.range) {
        out.excel_formula = Some(formula.replace("...", range));
    } else if let Some(formula) = &out.excel_formula {
        if formula.contains("...") {
            let idx = column_index(table, &request.column)?;
            let col = letters(idx);
            out.excel_formula = Some(formula.replace("...", &format!("{col}2:{col}{}", table.rows.len() + 1)));
        }
    }
    Ok(out)
}

/// All numbers in a text, Indonesian or plain format.
fn numbers_in(text: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let start = i;
            while i < chars.len()
                && (chars[i].is_ascii_digit()
                    || ((chars[i] == '.' || chars[i] == ',')
                        && i + 1 < chars.len()
                        && chars[i + 1].is_ascii_digit()))
            {
                i += 1;
            }
            let token: String = chars[start..i].iter().collect();
            if let Some(v) = parse_number(&token) {
                out.push(v);
            }
        } else {
            i += 1;
        }
    }
    out
}

/// True when every number the narrative states as a total is one of the engine's totals.
/// A number counts as a stated total when "total" appears shortly before it.
pub fn narrative_matches(narrative: &str, results: &[CalcResult]) -> bool {
    let lower = narrative.to_ascii_lowercase();
    let allowed: Vec<f64> = results.iter().flat_map(|r| r.values.iter().copied()).collect();
    for (at, _) in lower.match_indices("total") {
        let rest = &narrative[at + "total".len()..];
        // Look at the rest of the sentence only.
        let sentence = rest.split(['\n']).next().unwrap_or(rest);
        let sentence = sentence.split(". ").next().unwrap_or(sentence);
        // The stated total is the amount written with "Rp", else the last number in the sentence.
        let numbers = numbers_in(sentence);
        let stated = match sentence.find("Rp") {
            Some(rp) => numbers_in(&sentence[rp..]).first().copied(),
            None => numbers.last().copied(),
        };
        if let Some(n) = stated {
            // Exact engine value, or that value rounded to whole rupiah.
            if !allowed.iter().any(|a| *a == n || a.round() == n) {
                return false;
            }
        }
    }
    true
}

/// True when the Excel, chart and slide numbers are the same numbers.
pub fn consistent(excel: &[f64], chart: &[f64], slide: &[f64]) -> bool {
    excel == chart && chart == slide
}
