//! The `Exporter` strategy and the export task.

use super::csv::DelimitedExporter;
use super::html::HtmlExporter;
use super::json::JsonExporter;
use super::xlsx::XlsxExporter;
use super::write_file;
use crate::db::{DbError, Driver};
use crate::domain::ResultSet;
use crate::sql::{filtered_select, insert_row, Dialect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Csv,
    Tsv,
    Json,
    Sql,
    Html,
    Xlsx,
}

/// Which rows go to the file.
#[derive(Clone, Debug)]
pub enum ExportSource {
    /// Every row of the table.
    Table,
    /// The rows a data tab shows with its filter and sort, from every page.
    Filtered { filter: String, order: Option<(String, bool)> },
    /// Rows already fetched (a query's result), written as they are.
    Rows(ResultSet),
}

/// What to export and where. Shared by the dialog and the worker request.
#[derive(Clone, Debug)]
pub struct ExportOptions {
    /// The table read from; for [`ExportSource::Rows`] only the name INSERT statements use.
    pub table: String,
    pub source: ExportSource,
    pub format: ExportFormat,
    pub path: String,
    pub header: bool,
}

/// Turns a result set into the bytes of one file format (text, or a workbook).
pub trait Exporter {
    fn render(&self, table: &str, rs: &ResultSet, header: bool, dialect: &dyn Dialect) -> Result<Vec<u8>, DbError>;
}

struct SqlExporter;

impl Exporter for SqlExporter {
    fn render(&self, table: &str, rs: &ResultSet, _header: bool, dialect: &dyn Dialect) -> Result<Vec<u8>, DbError> {
        let text: String = rs.rows.iter().map(|r| format!("{};\n", insert_row(dialect, table, &rs.columns, r))).collect();
        Ok(text.into_bytes())
    }
}

static CSV: DelimitedExporter = DelimitedExporter::CSV;
static TSV: DelimitedExporter = DelimitedExporter::TSV;

impl ExportFormat {
    pub const ALL: [ExportFormat; 6] = [ExportFormat::Csv, ExportFormat::Tsv, ExportFormat::Xlsx, ExportFormat::Json, ExportFormat::Sql, ExportFormat::Html];

    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Csv => "CSV file (*.csv)",
            ExportFormat::Tsv => "Text file, tab separated (*.txt)",
            ExportFormat::Json => "JSON file (*.json)",
            ExportFormat::Sql => "SQL script (*.sql)",
            ExportFormat::Html => "HTML table (*.html)",
            ExportFormat::Xlsx => "Excel workbook (*.xlsx)",
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            ExportFormat::Csv => "csv",
            ExportFormat::Tsv => "txt",
            ExportFormat::Json => "json",
            ExportFormat::Sql => "sql",
            ExportFormat::Html => "html",
            ExportFormat::Xlsx => "xlsx",
        }
    }

    /// The one place that picks an exporter for a format.
    pub fn exporter(self) -> &'static dyn Exporter {
        match self {
            ExportFormat::Csv => &CSV,
            ExportFormat::Tsv => &TSV,
            ExportFormat::Json => &JsonExporter,
            ExportFormat::Sql => &SqlExporter,
            ExportFormat::Html => &HtmlExporter,
            ExportFormat::Xlsx => &XlsxExporter,
        }
    }
}

impl ExportOptions {
    /// What is exported, for messages: "orders", "orders (filtered)", "the query result".
    pub fn subject(&self) -> String {
        match &self.source {
            ExportSource::Table => self.table.clone(),
            ExportSource::Filtered { .. } => format!("{} (filtered)", self.table),
            ExportSource::Rows(_) => "the query result".into(),
        }
    }
}

/// Writes the rows `opts.source` names to a file.
pub fn export(driver: &mut dyn Driver, db: &str, opts: &ExportOptions) -> Result<String, DbError> {
    let dialect = driver.dialect();
    let fetched;
    let rs = match &opts.source {
        ExportSource::Rows(rs) => rs,
        ExportSource::Table => {
            fetched = driver.first_set(db, &filtered_select(dialect, &opts.table, "", None))?;
            &fetched
        }
        ExportSource::Filtered { filter, order } => {
            fetched = driver.first_set(db, &filtered_select(dialect, &opts.table, filter, order.as_ref()))?;
            &fetched
        }
    };
    let bytes = opts.format.exporter().render(&opts.table, rs, opts.header, dialect)?;
    write_file(&opts.path, bytes)?;
    Ok(format!("Exported {} record(s) of {} to {}", rs.rows.len(), opts.subject(), opts.path))
}
