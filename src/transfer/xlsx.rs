//! An Excel workbook (.xlsx): one sheet named after the table, a bold frozen title row,
//! numbers as numbers and everything else as text.

use rust_xlsxwriter::{Format, Workbook, Worksheet, XlsxError};

use super::Exporter;
use crate::db::DbError;
use crate::domain::ResultSet;
use crate::sql::Dialect;

/// Longest text one Excel cell holds.
const MAX_CELL_CHARS: usize = 32_767;
/// Longest sheet name Excel allows.
const MAX_SHEET_NAME: usize = 31;
/// Digits a double keeps exactly; longer numbers (ids, card numbers) stay text.
const MAX_DIGITS: usize = 15;

pub(super) struct XlsxExporter;

impl Exporter for XlsxExporter {
    fn render(&self, table: &str, rs: &ResultSet, header: bool, _dialect: &dyn Dialect) -> Result<Vec<u8>, DbError> {
        workbook(table, rs, header).map_err(|e| DbError::Io(format!("Could not build the Excel file: {}", e)))
    }
}

fn workbook(table: &str, rs: &ResultSet, header: bool) -> Result<Vec<u8>, XlsxError> {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.set_name(sheet_name(table))?;
    let mut row = 0;
    if header {
        let bold = Format::new().set_bold();
        for (c, name) in rs.columns.iter().enumerate() {
            sheet.write_string_with_format(0, column(c)?, clip(name), &bold)?;
        }
        sheet.set_freeze_panes(1, 0)?;
        row = 1;
    }
    for r in &rs.rows {
        write_row(sheet, row, r)?;
        row += 1;
    }
    sheet.autofit();
    book.save_to_buffer()
}

fn write_row(sheet: &mut Worksheet, row: u32, cells: &[Option<String>]) -> Result<(), XlsxError> {
    for (c, cell) in cells.iter().enumerate() {
        let Some(text) = cell else { continue };
        match as_number(text) {
            Some(n) => sheet.write_number(row, column(c)?, n)?,
            None => sheet.write_string(row, column(c)?, clip(text))?,
        };
    }
    Ok(())
}

fn column(c: usize) -> Result<u16, XlsxError> {
    u16::try_from(c).map_err(|_| XlsxError::ParameterError(format!("column {} is past Excel's last column", c + 1)))
}

/// `text` as a number when it is written like one and nothing is lost: no leading
/// zeros ("007"), no exponent or spaces, at most 15 digits.
fn as_number(text: &str) -> Option<f64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (int, frac) = digits.split_once('.').unwrap_or((digits, ""));
    let plain = !int.is_empty() && int.bytes().all(|b| b.is_ascii_digit()) && frac.bytes().all(|b| b.is_ascii_digit());
    let leading_zero = int.len() > 1 && int.starts_with('0');
    if !plain || leading_zero || digits.ends_with('.') || int.len() + frac.len() > MAX_DIGITS {
        return None;
    }
    text.parse().ok()
}

fn clip(text: &str) -> &str {
    match text.char_indices().nth(MAX_CELL_CHARS) {
        Some((at, _)) => &text[..at],
        None => text,
    }
}

/// The table name without the characters Excel refuses, at most 31 characters.
fn sheet_name(table: &str) -> String {
    let name: String = table.chars().filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\')).take(MAX_SHEET_NAME).collect();
    let name = name.trim_matches('\'').to_string();
    if name.is_empty() { "Sheet1".into() } else { name }
}

#[cfg(test)]
mod tests {
    use super::{as_number, sheet_name, XlsxExporter};
    use crate::domain::ResultSet;
    use crate::sql::PgDialect;
    use crate::transfer::Exporter;

    #[test]
    fn only_plain_numbers_become_numbers() {
        assert_eq!(as_number("42"), Some(42.0));
        assert_eq!(as_number("-3.5"), Some(-3.5));
        assert_eq!(as_number("0.25"), Some(0.25));
        for text in ["007", "1e5", "12.", "", "-", "1 000", "4111111111111111", "ac788e5a"] {
            assert_eq!(as_number(text), None, "{text}");
        }
    }

    #[test]
    fn sheet_names_follow_excel_rules() {
        assert_eq!(sheet_name("public.orders[2024]"), "public.orders2024");
        assert_eq!(sheet_name("a_table_name_that_is_far_too_long_for_excel").chars().count(), 31);
        assert_eq!(sheet_name("???"), "Sheet1");
    }

    #[test]
    fn renders_a_zip_workbook() {
        let rs = ResultSet { columns: vec!["id".into(), "name".into()], rows: vec![vec![Some("1".into()), None]], has_rows: true, ..Default::default() };
        let bytes = XlsxExporter.render("users", &rs, true, &PgDialect).expect("workbook");
        assert!(bytes.starts_with(b"PK"));
    }
}
