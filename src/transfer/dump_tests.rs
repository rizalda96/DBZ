/// Dumps a SQL Server database with user-defined types and its own schema to a .sql
/// file, then runs that file in a new database: `DBZ_TEST_MSSQL="host;user;password"`,
/// or just `host` for Windows Authentication, then `cargo test -- --ignored live_sql_dump`.
/// Makes two scratch databases and drops them.
#[test]
#[ignore]
fn live_sql_dump_brings_types_and_schemas_along() {
    use crate::db::open_driver;
    use crate::domain::{ConnConfig, DbKind, SqlAuth};

    let spec = std::env::var("DBZ_TEST_MSSQL").expect("DBZ_TEST_MSSQL is not set");
    let parts: Vec<&str> = spec.splitn(3, ';').collect();
    let mut cfg = ConnConfig { host: parts[0].into(), trust_cert: true, ..ConnConfig::blank(1, DbKind::SqlServer) };
    match parts.as_slice() {
        [_, user, password] => (cfg.user, cfg.password) = (user.to_string(), password.to_string()),
        _ => (cfg.auth, cfg.user) = (SqlAuth::Windows, String::new()),
    }
    let mut boxed = open_driver(&cfg).unwrap_or_else(|e| panic!("connect: {}", e));
    let d = boxed.as_mut();
    let (db, copy) = (format!("dbz_dump_test_{}", std::process::id()), format!("dbz_dump_test_{}_copy", std::process::id()));
    let drop = |d: &mut dyn crate::db::Driver, name: &str| {
        let _ = d.query("master", &format!("IF DB_ID(N'{name}') IS NOT NULL BEGIN ALTER DATABASE [{name}] SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE [{name}] END"));
    };
    for name in [&db, &copy] {
        drop(d, name);
        d.query("master", &format!("CREATE DATABASE [{name}]")).expect("create");
    }
    // One batch each: a batch is compiled before its CREATE TYPE runs.
    let setup = [
        "CREATE TYPE dbo.LastChangedDateTime_type FROM datetime2(3) NULL",
        "EXEC(N'CREATE SCHEMA hr')",
        "CREATE TYPE hr.Name_type FROM nvarchar(40) NOT NULL",
        "CREATE TABLE hr.people (id int IDENTITY(1,1) PRIMARY KEY, name hr.Name_type, changed dbo.LastChangedDateTime_type)",
        "INSERT INTO hr.people (name, changed) VALUES (N'é', '2026-01-02 03:04:05.678'), (N'b', NULL)",
    ];
    for stmt in setup {
        d.query(&db, stmt).expect("setup");
    }
    let path = std::env::temp_dir().join(format!("{}.sql", db)).to_string_lossy().to_string();
    super::dump(d, &cfg, &db, &path, true).expect("dump");
    let ran = crate::transfer::run_file(d, &copy, &path, false);
    let sql = std::fs::read_to_string(&path).unwrap_or_default();
    let _ = std::fs::remove_file(&path);
    let rows = d.rows(&copy, "SELECT p.name, TYPE_NAME(c.user_type_id) FROM hr.people p CROSS JOIN sys.columns c WHERE c.object_id = OBJECT_ID(N'hr.people') AND c.name = N'changed' ORDER BY p.id");
    for name in [&db, &copy] {
        drop(d, name);
    }
    ran.unwrap_or_else(|e| panic!("run the dump: {}\n\n{}", e, sql));
    let rows = rows.expect("read the copy");
    assert_eq!(rows.len(), 2, "{sql}");
    assert_eq!(rows[0], vec![Some("é".to_string()), Some("LastChangedDateTime_type".to_string())]);
}
