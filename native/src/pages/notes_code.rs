//! Code blocks in a note: the language rides the block's prefix (` ```sql `), and pasted
//! SQL is detected so a copied query lands as a highlighted code block on its own.

/// The language tag of a code line (` ```sql select… ` → `sql`), when it carries one.
pub fn lang(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("```")?;
    let end = rest.find(' ').unwrap_or(rest.len());
    let tag = rest[..end].trim();
    (!tag.is_empty()).then_some(tag)
}

/// Whether pasted text reads as a SQL query: it starts with a statement keyword and uses
/// the clauses SQL builds with, so prose that merely mentions SELECT stays plain.
pub fn looks_like_sql(text: &str) -> bool {
    let mut trimmed = text.trim();
    while trimmed.starts_with("--") || trimmed.starts_with("/*") {
        let end = if trimmed.starts_with("--") {
            "\n"
        } else {
            "*/"
        };
        let Some((_, rest)) = trimmed.split_once(end) else {
            return false;
        };
        trimmed = rest.trim_start();
    }
    if trimmed.len() < 12 {
        return false;
    }
    let upper = trimmed.to_uppercase();
    let head = upper.split_whitespace().next().unwrap_or_default();
    let starts = matches!(
        head,
        "SELECT"
            | "INSERT"
            | "UPDATE"
            | "DELETE"
            | "WITH"
            | "CREATE"
            | "ALTER"
            | "DROP"
            | "TRUNCATE"
            | "MERGE"
    );
    if !starts {
        return false;
    }
    const CLAUSES: [&str; 10] = [
        " FROM ",
        " WHERE ",
        " VALUES",
        " SET ",
        " JOIN ",
        " GROUP BY",
        " ORDER BY",
        " INTO ",
        " TABLE ",
        " LIMIT ",
    ];
    // A copied query breaks its keywords onto their own lines, and a newline is not the
    // space the clause matcher looks for — flatten whitespace so multiline SQL detects.
    let flat = upper.split_whitespace().collect::<Vec<_>>().join(" ");
    let padded = format!("{flat} ");
    let clauses = CLAUSES
        .iter()
        .filter(|clause| padded.contains(*clause))
        .count();
    if clauses >= 2 {
        return true;
    }
    // One clause alone is weak evidence — prose says "select … from the menu" too — unless
    // the query-shouting convention gives it away: real SQL keeps its keywords uppercase.
    clauses == 1
        && (trimmed.contains('\n')
            || trimmed.split_whitespace().next().is_some_and(|word| {
                word.len() > 1 && word.chars().all(|c| !c.is_ascii_lowercase())
            }))
}

/// Keep a complete query in a Markdown fence. A longer fence protects literal
/// backticks in the query when switching to source view and back.
pub fn sql_block(query: &str) -> String {
    let mut fence = "```".to_owned();
    while query.lines().any(|line| line.trim() == fence) {
        fence.push('`');
    }
    format!("{fence}sql\n{query}\n{fence}")
}

fn sql_fence(line: &str) -> Option<&str> {
    let fence = line
        .strip_suffix("sql")
        .or_else(|| line.strip_suffix("SQL"))?;
    (fence.len() >= 3 && fence.bytes().all(|ch| ch == b'`')).then_some(fence)
}

fn tagged(line: &str) -> bool {
    line.get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("```sql "))
}

/// A duplicate, move or deletion can bring two old per-line queries together.
/// Fence only the second query at that boundary to keep the editor indices stable.
pub fn join_blocks(blocks: &[String]) -> String {
    let mut body = String::new();
    let mut legacy = false;
    for (i, block) in blocks.iter().enumerate() {
        if i > 0 {
            body.push('\n');
        }
        if legacy
            && tagged(block)
            && let Some(sql) = query(block)
        {
            body.push_str(&sql_block(&sql));
            legacy = false;
        } else {
            body.push_str(block);
            legacy = tagged(block);
        }
    }
    body
}

