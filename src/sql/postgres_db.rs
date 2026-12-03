//! PostgreSQL's CREATE DATABASE: the WITH options, the comment, and the extensions
//! made inside the new database.

use super::database::DbScript;
use crate::domain::NewDatabase;

/// The connection limit that means "no limit".
const NO_LIMIT: i64 = -1;

/// A database, role or tablespace name; names may contain dots, so nothing is split.
fn ident(s: &str) -> String {
    format!("\"{}\"", s.trim().replace('"', "\"\""))
}

fn literal(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

pub(super) fn create_database(db: &NewDatabase) -> DbScript {
    let name = ident(&db.name);
    let with = with_options(db);
    let create = if with.is_empty() { format!("CREATE DATABASE {}", name) } else { format!("CREATE DATABASE {}\n  WITH {}", name, with.join("\n  ")) };
    let mut server = vec![create];
    if !db.comment.trim().is_empty() {
        server.push(format!("COMMENT ON DATABASE {} IS {}", name, literal(&db.comment)));
    }
    let inside = db.pg.extensions.iter().map(|e| format!("CREATE EXTENSION IF NOT EXISTS {}", ident(&e.name))).collect();
    DbScript { server, inside }
}

/// `KEY = value` for each option that isn't left to the server.
fn with_options(db: &NewDatabase) -> Vec<String> {
    let pg = &db.pg;
    let given = |s: &str| !s.trim().is_empty();
    let mut out = Vec::new();
    let named = [("OWNER", &db.owner), ("TEMPLATE", &pg.template)];
    out.extend(named.iter().filter(|(_, v)| given(v)).map(|(k, v)| format!("{} = {}", k, ident(v))));
    let texts = [("ENCODING", &db.charset), ("LC_COLLATE", &db.collation), ("LC_CTYPE", &pg.ctype)];
    out.extend(texts.iter().filter(|(_, v)| given(v)).map(|(k, v)| format!("{} = {}", k, literal(v.trim()))));
    if given(&pg.tablespace) {
        out.push(format!("TABLESPACE = {}", ident(&pg.tablespace)));
    }
    if !pg.allow_conn {
        out.push("ALLOW_CONNECTIONS = false".into());
    }
    if let Some(n) = conn_limit(&pg.conn_limit) {
        out.push(format!("CONNECTION LIMIT = {}", n));
    }
    if pg.is_template {
        out.push("IS_TEMPLATE = true".into());
    }
    out
}

/// The typed limit when it is a number other than "no limit".
fn conn_limit(s: &str) -> Option<i64> {
    s.trim().parse::<i64>().ok().filter(|n| *n != NO_LIMIT)
}

#[cfg(test)]
mod tests {
    use super::create_database;
    use crate::domain::{Extension, NewDatabase};

    #[test]
    fn plain_database_has_no_options() {
        let db = NewDatabase { name: "shop".into(), ..Default::default() };
        let s = create_database(&db);
        assert_eq!(s.server, ["CREATE DATABASE \"shop\""]);
        assert!(s.inside.is_empty());
    }

    #[test]
    fn options_comment_and_extensions() {
        let mut db = NewDatabase { name: "my.shop".into(), owner: "app".into(), charset: "UTF8".into(), collation: "en_US.UTF-8".into(), comment: "Bob's".into(), ..Default::default() };
        db.pg.template = "template0".into();
        db.pg.tablespace = "fast".into();
        db.pg.conn_limit = "20".into();
        db.pg.allow_conn = false;
        db.pg.is_template = true;
        db.pg.extensions = vec![Extension { name: "citext".into(), ..Default::default() }];
        let s = create_database(&db);
        let want = "CREATE DATABASE \"my.shop\"\n  WITH OWNER = \"app\"\n  TEMPLATE = \"template0\"\n  ENCODING = 'UTF8'\n  LC_COLLATE = 'en_US.UTF-8'\n  \
                    TABLESPACE = \"fast\"\n  ALLOW_CONNECTIONS = false\n  CONNECTION LIMIT = 20\n  IS_TEMPLATE = true";
        assert_eq!(s.server, [want, "COMMENT ON DATABASE \"my.shop\" IS 'Bob''s'"]);
        assert_eq!(s.inside, ["CREATE EXTENSION IF NOT EXISTS \"citext\""]);
    }
}
