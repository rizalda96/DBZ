//! The data tab's visual filter: conditions joined by AND/OR, nested in groups
//! (parentheses). Pure data; `sql::filter_sql` turns it into a WHERE condition.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Contains,
    ContainsCi,
    NotContains,
    NotContainsCi,
    BeginsWith,
    NotBeginsWith,
    EndsWith,
    NotEndsWith,
    IsNull,
    IsNotNull,
    IsEmpty,
    IsNotEmpty,
    Between,
    NotBetween,
    InList,
    NotInList,
    /// The value is a SQL condition written by the user, used as it is.
    Custom,
}

/// How many values an operator takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arity {
    None,
    One,
    Two,
    List,
}

impl FilterOp {
    pub const ALL: [FilterOp; 23] = [
        FilterOp::Eq,
        FilterOp::Ne,
        FilterOp::Lt,
        FilterOp::Le,
        FilterOp::Gt,
        FilterOp::Ge,
        FilterOp::Contains,
        FilterOp::ContainsCi,
        FilterOp::NotContains,
        FilterOp::NotContainsCi,
        FilterOp::BeginsWith,
        FilterOp::NotBeginsWith,
        FilterOp::EndsWith,
        FilterOp::NotEndsWith,
        FilterOp::IsNull,
        FilterOp::IsNotNull,
        FilterOp::IsEmpty,
        FilterOp::IsNotEmpty,
        FilterOp::Between,
        FilterOp::NotBetween,
        FilterOp::InList,
        FilterOp::NotInList,
        FilterOp::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FilterOp::Eq => "=",
            FilterOp::Ne => "!=",
            FilterOp::Lt => "<",
            FilterOp::Le => "<=",
            FilterOp::Gt => ">",
            FilterOp::Ge => ">=",
            FilterOp::Contains => "contains",
            FilterOp::ContainsCi => "contains (case insensitive)",
            FilterOp::NotContains => "does not contain",
            FilterOp::NotContainsCi => "does not contain (case insensitive)",
            FilterOp::BeginsWith => "begins with",
            FilterOp::NotBeginsWith => "does not begin with",
            FilterOp::EndsWith => "ends with",
            FilterOp::NotEndsWith => "does not end with",
            FilterOp::IsNull => "is null",
            FilterOp::IsNotNull => "is not null",
            FilterOp::IsEmpty => "is empty",
            FilterOp::IsNotEmpty => "is not empty",
            FilterOp::Between => "is between",
            FilterOp::NotBetween => "is not between",
            FilterOp::InList => "is in list",
            FilterOp::NotInList => "is not in list",
            FilterOp::Custom => "[Custom]",
        }
    }

    pub fn arity(self) -> Arity {
        match self {
            FilterOp::IsNull | FilterOp::IsNotNull | FilterOp::IsEmpty | FilterOp::IsNotEmpty => Arity::None,
            FilterOp::Between | FilterOp::NotBetween => Arity::Two,
            FilterOp::InList | FilterOp::NotInList => Arity::List,
            _ => Arity::One,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Joiner {
    #[default]
    And,
    Or,
}

impl Joiner {
    pub fn label(self) -> &'static str {
        match self {
            Joiner::And => "and",
            Joiner::Or => "or",
        }
    }

    pub fn toggled(self) -> Joiner {
        match self {
            Joiner::And => Joiner::Or,
            Joiner::Or => Joiner::And,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    pub column: String,
    pub op: FilterOp,
    /// Empty until the user sets a value (shown as `<?>`); the condition is left out of
    /// the WHERE until then. Between takes two, a list any number, Custom one: the SQL.
    pub values: Vec<String>,
}

impl Condition {
    pub fn new(column: impl Into<String>) -> Self {
        Condition { column: column.into(), op: FilterOp::Eq, values: Vec::new() }
    }

    /// Changes the operator, keeping the values the new one can still use.
    pub fn set_op(&mut self, op: FilterOp) {
        if (op == FilterOp::Custom) != (self.op == FilterOp::Custom) {
            self.values.clear();
        }
        let keep = match op.arity() {
            Arity::None => 0,
            Arity::One => 1,
            Arity::Two => 2,
            Arity::List => usize::MAX,
        };
        self.values.truncate(keep);
        self.op = op;
    }

    /// Has everything its operator needs.
    pub fn is_complete(&self) -> bool {
        let values = match self.op.arity() {
            Arity::None => true,
            Arity::One => self.values.len() == 1,
            Arity::Two => self.values.len() == 2,
            Arity::List => !self.values.is_empty(),
        };
        values && (self.op == FilterOp::Custom || !self.column.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum FilterNode {
    Cond(Condition),
    /// Entries in parentheses.
    Group(Vec<FilterEntry>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FilterEntry {
    /// Unticked entries are kept but left out of the WHERE.
    pub enabled: bool,
    /// How it joins the entry before it; unused on the first entry of a list.
    pub joiner: Joiner,
    pub node: FilterNode,
}

impl FilterEntry {
    pub fn new(node: FilterNode) -> Self {
        FilterEntry { enabled: true, joiner: Joiner::And, node }
    }
}

/// The whole filter. An entry is addressed by its path: its index in the top list,
/// then its index inside each group on the way down.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    pub entries: Vec<FilterEntry>,
}

impl Filter {
    /// A filter of one condition ("Filter by this value").
    pub fn single(cond: Condition) -> Self {
        Filter { entries: vec![FilterEntry::new(FilterNode::Cond(cond))] }
    }

    pub fn entry_mut(&mut self, path: &[usize]) -> Option<&mut FilterEntry> {
        let (last, group) = path.split_last()?;
        list_mut(&mut self.entries, group)?.get_mut(*last)
    }

    /// The condition at `path`, when it is one.
    pub fn condition(&self, path: &[usize]) -> Option<&Condition> {
        let (first, rest) = path.split_first()?;
        let mut entry = self.entries.get(*first)?;
        for i in rest {
            let FilterNode::Group(items) = &entry.node else { return None };
            entry = items.get(*i)?;
        }
        match &entry.node {
            FilterNode::Cond(c) => Some(c),
            FilterNode::Group(_) => None,
        }
    }

    pub fn condition_mut(&mut self, path: &[usize]) -> Option<&mut Condition> {
        match &mut self.entry_mut(path)?.node {
            FilterNode::Cond(c) => Some(c),
            FilterNode::Group(_) => None,
        }
    }

    /// Puts `node` at position `at` of the group at `group` (the top list when empty).
    pub fn insert(&mut self, group: &[usize], at: usize, node: FilterNode) {
        if let Some(list) = list_mut(&mut self.entries, group) {
            let at = at.min(list.len());
            list.insert(at, FilterEntry::new(node));
        }
    }

    /// Puts `node` right after the entry at `path`, in the same list.
    pub fn insert_after(&mut self, path: &[usize], node: FilterNode) {
        match path.split_last() {
            Some((last, group)) => self.insert(group, last + 1, node),
            None => self.insert(&[], self.entries.len(), node),
        }
    }

    pub fn remove(&mut self, path: &[usize]) {
        let Some((last, group)) = path.split_last() else { return };
        if let Some(list) = list_mut(&mut self.entries, group).filter(|l| *last < l.len()) {
            list.remove(*last);
        }
    }
}

/// The entries of the group at `group`; the top list when it is empty.
fn list_mut<'a>(entries: &'a mut Vec<FilterEntry>, group: &[usize]) -> Option<&'a mut Vec<FilterEntry>> {
    let Some((first, rest)) = group.split_first() else { return Some(entries) };
    match &mut entries.get_mut(*first)?.node {
        FilterNode::Group(items) => list_mut(items, rest),
        FilterNode::Cond(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Condition, Filter, FilterNode, FilterOp, Joiner};

    fn cond(col: &str) -> FilterNode {
        FilterNode::Cond(Condition::new(col))
    }

    #[test]
    fn insert_after_and_into_groups() {
        let mut f = Filter::default();
        f.insert_after(&[], cond("a"));
        f.insert_after(&[0], FilterNode::Group(vec![]));
        f.insert(&[1], 0, cond("b"));
        f.insert_after(&[1, 0], cond("c"));
        f.insert_after(&[1], cond("d"));
        assert_eq!(f.condition(&[0]).map(|c| c.column.as_str()), Some("a"));
        assert_eq!(f.condition(&[1, 1]).map(|c| c.column.as_str()), Some("c"));
        assert_eq!(f.condition(&[2]).map(|c| c.column.as_str()), Some("d"));
        assert!(f.condition(&[1]).is_none());
        f.remove(&[1, 0]);
        assert_eq!(f.condition(&[1, 0]).map(|c| c.column.as_str()), Some("c"));
    }

    #[test]
    fn a_condition_needs_the_values_of_its_operator() {
        let mut c = Condition::new("age");
        assert!(!c.is_complete());
        c.op = FilterOp::IsNull;
        assert!(c.is_complete());
        c.op = FilterOp::Between;
        c.values = vec!["1".into()];
        assert!(!c.is_complete());
        c.values.push("9".into());
        assert!(c.is_complete());
        assert_eq!(Joiner::And.toggled(), Joiner::Or);
    }

    #[test]
    fn changing_the_operator_keeps_the_values_that_still_fit() {
        let mut c = Condition { column: "a".into(), op: FilterOp::InList, values: vec!["1".into(), "2".into(), "3".into()] };
        c.set_op(FilterOp::Between);
        assert_eq!(c.values, ["1", "2"]);
        c.set_op(FilterOp::Eq);
        assert_eq!(c.values, ["1"]);
        c.set_op(FilterOp::Custom);
        assert!(c.values.is_empty());
    }
}
