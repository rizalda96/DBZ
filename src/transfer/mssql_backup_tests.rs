use super::{backup_files, backup_sql, join, newest_full, plan_moves, restore_sql, BackupFile, Dirs};
use crate::domain::ResultSet;

fn set(columns: &[&str], rows: &[&[&str]]) -> ResultSet {
    ResultSet { columns: columns.iter().map(|c| c.to_string()).collect(), rows: rows.iter().map(|r| r.iter().map(|v| Some(v.to_string())).collect()).collect(), has_rows: true, ..Default::default() }
}

fn file(logical: &str, kind: char) -> BackupFile {
    BackupFile { logical: logical.into(), kind }
}

#[test]
fn backup_is_full_copy_only_and_replaces_the_file() {
    assert_eq!(backup_sql("my]db", "C:\\b\\o'k.bak"), "BACKUP DATABASE [my]]db] TO DISK = N'C:\\b\\o''k.bak' WITH COPY_ONLY, INIT, SKIP, NAME = N'DBZ backup'");
    // A dotted database name stays one name.
    assert!(backup_sql("sales.2026", "x.bak").starts_with("BACKUP DATABASE [sales.2026] "));
}

#[test]
fn restore_takes_the_newest_full_backup_in_the_file() {
    let header = set(&["BackupName", "BackupType", "Position"], &[&["a", "1", "1"], &["b", "5", "2"], &["c", "1", "3"], &["d", "2", "4"]]);
    assert_eq!(newest_full(&header).ok(), Some(3));
    let log_only = set(&["BackupType", "Position"], &[&["2", "1"]]);
    assert!(newest_full(&log_only).is_err());
    assert!(newest_full(&set(&["Position"], &[])).is_err());
}

#[test]
fn files_keep_the_places_of_the_database_they_replace() {
    let list = set(&["LogicalName", "PhysicalName", "Type"], &[&["shop", "D:\\old\\shop.mdf", "D"], &["shop_log", "D:\\old\\shop_log.ldf", "L"], &["extra", "D:\\old\\x.ndf", "D"]]);
    let files = backup_files(&list).expect("files");
    assert_eq!(files, [file("shop", 'D'), file("shop_log", 'L'), file("extra", 'D')]);
    let dirs = Dirs { data: "C:\\Data\\".into(), log: "C:\\Logs".into() };
    let existing = [('D', "E:\\db\\target.mdf".to_string()), ('L', "E:\\db\\target_log.ldf".to_string())];
    let moves = plan_moves("target", &files, &existing, &dirs);
    assert_eq!(
        moves,
        [("shop".into(), "E:\\db\\target.mdf".into()), ("shop_log".into(), "E:\\db\\target_log.ldf".into()), ("extra".into(), "C:\\Data\\target_extra.ndf".into())]
    );
}

#[test]
fn a_new_database_gets_files_named_after_it_in_the_default_folders() {
    let files = [file("shop", 'D'), file("shop_log", 'L'), file("fs", 'S')];
    let dirs = Dirs { data: "/var/opt/mssql/data".into(), log: "/var/opt/mssql/log/".into() };
    let moves = plan_moves("new:db", &files, &[], &dirs);
    let paths: Vec<&str> = moves.iter().map(|(_, p)| p.as_str()).collect();
    assert_eq!(paths, ["/var/opt/mssql/data/new_db.mdf", "/var/opt/mssql/log/new_db_log.ldf", "/var/opt/mssql/data/new_db_fs"]);
    let sql = restore_sql("new:db", "shop.bak", 2, &moves, false);
    assert!(sql.starts_with("RESTORE DATABASE [new:db] FROM DISK = N'shop.bak' WITH FILE = 2, MOVE N'shop' TO N'/var/opt/mssql/data/new_db.mdf'"), "{sql}");
    assert!(sql.ends_with(", RECOVERY") && !sql.contains("REPLACE"));
    assert!(restore_sql("d", "x.bak", 1, &[], true).ends_with("REPLACE, RECOVERY"));
}

#[test]
fn paths_join_with_the_servers_separator() {
    assert_eq!(join("C:\\Data\\", "a.mdf"), "C:\\Data\\a.mdf");
    assert_eq!(join("/var/data", "a.mdf"), "/var/data/a.mdf");
    assert_eq!(join("", "a.mdf"), "a.mdf");
}

