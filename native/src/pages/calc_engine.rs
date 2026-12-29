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

/// Reads Indonesian numbers: dots separate thousands, comma marks decimals.
/// Also reads currency (Rp, IDR), units (rb, juta, miliar), negatives and percentages.
pub fn parse_number(text: &str) -> Option<f64> {
    let mut s = text.trim().to_lowercase();
    let mut negative = false;
    if s.starts_with('(') && s.ends_with(')') {
        s = s[1..s.len() - 1].trim().to_string();
        negative = true;
    }
    let mut signs = 0;
    let take_sign = |s: &mut String, signs: &mut usize| {
        for p in ["-", "−", "–", "minus"] {
            if let Some(rest) = s.strip_prefix(p) {
                if p == "minus" && !rest.starts_with(char::is_whitespace) {
                    continue;
                }
                *s = rest.trim_start().to_string();
                *signs += 1;
                break;
            }
        }
    };
    take_sign(&mut s, &mut signs);
    for c in ["rp", "idr"] {
        if let Some(rest) = s.strip_prefix(c) {
            s = rest.trim_start().to_string();
            break;
        }
    }
    take_sign(&mut s, &mut signs);
    if signs > 1 {
        return None;
    }
    if signs == 1 {
        if negative {
            return None;
        }
        negative = true;
    }
    for suffix in ["rupiah", "idr"] {
        if let Some(rest) = s.strip_suffix(suffix) {
            s = rest.trim_end().to_string();
            break;
        }
    }
    let mut multiplier = 1.0;
    for (suffix, m) in [
        ("triliun", 1e12),
        ("miliar", 1e9),
        ("milyar", 1e9),
        ("juta", 1e6),
        ("jt", 1e6),
        ("ribu", 1e3),
        ("rb", 1e3),
        ("persen", 0.01),
        ("%", 0.01),
    ] {
        if let Some(rest) = s.strip_suffix(suffix) {
            s = rest.trim_end().to_string();
            multiplier = m;
            break;
        }
    }
    let digits = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
    let mut parts = s.split(',');
    let int = parts.next()?;
    let frac = parts.next();
    if parts.next().is_some() || frac.is_some_and(|f| !digits(f)) {
        return None;
    }
    let whole = if int.contains('.') {
        let groups: Vec<&str> = int.split('.').collect();
        if groups[0].is_empty()
            || groups[0].len() > 3
            || groups[0].starts_with('0')
            || !groups.iter().all(|g| digits(g))
            || groups[1..].iter().any(|g| g.len() != 3)
        {
            return None;
        }
        groups.concat()
    } else if int.is_empty() && frac.is_some() {
        "0".to_string()
    } else if digits(int) {
        int.to_string()
    } else {
        return None;
    };
    let value: f64 = format!("{whole}.{}", frac.unwrap_or("0")).parse().ok()?;
    let value = value * multiplier;
    value
        .is_finite()
        .then_some(if negative { -value } else { value })
}

/// Turns an undefined calculation into a clear error result instead of NaN or infinity.
fn guarded(mut r: CalcResult, valid: bool) -> CalcResult {
    if !valid
        || r.values.is_empty()
        || r.values.iter().any(|v| !v.is_finite())
        || r.params.iter().any(|p| !p.1.is_finite())
    {
        r.values.clear();
        r.params.clear();
        r.excel_formula = None;
        r.method = format!("error: empty or insufficient data, division by zero, or non-finite result; {}", r.method);
    }
    r
}

pub fn sum(values: &[f64]) -> CalcResult {
    let r = (|| {
        result(vec![if values.is_empty() { 0.0 } else { values.iter().sum() }], "sum = Σ xᵢ", Some("=SUM(...)".into()))
    })();
    guarded(r, values.iter().all(|v| v.is_finite()))
}

