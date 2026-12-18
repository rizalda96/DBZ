//! What the Server Monitor records: one event per thing the server reported doing.

/// The kind of an event; the Log page filters by it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EventKind {
    Query,
    Trigger,
    /// A function or procedure, or a statement run inside one.
    Function,
    View,
    /// Log in and log out.
    Connect,
    Error,
    /// Anything else the server logged: checkpoints, autovacuum, warnings.
    #[default]
    Server,
}

impl EventKind {
    pub const ALL: [EventKind; 7] = [EventKind::Query, EventKind::Trigger, EventKind::Function, EventKind::View, EventKind::Connect, EventKind::Error, EventKind::Server];

    pub fn label(self) -> &'static str {
        match self {
            EventKind::Query => "Query",
            EventKind::Trigger => "Trigger",
            EventKind::Function => "Function",
            EventKind::View => "View",
            EventKind::Connect => "Connect",
            EventKind::Error => "Error",
            EventKind::Server => "Server",
        }
    }
}

/// One recorded event. `at` is the server's local time, `YYYY-MM-DD HH:MM:SS.mmm`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActivityEvent {
    pub at: String,
    pub kind: EventKind,
    pub session: String,
    pub user: String,
    pub database: String,
    /// The trigger, function or view it is about; empty for the other kinds.
    pub object: String,
    pub duration_ms: Option<f64>,
    /// The statement, or the server's message.
    pub text: String,
}

impl ActivityEvent {
    pub fn new(kind: EventKind, at: &str, text: impl Into<String>) -> Self {
        ActivityEvent { kind, at: at.to_string(), text: text.into(), ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::EventKind;

    #[test]
    fn kinds_are_listed_once_in_order() {
        assert_eq!(EventKind::ALL.len(), 7);
        assert_eq!(EventKind::ALL[0], EventKind::Query);
        let mut labels: Vec<&str> = EventKind::ALL.iter().map(|k| k.label()).collect();
        labels.dedup();
        assert_eq!(labels.len(), 7);
    }
}
