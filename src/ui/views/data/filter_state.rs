//! State of the visual filter without egui: the value dialog of one condition, and the
//! data tab's filter actions (apply, filter by a cell, open and close the dialog).

use super::DataTab;
use crate::domain::{Arity, Condition, Filter, FilterNode, FilterOp};
use crate::sql::filter_sql;
use crate::transfer::ExportSource;
use crate::worker::Req;

/// The values the column already holds, offered in the value dialog.
pub enum Suggestions {
    Loading,
    Ready(Vec<String>),
    Failed(String),
}

/// The value dialog of the condition at `path`.
pub struct ValueEdit {
    pub path: Vec<usize>,
    pub column: String,
    pub op: FilterOp,
    /// The value, the Custom SQL, the From of a range, or a list with one value per line.
    pub text: String,
    /// The To of a range.
    pub text2: String,
    pub search: String,
    pub suggestions: Suggestions,
}

impl ValueEdit {
    pub fn open(path: Vec<usize>, c: &Condition) -> Self {
        let get = |i: usize| c.values.get(i).cloned().unwrap_or_default();
        let text = if c.op.arity() == Arity::List { c.values.join("\n") } else { get(0) };
        ValueEdit { path, column: c.column.clone(), op: c.op, text, text2: get(1), search: String::new(), suggestions: Suggestions::Loading }
    }

    /// The condition's values, as its operator takes them.
    pub fn values(&self) -> Vec<String> {
        match self.op.arity() {
            Arity::None => Vec::new(),
            Arity::One => vec![self.text.clone()],
            Arity::Two => vec![self.text.clone(), self.text2.clone()],
            Arity::List => self.list().map(str::to_string).collect(),
        }
    }

    fn list(&self) -> impl Iterator<Item = &str> {
        self.text.lines().map(str::trim).filter(|l| !l.is_empty())
    }

    pub fn is_picked(&self, v: &str) -> bool {
        match self.op.arity() {
            Arity::List => self.list().any(|l| l == v),
            Arity::Two => self.text == v || self.text2 == v,
            Arity::None | Arity::One => self.text == v,
        }
    }

    /// A click on a suggested value: it becomes the value, joins or leaves the list,
    /// or fills the empty end of a range.
    pub fn pick(&mut self, v: &str) {
        match self.op.arity() {
            Arity::List => {
                let mut items: Vec<String> = self.list().map(str::to_string).collect();
                match items.iter().position(|x| x == v) {
                    Some(at) => {
                        items.remove(at);
                    }
                    None => items.push(v.to_string()),
                }
                self.text = items.join("\n");
            }
            Arity::Two if !self.text.is_empty() && self.text2.is_empty() => self.text2 = v.to_string(),
            Arity::None | Arity::One | Arity::Two => self.text = v.to_string(),
        }
    }

    /// Suggested values containing the search text, any case.
    pub fn shown(&self) -> Vec<String> {
        let Suggestions::Ready(all) = &self.suggestions else { return Vec::new() };
        let needle = self.search.trim().to_lowercase();
        all.iter().filter(|v| needle.is_empty() || v.to_lowercase().contains(&needle)).cloned().collect()
    }
}

impl DataTab {
    /// Uses the filter for the grid from the first page; the caller reloads.
    pub fn apply_filter(&mut self) {
        self.filter_applied = filter_sql(self.dialect(), &self.filter);
        self.offset = 0;
    }

    /// What Export takes from this tab: the rows its applied filter and sort show,
    /// or None when it shows the whole table in the server's order.
    pub fn export_source(&self) -> Option<ExportSource> {
        let filtered = !self.filter_applied.trim().is_empty() || self.order.is_some();
        filtered.then(|| ExportSource::Filtered { filter: self.filter_applied.clone(), order: self.order.clone() })
    }

    /// The WHERE the filter makes, for the preview under it.
    pub fn filter_preview(&self) -> String {
        filter_sql(self.dialect(), &self.filter)
    }