pub fn avg(values: &[f64]) -> CalcResult {
    let r = (|| {
        let v = if values.is_empty() {
            f64::NAN
        } else {
            values.iter().sum::<f64>() / values.len() as f64
        };
        result(vec![v], "average = Σ xᵢ / n", Some("=AVERAGE(...)".into()))
    })();
    guarded(r, !values.is_empty() && values.iter().all(|v| v.is_finite()))
}

pub fn median(values: &[f64]) -> CalcResult {
    let r = (|| {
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
    })();
    guarded(r, !values.is_empty() && values.iter().all(|v| v.is_finite()))
}

pub fn min(values: &[f64]) -> CalcResult {
    let r = (|| {
        let v = values.iter().copied().fold(f64::INFINITY, f64::min);
        result(vec![v], "min", Some("=MIN(...)".into()))
    })();
    guarded(r, !values.is_empty() && values.iter().all(|v| v.is_finite()))
}

pub fn max(values: &[f64]) -> CalcResult {
    let r = (|| {
        let v = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        result(vec![v], "max", Some("=MAX(...)".into()))
    })();
    guarded(r, !values.is_empty() && values.iter().all(|v| v.is_finite()))
}

pub fn ratio(numerator: f64, denominator: f64) -> CalcResult {
    let r = (|| {
        result(vec![numerator / denominator], "ratio = a / b", Some("=a/b".into()))
    })();
    guarded(r, denominator != 0.0 && numerator.is_finite() && denominator.is_finite())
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
    let r = (|| {
        result(
            growth(series, 1),
            "MoM growth = (xₜ − xₜ₋₁) / xₜ₋₁",
            Some("=(xₜ-xₜ₋₁)/xₜ₋₁".into()),
        )
    })();
    guarded(r, series.len() > 1 && series.iter().all(|v| v.is_finite()))
}

pub fn growth_yoy(series: &[f64], season: usize) -> CalcResult {
    let r = (|| {
        result(
            growth(series, season),
            "YoY growth = (xₜ − xₜ₋ₛ) / xₜ₋ₛ",
            Some("=(xₜ-xₜ₋ₛ)/xₜ₋ₛ".into()),
        )
    })();
    guarded(r, season > 0 && series.len() > season && series.iter().all(|v| v.is_finite()))
}

/// Least squares line on x = 0..n-1. values = fitted line is not returned; params hold slope/intercept.
pub fn linear_regression(series: &[f64]) -> CalcResult {
    let r = (|| {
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
    })();
    guarded(r, series.len() >= 2 && series.iter().all(|v| v.is_finite()))
}

pub fn moving_average(series: &[f64], window: usize) -> CalcResult {
    let r = (|| {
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
    })();
    guarded(r, window > 0 && series.len() >= window && series.iter().all(|v| v.is_finite()))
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
    let r = (|| {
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
    })();
    guarded(r, !series.is_empty() && series.iter().all(|v| v.is_finite()))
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
    if out.method.starts_with("error:") {
        return Err(out.method);
    }
    Ok(out)
}

fn is_sign(c: char) -> bool {
    matches!(c, '-' | '−' | '–')
}

