# Changelog

## v1.1.2 — 2026-12-14

### New

- **Connection backups.** File › Backup Connections writes every connection, with its
  saved password, to one `.dbzconn` file locked by a passphrase of at least 8
  characters (AES-256-GCM, key derived with PBKDF2). File › Restore Connections on
  another computer adds the connections that aren't in its list yet and fills in the
  password of ones that had none. Passwords go in only where **Save password** is
  ticked, and a forgotten passphrase can't be recovered.

### Fixed

- **Import Connections** kept only the first of several connections to the same server
  and user (for example a connection and its duplicate) when none of them was in the
  list yet. All of them come in now.

## v1.1.1 — 2026-12-14

### New

- **SQL Server backups (.bak).** Tools › Dump / Restore Backup File (.bak) use SQL
  Server's own `BACKUP DATABASE` and `RESTORE DATABASE`, so every object comes back as
  it was, with nothing extra to install.
  - Dump saves the backup on your computer: the server writes it, sends it to DBZ over
    the connection, and deletes its own copy. This needs the `ADMINISTER BULK
    OPERATIONS` permission.
  - Restore into a server on this computer takes any `.bak` you pick. For a server on
    another computer, give a path on that computer; a file name alone means its default
    backup folder.
  - Backups are full and copy-only, so they don't disturb backups the server already
    takes. A restore replaces the whole database and disconnects everyone in it first.
- **Form view in the data tab.** The new switch beside the paging buttons shows one
  record at a time, each field on its own line, with an input that fits the column:
  a tick box, a number box, a date or date-time with a calendar, a list of choices, or
  multi-line text for long text, JSON and XML. ⤒ ↑ ↓ ⤓ move between records and turn
  the page at its ends; Apply saves the record, as in the grid.
- **Function arguments.** PostgreSQL functions that share a name (overloads, such as
  pgcrypto's `pgp_pub_decrypt`) are listed as separate rows with their arguments, for
  example `pgp_pub_decrypt(bytea, bytea, text)`, in the Objects tab, the tree and the
  Info panel.

### Fixed

- **Delete Function** on a PostgreSQL function with overloads failed with "function
  name is not unique". It now drops only the chosen overload.
- **Design Function** opened every overload of the name; it now opens the chosen one.
- **Execute Function** on PostgreSQL shows the arguments to fill in, as a comment
  between the parentheses.
- SQL dumps of SQL Server databases create the database's own schemas and
  user-defined types before the tables, so the dump runs on an empty database.
- Running a query in a PostgreSQL session whose transaction an earlier error had
  aborted no longer fails before the script starts: a leading `ROLLBACK` now runs and
  ends the broken transaction.
- A grid that stayed blank after a broken saved scroll position now shows its rows
  again.

## v0.2.0 — 2026-11-26

### New

- **SQL Server support.** Connect to SQL Server 2016+ and Azure SQL Database directly,
  with no ODBC driver needed. Named instances (`host\SQLEXPRESS`) work through the SQL
  Server Browser service.
  - Authentication: SQL Server login, Windows Authentication (Windows only), and
    Microsoft Entra (Password, MFA through the browser, Integrated, Managed Identity,
    Service Principal), with an optional Tenant ID.
  - Connections are always encrypted; **Trust server certificate** accepts self-signed
    certificates on local servers.
  - The query editor and Execute SQL File split scripts on `GO` lines, as SSMS does.
  - Dumps write `GO` and `SET IDENTITY_INSERT` where needed.
  - The table designer edits columns only for now; indexes, keys and triggers come later.
- **Import Connections** (File › Import Connections) from Navicat, HeidiSQL and
  DBeaver, passwords included.
  - Navicat: an exported `.ncx` file, or the registry on Windows. This includes
    passwords from Navicat 12.1+, which are decrypted with the key Navicat keeps in
    Windows Credential Manager, so they decode only on the machine where Navicat is
    installed.
  - HeidiSQL: an exported settings file or `portable_settings.txt`, or the registry on
    Windows.
  - DBeaver: `data-sources.json`, with logins from `credentials-config.json`. An empty
    path uses the default workspace.
  - Connections already in the list (same server and user) are skipped, and a re-import
    fills in passwords that are still empty. Unsupported types (Oracle, SQLite…) are
    listed as skipped.
- **Design View tab**: edit a view's query and save it back as the view's definition.
- **Trigger designer**: a panel for the trigger's advanced options.
- **Search box** in the Objects toolbar to filter the object list.
- **Query editor**: line numbers, syntax highlighting and Explain.

### Improved

- The SQL beautifier handles more statements.
- The welcome screen, splash screen and theme colors include SQL Server.
- The README has been rewritten: features, installation per OS, and SQL Server
  connection notes.

## v0.1.0 — 2026-11-25

First release, with installers for Windows, Linux and macOS.
