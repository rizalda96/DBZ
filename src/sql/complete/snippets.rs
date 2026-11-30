//! Abbreviations that expand to whole statements, and common built-in functions.
//! `$0` marks where the cursor lands after the text goes in.

/// (abbreviation, text, what it is).
pub(super) const SNIPPETS: &[(&str, &str, &str)] = &[
    ("sel", "SELECT * FROM $0", "SELECT * FROM …"),
    ("selw", "SELECT * FROM $0 WHERE ", "SELECT * FROM … WHERE …"),
    ("selc", "SELECT COUNT(*) FROM $0", "SELECT COUNT(*) FROM …"),
    ("seld", "SELECT DISTINCT $0 FROM ", "SELECT DISTINCT … FROM …"),
    ("ins", "INSERT INTO $0 () VALUES ();", "INSERT INTO … VALUES …"),
    ("upd", "UPDATE $0 SET  WHERE ;", "UPDATE … SET … WHERE …"),
    ("del", "DELETE FROM $0 WHERE ;", "DELETE FROM … WHERE …"),
    ("ij", "INNER JOIN $0 ON ", "INNER JOIN … ON …"),
    ("lj", "LEFT JOIN $0 ON ", "LEFT JOIN … ON …"),
    ("rj", "RIGHT JOIN $0 ON ", "RIGHT JOIN … ON …"),
    ("gb", "GROUP BY $0", "GROUP BY …"),
    ("ob", "ORDER BY $0", "ORDER BY …"),
    ("hav", "HAVING $0", "HAVING …"),
    ("cte", "WITH $0 AS (\n    SELECT \n)\nSELECT * FROM ", "WITH … AS (…) SELECT …"),
    ("case", "CASE WHEN $0 THEN  ELSE  END", "CASE WHEN … THEN … END"),
    ("ct", "CREATE TABLE $0 (\n    id INT PRIMARY KEY\n);", "CREATE TABLE …"),
    ("ci", "CREATE INDEX $0 ON  ();", "CREATE INDEX … ON …"),
    ("at", "ALTER TABLE $0 ADD ;", "ALTER TABLE … ADD …"),
    ("dt", "DROP TABLE $0;", "DROP TABLE …"),
];

/// Functions every supported server has.
pub(super) const BUILTIN_FUNCTIONS: &[&str] = &[
    "COUNT", "SUM", "AVG", "MIN", "MAX", "COALESCE", "NULLIF", "CAST", "LOWER", "UPPER", "TRIM", "LENGTH", "SUBSTRING", "CONCAT", "REPLACE", "ROUND", "ABS", "FLOOR",
    "CEILING", "NOW", "CURRENT_DATE", "CURRENT_TIMESTAMP", "ROW_NUMBER", "RANK", "DENSE_RANK", "LAG", "LEAD",
];