/// Finds numeric expressions in one sentence. Each item is (text, is money, is time context).
fn mentions(sentence: &str) -> Vec<(String, bool, bool)> {
    let c: Vec<char> = sentence.chars().collect();
    let s = |a: usize, b: usize| c[a..b].iter().collect::<String>();
    let mut out = Vec::new();
    let mut covered = vec![false; c.len()];
    let mut i = 0;
    while i < c.len() {
        let starts = c[i].is_ascii_digit()
            || (c[i] == ',' && i + 1 < c.len() && c[i + 1].is_ascii_digit());
        if !starts {
            i += 1;
            continue;
        }
        let begin = i;
        i += 1;
        while i < c.len()
            && (c[i].is_ascii_digit()
                || ((c[i] == '.' || c[i] == ',') && i + 1 < c.len() && c[i + 1].is_ascii_digit()))
        {
            i += 1;
        }
        let end = i;

        // An ISO date such as 2026-12-30 is a time reference, not a value.
        if end - begin == 4
            && i + 6 <= c.len()
            && c[i] == '-'
            && c[i + 3] == '-'
            && [1, 2, 4, 5].iter().all(|k| c[i + k].is_ascii_digit())
        {
            i += 6;
            out.push((s(begin, i), false, true));
            continue;
        }

        let mut l = begin;
        if l > 0 && is_sign(c[l - 1]) && !(l > 1 && c[l - 2].is_ascii_digit()) {
            l -= 1;
        }
        let mut money = false;
        let mut p = l;
        while p > 0 && c[p - 1].is_whitespace() {
            p -= 1;
        }
        for cur in ["rp", "idr"] {
            let n = cur.len();
            if p >= n
                && s(p - n, p).to_lowercase() == cur
                && (p == n || !c[p - n - 1].is_alphanumeric())
            {
                l = p - n;
                money = true;
                break;
            }
        }
        if money {
            let mut q = l;
            while q > 0 && c[q - 1].is_whitespace() {
                q -= 1;
            }
            if q > 0 && is_sign(c[q - 1]) {
                l = q - 1;
            } else if q >= 5
                && s(q - 5, q).to_lowercase() == "minus"
                && (q == 5 || !c[q - 6].is_alphanumeric())
            {
                l = q - 5;
            }
        } else if l == begin {
            let mut q = l;
            while q > 0 && c[q - 1].is_whitespace() {
                q -= 1;
            }
            if q < l
                && q >= 5
                && s(q - 5, q).to_lowercase() == "minus"
                && (q == 5 || !c[q - 6].is_alphanumeric())
            {
                l = q - 5;
            }
        }

        let mut r = end;
        let next_word = |at: usize| -> (usize, String) {
            let mut a = at;
            while a < c.len() && c[a].is_whitespace() {
                a += 1;
            }
            if a < c.len() && c[a] == '%' {
                return (a + 1, "%".into());
            }
            let mut b = a;
            while b < c.len() && c[b].is_alphabetic() {
                b += 1;
            }
            (b, s(a, b).to_lowercase())
        };
        let mut percent = false;
        let mut time = false;
        let (w_end, word) = next_word(r);
        match word.as_str() {
            "triliun" | "miliar" | "milyar" | "juta" | "jt" | "ribu" | "rb" => {
                r = w_end;
                money = true;
                let (e, w) = next_word(r);
                if w == "rupiah" || w == "idr" {
                    r = e;
                }
            }
            "rupiah" | "idr" => {
                r = w_end;
                money = true;
            }
            "%" | "persen" => {
                r = w_end;
                percent = true;
            }
            "bulan" | "hari" | "minggu" | "pekan" | "tahun" | "kuartal" | "triwulan"
            | "semester" | "jam" | "menit" | "months" | "month" | "days" | "day" | "weeks"
            | "years" => time = true,
            _ => {}
        }
        if !money && !percent {
            let token = s(begin, end);
            let mut prev = begin;
            while prev > 0 && c[prev - 1].is_whitespace() {
                prev -= 1;
            }
            let mut ps = prev;
            while ps > 0 && c[ps - 1].is_alphabetic() {
                ps -= 1;
            }
            let before = s(ps, prev).to_lowercase();
            let months = [
                "januari", "februari", "maret", "april", "mei", "juni", "juli", "agustus",
                "september", "oktober", "november", "desember", "tahun", "january", "february",
                "march", "may", "june", "july", "august", "october", "december", "year",
            ];
            let year = token.len() == 4
                && token.parse::<u32>().is_ok_and(|y| (1900..=2100).contains(&y));
            if year || months.contains(&before.as_str()) {
                time = true;
            }
        } else {
            time = false;
        }

        // Accounting negative: (Rp1.200.000).
        if l > 0 && c[l - 1] == '(' && r < c.len() && c[r] == ')' {
            l -= 1;
            r += 1;
        }
        for k in l..r {
            covered[k] = true;
        }
        i = i.max(r);
        out.push((s(l, r), money || percent, time));
    }

    // A currency marker without a readable amount is a finding too.
    let mut j = 0;
    while j < c.len() {
        if c[j].is_alphabetic() {
            let a = j;
            while j < c.len() && c[j].is_alphabetic() {
                j += 1;
            }
            let w = s(a, j).to_lowercase();
            if (w == "rp" || w == "idr") && !covered[a..j].iter().any(|x| *x) {
                // Suffix currency is covered; a word like "dalam IDR" at the end is still unclear.
                out.push((s(a, j), true, false));
            }
        } else {
            j += 1;
        }
    }
    out
}