/// Group complete fences and old per-line SQL markers without rewriting the
/// stored body. Older HTML pastes can also be plain, terminated SELECTs.
pub fn blocks(body: &str) -> Vec<String> {
    let lines: Vec<_> = body.split('\n').collect();
    let mut result = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let start = i;
        let line = lines[i];
        i += 1;
        if let Some(fence) = sql_fence(line) {
            if let Some(end) = lines[i..].iter().position(|&row| row == fence) {
                i += end + 1;
            }
        } else if tagged(line) {
            while i < lines.len() && (tagged(lines[i]) || lines[i] == "``` ") {
                i += 1;
            }
        } else if line.trim_start().starts_with("SELECT ") && !line.contains(';') {
            let mut end = i;
            while let Some(&row) = lines.get(end) {
                if row.trim().is_empty()
                    || row.trim_start().starts_with("SELECT ")
                    || row.starts_with("```")
                {
                    break;
                }
                end += 1;
                if row.trim_end().ends_with(';') {
                    let query = lines[start..end].join("\n");
                    if query.contains("\nFROM ") && looks_like_sql(&query) {
                        i = end;
                    }
                    break;
                }
            }
        }
        result.push(lines[start..i].join("\n"));
    }
    result
}

pub fn query(block: &str) -> Option<String> {
    let first = block.split('\n').next()?;
    if let Some(fence) = sql_fence(first) {
        let (_, rest) = block.split_once('\n')?;
        let (sql, end) = rest.rsplit_once('\n').unwrap_or(("", rest));
        return (end == fence && !sql.lines().any(|line| line == fence)).then(|| sql.to_owned());
    }
    if tagged(first) {
        let mut rows = Vec::new();
        for mut row in block.split('\n') {
            if !tagged(row) && row != "``` " {
                return None;
            }
            while tagged(row) {
                row = &row[7..];
            }
            rows.push(if row == "``` " { "" } else { row });
        }
        return Some(rows.join("\n"));
    }
    (block.contains("\nFROM ")
        && block.trim_start().starts_with("SELECT ")
        && block.trim_end().ends_with(';'))
    .then(|| block.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_select_query_is_sql() {
        assert!(looks_like_sql(
            "SELECT id, name FROM users WHERE active = 1"
        ));
        assert!(looks_like_sql(
            "with recent as (select * from orders) select * from recent limit 10"
        ));
    }

    #[test]
    fn a_multiline_query_is_sql() {
        assert!(looks_like_sql(
            "SELECT id, name\nFROM users\nWHERE active = 1"
        ));
    }

    #[test]
    fn prose_mentioning_select_is_not_sql() {
        assert!(!looks_like_sql("select the best option from the menu"));
        assert!(looks_like_sql(
            "select id, name from users where active = 1"
        ));
        assert!(!looks_like_sql("catatan meeting hari ini"));
        assert!(!looks_like_sql("SELECT"));
    }

    #[test]
    fn query_round_trip_keeps_indentation_blank_rows_and_literal_fences() {
        let sql = "-- report\nselect id,  \n\tname\n\nfrom t\n```\n";
        assert!(looks_like_sql(sql));
        let stored = sql_block(sql);
        let body = format!("before\n{stored}\n{stored}\nafter");
        let parts = blocks(&body);
        assert_eq!(parts.len(), 4);
        assert_eq!(query(&parts[1]).as_deref(), Some(sql));
        assert_eq!(parts.join("\n"), body);
    }

    #[test]
    fn adjacent_legacy_queries_keep_distinct_editors() {
        let old = "```sql SELECT id\n```sql FROM tasks;";
        let body = join_blocks(&[old.into(), old.into(), "Next paragraph".into()]);
        let parts = blocks(&body);
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], old);
        assert_eq!(query(&parts[1]), query(old));
        assert_eq!(parts[2], "Next paragraph");
    }

    #[test]
    fn old_pastes_open_as_one_query_without_changing_the_source() {
        for original in [
            "```sql SELECT id,\n```sql ```sql   name\n``` \n```sql FROM tasks;",
            "SELECT id,\n  name\nFROM tasks;",
        ] {
            let body = format!("before\n{original}\nafter");
            let parts = blocks(&body);
            assert_eq!(parts.len(), 3);
            assert!(query(&parts[1]).unwrap().contains("  name"));
            assert_eq!(parts.join("\n"), body);
        }
    }

    #[test]
    fn the_language_tag_parses_back() {
        assert_eq!(lang("```sql SELECT 1"), Some("sql"));
        assert_eq!(lang("``` plain"), None);
        assert_eq!(lang("```rust"), Some("rust"));
        assert_eq!(lang("not code"), None);
    }
}
