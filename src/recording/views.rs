//! Views used by a query. Servers do not report them (a view is merged into the query
//! that uses it), so a query that names a view of its database gets a View event.

use std::collections::HashMap;

use crate::domain::{ActivityEvent, EventKind};

/// `events` with a View event after each query that names a view of its database
/// (`views`: database → view names), once per view.
pub fn tag_views(events: Vec<ActivityEvent>, views: &HashMap<String, Vec<String>>) -> Vec<ActivityEvent> {
    let mut out = Vec::with_capacity(events.len());
    for e in events {
        let found = views_in(&e, views);
        out.push(e);
        let query = out.last().cloned().unwrap_or_default();
        out.extend(found.into_iter().map(|name| ActivityEvent { kind: EventKind::View, object: name, ..query.clone() }));
    }
    out
}

fn views_in(e: &ActivityEvent, views: &HashMap<String, Vec<String>>) -> Vec<String> {
    let Some(names) = views.get(&e.database).filter(|_| e.kind == EventKind::Query) else { return vec![] };
    let text = e.text.to_lowercase();
    let mut found: Vec<String> = names.iter().filter(|n| mentions(&text, &n.to_lowercase())).cloned().collect();
    found.dedup();
    found
}

/// `name` appears in `text` as a whole word (quotes, brackets and a schema prefix are
/// not part of a word).
fn mentions(text: &str, name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    text.match_indices(name).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after = text[i + name.len()..].chars().next();
        !before.is_some_and(is_word) && !after.is_some_and(is_word)
    })
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::tag_views;
    use crate::domain::{ActivityEvent, EventKind};

    fn query(db: &str, sql: &str) -> ActivityEvent {
        ActivityEvent { database: db.into(), ..ActivityEvent::new(EventKind::Query, "2026-12-18 10:00:00.000", sql) }
    }

    fn views() -> HashMap<String, Vec<String>> {
        HashMap::from([("db".to_string(), vec!["v_sales".to_string()])])
    }

    #[test]
    fn a_query_on_a_view_is_followed_by_a_view_event() {
        let out = tag_views(vec![query("db", "select * from public.V_SALES s join \"v_sales\" t on true")], &views());
        assert_eq!(out.len(), 2);
        assert_eq!((out[1].kind, out[1].object.as_str(), out[1].database.as_str()), (EventKind::View, "v_sales", "db"));
    }

    #[test]
    fn a_longer_name_is_not_a_view() {
        assert_eq!(tag_views(vec![query("db", "select * from v_sales_2026")], &views()).len(), 1);
    }

    #[test]
    fn other_databases_and_kinds_are_left_alone() {
        let error = ActivityEvent { database: "db".into(), ..ActivityEvent::new(EventKind::Error, "", "v_sales is missing") };
        let out = tag_views(vec![query("other", "select * from v_sales"), error], &views());
        assert_eq!(out.len(), 2);
    }
}