/// Does the written expression describe the engine value, allowing rounding to what is written?
fn written_match(text: &str, value: f64, engine: f64) -> bool {
    if !engine.is_finite() {
        return false;
    }
    if (engine - value).abs() <= f64::EPSILON * engine.abs().max(value.abs()) * 4.0 {
        return true;
    }
    let lower = text.to_lowercase();
    let numeric: String = lower
        .chars()
        .skip_while(|c| !c.is_ascii_digit() && *c != ',')
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect();
    let decimals = numeric.split_once(',').map_or(0, |(_, f)| f.len()).min(12);
    let mut scale = 1.0;
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphabetic() && c != '%')
        .filter(|w| !w.is_empty())
        .collect();
    // Currency prefixes are attached to digits, but the split above keeps them separate.
    for w in words {
        scale = match w {
            "triliun" => 1e12,
            "miliar" | "milyar" => 1e9,
            "juta" | "jt" => 1e6,
            "ribu" | "rb" => 1e3,
            "%" | "persen" => 0.01,
            _ => scale,
        };
    }
    let factor = 10f64.powi(decimals as i32);
    if scale == 0.01 {
        // A percentage must agree with the engine at the written precision; don't round a tie up.
        return ((engine / scale) - (value / scale)).abs() * factor < 0.5 - 1e-9;
    }
    let rounded = (engine / scale * factor).round();
    let written = (value / scale * factor).round();
    // Rounding: whole rupiah, or the precision explicitly written.
    rounded == written
}

fn sentences(text: &str) -> Vec<String> {
    let c: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    for i in 0..c.len() {
        let ch = c[i];
        let boundary = ch == '\n'
            || ch == ';'
            || ch == '!'
            || ch == '?'
            || (ch == '.' && (i + 1 == c.len() || c[i + 1].is_whitespace()));
        if boundary {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    out.push(cur);
    out
}

/// Every amount in the narrative that is unreadable or differs from the engine results.
pub fn narrative_findings(narrative: &str, results: &[CalcResult]) -> Vec<String> {
    let allowed: Vec<f64> = results.iter().flat_map(|r| r.values.iter().copied()).collect();
    let mut findings = Vec::new();
    for sentence in sentences(narrative) {
        let total = sentence.to_lowercase().contains("total");
        for (text, money, time) in mentions(&sentence) {
            if time {
                continue;
            }
            let parsed = parse_number(&text);
            match parsed {
                None => findings.push(format!("unreadable number: {text}")),
                Some(v) => {
                    if (money || total) && !allowed.iter().any(|a| written_match(&text, v, *a)) {
                        findings.push(format!("number differs from engine: {text}"));
                    }
                }
            }
        }
    }
    findings
}

/// True when every checked number in the narrative agrees with the engine.
pub fn narrative_matches(narrative: &str, results: &[CalcResult]) -> bool {
    narrative_findings(narrative, results).is_empty()
}

/// True when the Excel, chart and slide numbers are the same numbers.
pub fn consistent(excel: &[f64], chart: &[f64], slide: &[f64]) -> bool {
    excel == chart && chart == slide
}
