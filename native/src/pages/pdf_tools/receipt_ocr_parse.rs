//! Strict local OCR extraction. Unknown layouts and uncertain fields stay a review hold.
use chrono::NaiveDate;
use std::collections::HashSet;

const HEADER: &str =
    "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext";
pub(super) const MAX_OUTPUT: usize = 128 * 1024;
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Item {
    pub name: String,
    pub quantity: u64,
    pub unit: u64,
    pub total: u64,
}
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Receipt {
    pub merchant: String,
    pub date: NaiveDate,
    pub items: Vec<Item>,
    pub total: u64,
}
pub(super) struct Preview {
    pub raw: Vec<String>,
    pub receipt: Option<Receipt>,
}

/// Never infer a total, omit an unknown line, or accept low confidence fields.
/// This intentionally recognizes only the documented simple Indonesian receipt layout.
fn receipt(lines: &[String]) -> Option<Receipt> {
    if !(4..=22).contains(&lines.len()) {
        return None;
    }
    let merchant = lines.first()?.clone();
    if merchant.len() > 100
        || !merchant.chars().any(char::is_alphabetic)
        || merchant.to_uppercase().starts_with("TOTAL")
        || merchant.to_uppercase().starts_with("TANGGAL")
    {
        return None;
    }
    let date = lines.get(1)?.strip_prefix("TANGGAL ")?;
    if date.len() != 10
        || !date.bytes().enumerate().all(|(i, b)| {
            if i == 2 || i == 5 {
                b == b'/'
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return None;
    }
    let date = NaiveDate::parse_from_str(date, "%d/%m/%Y").ok()?;
    let money = |s: &str| -> Option<u64> {
        if s.is_empty() || s.len() > 12 || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse().ok()
    };
    let total = money(lines.last()?.strip_prefix("TOTAL ")?)?;
    let mut items = Vec::new();
    let mut sum = 0u64;
    for line in &lines[2..lines.len() - 1] {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 5
            || parts[parts.len() - 3] != "X"
            || line.to_uppercase().starts_with("TOTAL")
            || line.to_uppercase().starts_with("SUBTOTAL")
        {
            return None;
        }
        let n = parts.len();
        let name = parts[..n - 4].join(" ");
        if name.len() > 100 || !name.chars().any(char::is_alphabetic) {
            return None;
        }
        let quantity = money(parts[n - 4])?;
        let unit = money(parts[n - 2])?;
        let item_total = money(parts[n - 1])?;
        if quantity == 0 || quantity.checked_mul(unit)? != item_total {
            return None;
        }
        sum = sum.checked_add(item_total)?;
        items.push(Item {
            name,
            quantity,
            unit,
            total: item_total,
        });
    }
    (sum == total && !items.is_empty()).then_some(Receipt {
        merchant,
        date,
        items,
        total,
    })
}

pub(super) fn parse(bytes: &[u8], width: u32, height: u32) -> Result<Preview, ()> {
    if bytes.len() > MAX_OUTPUT || width == 0 || height == 0 {
        return Err(());
    }
    let words = std::str::from_utf8(bytes).map_err(|_| ())?;
    let mut rows = words.lines();
    if rows.next() != Some(HEADER) {
        return Err(());
    }
    let mut raw = Vec::<String>::new();
    let mut last = None;
    let mut seen = HashSet::new();
    let mut hierarchy = HashSet::new();
    let mut certain = true;
    let mut word_count = 0usize;
    for (index, row) in rows.enumerate() {
        if index >= 4096 {
            return Err(());
        }
        let fields: Vec<&str> = row.split('\t').collect();
        if fields.len() != 12 || row.chars().any(|c| (c.is_control() && c != '\t') || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200b}' | '\u{200e}' | '\u{200f}')) {
            return Err(());
        }
        let mut numbers = [0u32; 10];
        for (out, value) in numbers.iter_mut().zip(&fields[..10]) {
            if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(());
            }
            *out = value.parse().map_err(|_| ())?;
        }
        let [level, page, block, para, line, word, left, top, w, h] = numbers;
        if !(1..=5).contains(&level)
            || page != 1
            || w == 0
            || h == 0
            || left.checked_add(w).filter(|x| *x <= width).is_none()
            || top.checked_add(h).filter(|y| *y <= height).is_none()
        {
            return Err(());
        }
        let conf: f32 = fields[10].parse().map_err(|_| ())?;
        if level != 5 {
            let id = (block, para, line);
            let valid = match level {
                1 => index == 0 && id == (0, 0, 0),
                2 => block > 0 && para == 0 && line == 0 && hierarchy.contains(&(0, 0, 0)),
                3 => block > 0 && para > 0 && line == 0 && hierarchy.contains(&(block, 0, 0)),
                4 => block > 0 && para > 0 && line > 0 && hierarchy.contains(&(block, para, 0)),
                _ => false,
            };
            if !valid
                || word != 0
                || conf != -1.0
                || !fields[11].is_empty()
                || !hierarchy.insert(id)
            {
                return Err(());
            }
            continue;
        }
        if block == 0
            || para == 0
            || line == 0
            || word == 0
            || !conf.is_finite()
            || !(0.0..=100.0).contains(&conf)
        {
            return Err(());
        }
        let value = fields[11];
        if value.is_empty() || value.len() > 200 || value.trim() != value {
            return Err(());
        }
        let key = (block, para, line);
        word_count += 1;
        if word_count > 500 || !hierarchy.contains(&key) || !seen.insert((key, word)) {
            return Err(());
        }
        if conf < 80.0 {
            certain = false;
        }
        if last != Some(key) {
            if word != 1 || last.is_some_and(|old| key <= old) || raw.len() >= 60 {
                return Err(());
            }
            raw.push(value.to_owned());
            last = Some(key);
        } else {
            // TSV word ids are contiguous within their line.
            if word < 2 || !seen.contains(&(key, word - 1)) {
                return Err(());
            }
            let text = raw.last_mut().ok_or(())?;
            text.push(' ');
            text.push_str(value);
            if text.len() > 500 {
                return Err(());
            }
        }
    }
    if !hierarchy.contains(&(0, 0, 0)) {
        return Err(());
    }
    let receipt = certain.then(|| receipt(&raw)).flatten();
    Ok(Preview { raw, receipt })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(lines: &[&str], conf: &str) -> Vec<u8> {
        let mut t = format!("{HEADER}\n1\t1\t0\t0\t0\t0\t0\t0\t800\t510\t-1\t\n");
        t.push_str(
            "2\t1\t1\t0\t0\t0\t0\t0\t800\t510\t-1\t\n3\t1\t1\t1\t0\t0\t0\t0\t800\t510\t-1\t\n",
        );
        for (line, values) in lines.iter().enumerate() {
            t.push_str(&format!(
                "4\t1\t1\t1\t{}\t0\t0\t0\t800\t510\t-1\t\n",
                line + 1
            ));
            for (word, val) in values.split_whitespace().enumerate() {
                t.push_str(&format!(
                    "5\t1\t1\t1\t{}\t{}\t10\t10\t10\t10\t{conf}\t{val}\n",
                    line + 1,
                    word + 1
                ));
            }
        }
        t.into_bytes()
    }
    #[test]
    fn exact_receipt_grammar_and_arithmetic_or_hold() {
        let lines = [
            "TOKO MATERIAL DEMO",
            "TANGGAL 30/12/2026",
            "SEMEN 2 X 50000 100000",
            "PASIR 1 X 25000 25000",
            "TOTAL 125000",
        ];
        let p = parse(&fixture(&lines, "97.0"), 800, 510).unwrap();
        let r = p.receipt.unwrap();
        assert_eq!(r.total, 125000);
        assert_eq!(r.items[0].total, 100000);
        assert_eq!(r.date.to_string(), "2026-12-30");
        for bad in [
            vec![lines[0], lines[1], lines[2], lines[3]],
            vec![lines[0], lines[1], lines[2], "TOTAL 999", lines[4]],
            vec![
                lines[0],
                lines[1],
                "SEMEN 2 X 50000 99999",
                lines[3],
                lines[4],
            ],
            vec![lines[0], "TANGGAL 31/02/2026", lines[2], lines[3], lines[4]],
            vec![lines[0], lines[1], lines[2], lines[3], "TOTAL 125001"],
        ] {
            assert!(
                parse(&fixture(&bad, "97.0"), 800, 510)
                    .unwrap()
                    .receipt
                    .is_none()
            );
        }
        assert!(
            parse(&fixture(&lines, "59.0"), 800, 510)
                .unwrap()
                .receipt
                .is_none()
        );
    }
    #[test]
    fn malformed_or_non_tsv_not_a_preview() {
        assert!(parse(b"TOTAL 125000\n", 800, 510).is_err());
        assert!(parse(&fixture(&["TOTAL 125000"], "NaN"), 800, 510).is_err());
        assert!(parse(&fixture(&["TOTAL 125000"], "97"), 1, 1).is_err());
        assert!(parse(&vec![b'x'; MAX_OUTPUT + 1], 800, 510).is_err());
    }
}
