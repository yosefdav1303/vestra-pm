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
    let trimmed = text.trim();
    if trimmed.len() < 12 {
        return false;
    }
    let upper = trimmed.to_uppercase();
    let head = upper.split_whitespace().next().unwrap_or_default();
    let starts = matches!(
        head,
        "SELECT" | "INSERT" | "UPDATE" | "DELETE" | "WITH" | "CREATE" | "ALTER" | "DROP"
            | "TRUNCATE" | "MERGE"
    );
    if !starts {
        return false;
    }
    const CLAUSES: [&str; 10] = [
        " FROM ", " WHERE ", " VALUES", " SET ", " JOIN ", " GROUP BY", " ORDER BY", " INTO ",
        " TABLE ", " LIMIT ",
    ];
    // A copied query breaks its keywords onto their own lines, and a newline is not the
    // space the clause matcher looks for — flatten whitespace so multiline SQL detects.
    let flat = upper.split_whitespace().collect::<Vec<_>>().join(" ");
    let padded = format!("{flat} ");
    let clauses = CLAUSES.iter().filter(|clause| padded.contains(*clause)).count();
    if clauses >= 2 {
        return true;
    }
    // One clause alone is weak evidence — prose says "select … from the menu" too — unless
    // the query-shouting convention gives it away: real SQL keeps its keywords uppercase.
    clauses == 1 && trimmed.split_whitespace().next().is_some_and(|word| {
        word.len() > 1 && word.chars().all(|c| !c.is_ascii_lowercase())
    })
}

/// The note lines a pasted SQL query becomes: one highlighted code block per line.
pub fn sql_lines(text: &str) -> Vec<String> {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim_matches('\n')
        .split('\n')
        .map(|line| {
            if line.trim().is_empty() {
                "``` ".to_owned()
            } else {
                format!("```sql {}",line.trim_end())
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_select_query_is_sql() {
        assert!(looks_like_sql("SELECT id, name FROM users WHERE active = 1"));
        assert!(looks_like_sql(
            "with recent as (select * from orders) select * from recent limit 10"
        ));
    }

    #[test]
    fn a_multiline_query_is_sql() {
        assert!(looks_like_sql("SELECT id, name\nFROM users\nWHERE active = 1"));
    }

    #[test]
    fn prose_mentioning_select_is_not_sql() {
        assert!(!looks_like_sql("select the best option from the menu"));
        assert!(looks_like_sql("select id, name from users where active = 1"));
        assert!(!looks_like_sql("catatan meeting hari ini"));
        assert!(!looks_like_sql("SELECT"));
    }

    #[test]
    fn sql_lines_carry_the_language_tag() {
        assert_eq!(
            sql_lines("SELECT 1\nFROM t"),
            vec!["```sql SELECT 1".to_owned(), "```sql FROM t".to_owned()]
        );
    }

    #[test]
    fn the_language_tag_parses_back() {
        assert_eq!(lang("```sql SELECT 1"), Some("sql"));
        assert_eq!(lang("``` plain"), None);
        assert_eq!(lang("```rust"), Some("rust"));
        assert_eq!(lang("not code"), None);
    }
}
