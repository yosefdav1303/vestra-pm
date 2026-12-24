//! Code in a note: a line can carry its own marker (` ```sql `), a block sits between two
//! fences, and pasted SQL is detected so a copied query lands as a coloured block on its own.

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

/// The line after an old paste of a query that carries no marker, when one starts at `start`.
pub fn bare_query(lines: &[&str], start: usize) -> Option<usize> {
    let line = lines[start];
    if !line.trim_start().starts_with("SELECT ") || line.contains(';') {
        return None;
    }
    let mut end = start + 1;
    while let Some(&row) = lines.get(end) {
        if row.trim().is_empty()
            || row.trim_start().starts_with("SELECT ")
            || row.starts_with("```")
        {
            return None;
        }
        end += 1;
        if row.trim_end().ends_with(';') {
            let query = lines[start..end].join("\n");
            return (query.contains("\nFROM ") && looks_like_sql(&query)).then_some(end);
        }
    }
    None
}

/// The backticks of a line that opens a code block: a fence, a language or none, no spaces.
pub fn fence(line: &str) -> Option<&str> {
    let ticks = line.bytes().take_while(|byte| *byte == b'`').count();
    let tag = &line[ticks..];
    let named = tag
        .chars()
        .all(|letter| letter.is_alphanumeric() || matches!(letter, '-' | '_' | '+' | '#' | '.'));
    (ticks >= 3 && named).then_some(&line[..ticks])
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
    fn the_language_tag_parses_back() {
        assert_eq!(lang("```sql SELECT 1"), Some("sql"));
        assert_eq!(lang("``` plain"), None);
        assert_eq!(lang("```rust"), Some("rust"));
        assert_eq!(lang("not code"), None);
    }
}