    /// Filters the grid to rows where column `c` equals row `r`'s value.
    pub fn filter_by(&mut self, r: usize, c: usize) {
        let value = self.rows[r].cur[c].clone();
        let mut cond = Condition::new(self.columns[c].clone());
        cond.set_op(if value.is_some() { FilterOp::Eq } else { FilterOp::IsNull });
        cond.values = value.into_iter().collect();
        self.filter = Filter::single(cond);
        self.show_filter = true;
        self.apply_filter();
    }

    /// A new condition on the first column.
    pub fn new_condition(&self) -> FilterNode {
        FilterNode::Cond(Condition::new(self.columns.first().cloned().unwrap_or_default()))
    }

    /// Opens the value dialog of the condition at `path`; returns the request for its
    /// suggested values.
    pub fn open_value_edit(&mut self, path: Vec<usize>) -> Option<Req> {
        let edit = ValueEdit::open(path.clone(), self.filter.condition(&path)?);
        let wants = edit.op != FilterOp::Custom && !edit.column.is_empty();
        let req = wants.then(|| Req::ColumnValues { tab: self.id, db: self.db.clone(), table: self.table.clone(), column: edit.column.clone() });
        self.value_edit = Some(edit);
        req
    }

    /// Closes the value dialog; OK stores its values in the condition.
    pub fn close_value_edit(&mut self, ok: bool) {
        let Some(edit) = self.value_edit.take() else { return };
        if let Some(c) = self.filter.condition_mut(&edit.path).filter(|_| ok) {
            c.values = edit.values();
        }
    }

    /// The suggested values for `column` came back.
    pub fn suggestions_arrived(&mut self, column: &str, result: Result<Vec<String>, String>) {
        let Some(edit) = self.value_edit.as_mut().filter(|e| e.column == column) else { return };
        edit.suggestions = match result {
            Ok(list) => Suggestions::Ready(list),
            Err(e) => Suggestions::Failed(e),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::{Suggestions, ValueEdit};
    use crate::transfer::ExportSource;
    use crate::domain::{Condition, DbKind, FilterOp};
    use crate::ui::views::data::{DataTab, RowState};

    fn edit(op: FilterOp) -> ValueEdit {
        let mut c = Condition::new("city");
        c.set_op(op);
        ValueEdit::open(vec![0], &c)
    }

    #[test]
    fn picking_fills_one_value_a_range_or_a_list() {
        let mut one = edit(FilterOp::Eq);
        one.pick("Bandung");
        assert_eq!(one.values(), ["Bandung"]);
        let mut range = edit(FilterOp::Between);
        range.pick("a");
        range.pick("m");
        assert_eq!(range.values(), ["a", "m"]);
        let mut list = edit(FilterOp::InList);
        list.pick("x");
        list.pick("y");
        list.pick("x");
        assert_eq!(list.values(), ["y"]);
        assert!(list.is_picked("y") && !list.is_picked("x"));
    }

    #[test]
    fn search_narrows_suggestions() {
        let mut e = edit(FilterOp::Eq);
        e.suggestions = Suggestions::Ready(vec!["Jakarta".into(), "Bandung".into()]);
        e.search = "band".into();
        assert_eq!(e.shown(), ["Bandung"]);
    }

    #[test]
    fn filter_by_a_cell_and_the_value_dialog() {
        let mut t = DataTab::new(1, 1, DbKind::PostgreSql, "shop".into(), "users".into());
        t.columns = vec!["id".into(), "city".into()];
        t.rows = vec![RowState::loaded(vec![Some("7".into()), None])];
        t.filter_by(0, 1);
        assert_eq!(t.filter_applied, "\"city\" IS NULL");
        t.filter_by(0, 0);
        assert!(t.open_value_edit(vec![0]).is_some());
        if let Some(e) = t.value_edit.as_mut() {
            e.text = "8".into();
        }
        t.close_value_edit(true);
        t.apply_filter();
        assert_eq!(t.filter_applied, "\"id\" = '8'");
        assert!(matches!(t.export_source(), Some(ExportSource::Filtered { .. })));
        t.filter = Default::default();
        t.apply_filter();
        assert!(t.export_source().is_none());
    }
}
