use super::{create_database, size};
use crate::domain::{Filegroup, FilegroupKind, NewDatabase};

#[test]
fn plain_database_and_collation() {
    let db = NewDatabase { name: "shop".into(), collation: "Latin1_General_100_CI_AS_SC_UTF8".into(), ..Default::default() };
    assert_eq!(create_database(&db).server, ["CREATE DATABASE [shop]\n  COLLATE Latin1_General_100_CI_AS_SC_UTF8"]);
}

#[test]
fn files_filegroups_and_options() {
    let mut db = NewDatabase { name: "shop".into(), owner: "sa".into(), comment: "It's ours".into(), ..Default::default() };
    let m = &mut db.mssql;
    m.recovery = "simple".into();
    m.compat_level = "150".into();
    m.containment = "PARTIAL".into();
    m.filegroups = vec![
        Filegroup { name: "DATA".into(), kind: FilegroupKind::Rows, default: true },
        Filegroup { name: "DOCS".into(), kind: FilegroupKind::FileStream, default: false },
        Filegroup { name: "EMPTY".into(), kind: FilegroupKind::Rows, default: false },
    ];
    let dirs = ("D:\\data", "L:\\log");
    m.add_file("shop", false, dirs);
    m.add_file("shop", true, dirs);
    m.add_file("shop", false, dirs);
    m.add_file("shop", false, dirs);
    m.files[0].size = "8".into();
    m.files[0].growth = "10%".into();
    m.files[1].max_size = "unlimited".into();
    m.files[2].filegroup = "DATA".into();
    m.files[3].filegroup = "DOCS".into();
    m.files[3].size = "100".into();
    m.set_setting("AUTO_CLOSE", "OFF");
    m.set_setting("UPDATABILITY", "READ_ONLY");
    m.set_setting("AUTO_SHRINK", "ON; DROP");
    let create = "CREATE DATABASE [shop]\n  CONTAINMENT = PARTIAL\n  ON PRIMARY\n    (NAME = N'shop', FILENAME = N'D:\\data\\shop.mdf', SIZE = 8MB, FILEGROWTH = 10%),\n  \
                  FILEGROUP [DATA] DEFAULT\n    (NAME = N'shop_2', FILENAME = N'D:\\data\\shop_2.ndf'),\n  \
                  FILEGROUP [DOCS] CONTAINS FILESTREAM\n    (NAME = N'shop_3', FILENAME = N'D:\\data\\shop_3.ndf')\n  \
                  LOG ON (NAME = N'shop_log', FILENAME = N'L:\\log\\shop_log.ldf', MAXSIZE = UNLIMITED)";
    assert_eq!(
        create_database(&db).server,
        [
            create,
            "ALTER AUTHORIZATION ON DATABASE::[shop] TO [sa]",
            "ALTER DATABASE [shop] SET RECOVERY SIMPLE",
            "ALTER DATABASE [shop] SET COMPATIBILITY_LEVEL = 150",
            "ALTER DATABASE [shop] ADD FILEGROUP [EMPTY]",
            "EXEC [shop].sys.sp_addextendedproperty @name = N'MS_Description', @value = N'It''s ours'",
            "ALTER DATABASE [shop] SET AUTO_CLOSE OFF",
            "ALTER DATABASE [shop] SET READ_ONLY",
        ]
    );
}

#[test]
fn sizes_take_units_or_megabytes() {
    assert_eq!(size("64"), Some("64MB".into()));
    assert_eq!(size(" 1gb "), Some("1GB".into()));
    assert_eq!(size("10%"), Some("10%".into()));
    assert_eq!(size("UNLIMITED"), Some("UNLIMITED".into()));
    assert_eq!(size("5 MB; x"), None);
    assert_eq!(size(""), None);
}
