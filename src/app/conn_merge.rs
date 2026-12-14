//! Adding connections from elsewhere (Import Connections, Restore Connections) to the
//! list without doubling the ones already there.

use super::ConnState;
use crate::domain::ConnConfig;

/// What adding connections from elsewhere did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Merged {
    pub added: usize,
    /// Already in the list without a password, and given the one that came along.
    pub filled: usize,
    pub existing: usize,
}

impl Merged {
    /// The lines after "Imported / Restored N connection(s)."
    pub fn notes(&self) -> String {
        let mut out = String::new();
        if self.filled > 0 {
            out.push_str(&format!("\nAdded the password to {} connection(s) already in the list.", self.filled));
        }
        if self.existing > 0 {
            out.push_str(&format!("\n{} were already in the list.", self.existing));
        }
        out
    }

    pub fn changed(&self) -> bool {
        self.added > 0 || self.filled > 0
    }
}

/// Adds each of `incoming` whose server and user (`same_login`) isn't in `conns` yet,
/// numbered from `next_id`. Only the connections that were there before count: two
/// incoming ones to the same login (a duplicated connection) both come in.
pub(super) fn merge_into(conns: &mut Vec<ConnState>, incoming: Vec<ConnConfig>, next_id: &mut u64) -> Merged {
    let before = conns.len();
    let mut merged = Merged::default();
    for mut cfg in incoming {
        if let Some(c) = conns[..before].iter_mut().find(|c| c.cfg.same_login(&cfg)) {
            // A re-import fills in a password that was missing before (e.g. the first
            // run couldn't reach this machine's key), but leaves everything else.
            if c.cfg.password.is_empty() && !cfg.password.is_empty() {
                c.cfg.password = cfg.password;
                merged.filled += 1;
            } else {
                merged.existing += 1;
            }
            continue;
        }
        cfg.id = *next_id;
        *next_id += 1;
        conns.push(ConnState::new(cfg));
        merged.added += 1;
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::{merge_into, Merged};
    use crate::app::ConnState;
    use crate::domain::{ConnConfig, DbKind};

    fn cfg(name: &str, host: &str, password: &str) -> ConnConfig {
        ConnConfig { name: name.into(), host: host.into(), password: password.into(), ..ConnConfig::blank(0, DbKind::PostgreSql) }
    }

    fn names(conns: &[ConnState]) -> Vec<&str> {
        conns.iter().map(|c| c.cfg.name.as_str()).collect()
    }

    #[test]
    fn duplicated_connections_all_come_in_on_a_fresh_list() {
        let (mut conns, mut next) = (vec![], 1);
        let got = merge_into(&mut conns, vec![cfg("Prod app", "prod", "pw"), cfg("Prod reports", "prod", "pw")], &mut next);
        assert_eq!(got, Merged { added: 2, filled: 0, existing: 0 });
        assert_eq!(names(&conns), ["Prod app", "Prod reports"]);
        assert_eq!(conns.iter().map(|c| c.cfg.id).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(next, 3);
    }

    #[test]
    fn restoring_into_the_same_list_adds_nothing() {
        let (mut conns, mut next) = (vec![ConnState::new(cfg("a", "one", "pw")), ConnState::new(cfg("b", "two", "pw"))], 3);
        let got = merge_into(&mut conns, vec![cfg("a", "one", "pw"), cfg("b", "two", "pw")], &mut next);
        assert_eq!(got, Merged { added: 0, filled: 0, existing: 2 });
        assert!(!got.changed());
        assert_eq!(conns.len(), 2);
    }

    #[test]
    fn a_missing_password_is_filled_in() {
        let (mut conns, mut next) = (vec![ConnState::new(cfg("a", "one", ""))], 2);
        let got = merge_into(&mut conns, vec![cfg("a", "one", "s3cret")], &mut next);
        assert_eq!(got, Merged { added: 0, filled: 1, existing: 0 });
        assert_eq!(conns[0].cfg.password, "s3cret");
    }
}