/// Backs up and restores on a real server: `DBZ_TEST_MSSQL="host;user;password"`, or
/// just `host` for Windows Authentication, then `cargo test -- --ignored live_backup`.
/// Makes two scratch databases and drops them; the .bak stays in the server's backup
/// folder, and the test prints where.
#[test]
#[ignore]
fn live_backup_and_restore() {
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
    let db = format!("dbz_bak_test_{}", std::process::id());
    let copy = format!("{}_copy", db);
    let bak = format!("{}.bak", db);
    // Scratch databases an earlier failed run left behind.
    for (name,) in d.rows("master", "SELECT name FROM sys.databases WHERE name LIKE N'dbz[_]bak[_]test[_]%'").expect("list").into_iter().map(|r| (r[0].clone().unwrap_or_default(),)) {
        d.query("master", &format!("ALTER DATABASE [{name}] SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE [{name}]")).expect("drop leftover");
    }
    d.query("master", &format!("CREATE DATABASE [{db}]")).expect("create");
    // One batch each: a batch is compiled before its CREATE TYPE runs.
    for stmt in ["CREATE TYPE dbo.Stamp_type FROM datetime2(3) NULL", "CREATE TABLE dbo.t (id int IDENTITY(1,1) PRIMARY KEY, at dbo.Stamp_type, name nvarchar(20))", "INSERT INTO dbo.t (at, name) VALUES ('2026-01-02 03:04:05.678', N'é'), (NULL, N'b')"] {
        d.query(&db, stmt).expect("setup");
    }

    // The dump: saved where the user chose, on this computer.
    let local = std::env::temp_dir().join(format!("{}-local.bak", db)).to_string_lossy().to_string();
    let done = super::backup(d, &db, &local, super::ArchivePart::StructureAndData).expect("backup");
    println!("{done}");
    let bytes = std::fs::read(&local).expect("the backup was saved here");
    let _ = std::fs::remove_file(&local);
    assert!(bytes.starts_with(b"TAPE") && bytes.len() > 100_000, "a SQL Server backup file, {} bytes", bytes.len());
    let on_server = super::written_to(d, &db).expect("the server noted where it wrote");
    assert!(on_server.contains("dbz-dbz_bak_test_"), "{on_server}");
    let exists = d.rows("master", &format!("EXEC master.sys.xp_fileexist N'{}'", on_server.replace('\'', "''"))).expect("file check");
    assert_eq!(exists[0][0].as_deref(), Some("0"), "the server's copy was deleted: {on_server}");
    // The flow people use: dump to a file here, restore that file into this computer's
    // server, under another name. The file is in this user's own temp folder, which the
    // server's service account can't read.
    let keep = std::env::temp_dir().join(format!("{}-picked.bak", db)).to_string_lossy().to_string();
    super::backup(d, &db, &keep, super::ArchivePart::StructureAndData).expect("dump to a local file");
    let picked = format!("{}_picked", db);
    let restored = super::restore(d, &picked, &keep);
    let _ = std::fs::remove_file(&keep);
    restored.expect("restore the local file");
    let n = d.rows(&picked, "SELECT COUNT(*) FROM dbo.t").expect("count");
    assert_eq!(n[0][0].as_deref(), Some("2"));
    d.query("master", &format!("ALTER DATABASE [{picked}] SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE [{picked}]")).expect("drop");
    // The restore reads a file on the server.
    d.query("master", &super::backup_sql(&db, &bak)).expect("backup on the server");
    d.query(&db, "DELETE FROM dbo.t WHERE name = N'b'").expect("change");
    super::restore(d, &db, &bak).expect("restore over itself");
    let n = d.rows(&db, "SELECT COUNT(*) FROM dbo.t").expect("count");
    assert_eq!(n[0][0].as_deref(), Some("2"), "the deleted row is back");
    super::restore(d, &copy, &bak).expect("restore into a new database");
    let rows = d.rows(&copy, "SELECT t.name, TYPE_NAME(c.user_type_id) FROM dbo.t t CROSS JOIN sys.columns c WHERE c.object_id = OBJECT_ID(N'dbo.t') AND c.name = N'at' ORDER BY t.id").expect("copy");
    assert_eq!(rows[0], vec![Some("é".to_string()), Some("Stamp_type".to_string())], "the user-defined type came along");
    let state = d.rows("master", &format!("SELECT user_access_desc FROM sys.databases WHERE name = N'{db}'")).expect("state");
    assert_eq!(state[0][0].as_deref(), Some("MULTI_USER"));
    for name in [&db, &copy] {
        d.query("master", &format!("ALTER DATABASE [{name}] SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE [{name}]")).expect("clean up");
    }
}
