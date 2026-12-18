# Wajib Gunakan Komponen & Fungsi yang Sudah Ada

Sebelum menulis fungsi, widget, atau helper baru:

1. **Cari dulu** — `Grep` nama/konsep terkait di `src/` (mis. "quote", "fmt_", "btn", "grid", "menu").
2. Bila sudah ada yang mendekati → **pakai**, atau perluas dengan perubahan minimal.
3. Bila ada tapi private dan sekarang dibutuhkan di modul lain → naikkan visibilitas seperlunya
   dan pindahkan ke lokasi global (`ui/widgets/` atau `shared/`) — jangan duplikasi.
4. Baru tulis yang baru bila memang tidak ada. Sebutkan di ringkasan perubahan bahwa pencarian sudah dilakukan.

## Katalog yang tersedia

### UI — `crate::ui::widgets`
| Fungsi | Kegunaan |
|---|---|
| `tool_btn(ui, icon, text, enabled)`, `toolbar_frame()`, `tool_sep(ui)` | tombol, frame dan pemisah toolbar |
| `icon_btn(ui, icon, tip, enabled)` | tombol kecil ikon saja (mis. ↑ ↓ + − di editor index) |
| `ribbon_btn(ui, icon, label, selected, enabled)`, `ribbon_sep(ui)` | tombol besar ribbon |
| `menu_item(ui, acts, label, act)`, `context_menu(resp, add)`, `menu_style`, `menu_config()` | menu dropdown/klik kanan |
| `result_grid(ui, id, rs, sel, sorted) -> Option<usize>` | grid hasil read-only (query, users); mengembalikan kolom yang header-nya diklik, pemanggil yang mengurutkan (`sort_rows` di `domain/result.rs`) |
| `ObjectTable { headers, rows }.show(ui, id, row, on) -> Option<TableEv>` + `ObjRow`, `RowEv` | daftar objek di tab Objects; `TableEv` = klik/drag di area kosong |
| `tree_row(ui, TreeItem { .. })` | baris pohon koneksi |
| `header_cell(ui)`, `cell_lines(ui, rect)`, `cell_text(ui, cell, color)`, `GRID_COLUMN_WIDTH`, `arrow(p, c, r, Arrow, color)` | bagian grid |
| `search_combo(ui, (salt, width), value, options)`, `search_combo_iter(..)` | `ComboBox` dengan daftar yang bisa dicari + entri kosong; versi `_iter` menerima iterator `&str` (daftar terfilter tanpa menyalin tiap frame) |
| `sql_preview(ui, statements, empty)` | halaman "SQL Preview" designer (read-only, berwarna) |
| `search_list(ui, id, current, options)`, `multi_search_list(ui, id, chosen, options)`, `forget_search(ui, id)` | isi dropdown yang bisa dicari, satu pilihan atau centang banyak (pakai di `Popup`/`ComboBox` dengan `CloseOnClickOutside`) |
| `sql_layouter` | pewarnaan sintaks SQL untuk `TextEdit::layouter` |
| `code_editor(ui, salt, text, min_lines) -> CodeEditorOutput` | editor SQL bernomor baris + pewarnaan + fold (kurung / komentar blok multi-baris, klik ⊟/⊞ di gutter); `edit.cursor_range` dalam posisi teks penuh, `visible_index(full)` untuk posisi di galley; pemanggil membungkusnya dengan `ScrollArea` |

### UI — lainnya
| Fungsi | File | Kegunaan |
|---|---|---|
| `icons::paint(painter, rect, Icon)`, `icons::logo(ui, size)`, `icons::logo_texture(ctx)` | `ui/icons.rs` | semua ikon — jangan gambar ikon ad-hoc |
| `theme::pal()`, `theme::veil(c)`, `theme::kind_color(kind)` | `ui/theme.rs` | **semua warna** UI wajib dari sini |
| `win(title)`, `buttons(ui, ok, enabled) -> Choice`, `file_row(..)`, `page_strip(ui, &mut page, labels)` | `ui/widgets/dialog.rs` | kerangka dialog (juga dipakai window editor di designer); `page_strip` = baris tab halaman dialog (New Database) |

### SQL — `crate::sql`
| Fungsi | Kegunaan |
|---|---|
| `dialect_for(kind)` → `&dyn Dialect` | `quote_ident`, `literal`, `str_literal`, `create_table`, `alter_table`, `rename_table`, `create_database(&NewDatabase) -> DbScript` (statement di server + di database baru), `templates()`, … |
| `insert_row(d, table, cols, row)`, `eq_condition(d, col, value)` | INSERT dan `col = v` / `col IS NULL` |
| `complete(text, &Typed, &Catalog)`, `typed_at`, `insert_completion`, `Completion`/`ItemKind` | saran saat mengetik SQL (snippet, keyword, tabel, view, function, kolom); kolom dimuat lewat `Act::WantColumns` ke cache `DbState::columns` |
| `filter_sql(d, &Filter)`, `Dialect::{as_text, like, ilike}`, `column_values(d, table, col, limit)` | filter visual tab data → WHERE (kondisi + and/or + grup kurung); nilai saran kolom (`Req::ColumnValues`) |
| `filtered_select(d, table, filter, order)` | `SELECT * … WHERE … ORDER BY …` grid data (sebelum paging) dan export terfilter |
| `split_view(d, ddl)`, `view_statement(head, query)`, `Dialect::redefine_view` | definisi view → (header `CREATE OR REPLACE`/`ALTER … AS`, query) untuk tab Design View, dan sebaliknya saat Run |
| `Dialect::split_script(sql)`, `beautify(sql)`, `is_keyword(word)` | skrip SQL: potongan yang dikirim satu per satu (`;` di MySQL/PostgreSQL, baris `GO` di SQL Server) |
| `Dialect::{page_clause, version_query, sample_query, explain, batch_separator, identity_insert, has_matviews}` | paging grid, versi server, "New Query on This Table", Explain (`Explain::Prefix`/`Session`), `GO` + `SET IDENTITY_INSERT` di dump, folder Materialized Views |
| `parts_sql(d, &PartsChange)`, `Dialect::designer()` (`DesignerCaps`, `IndexParamSpec::applies`), `FK_ACTIONS` | DROP/CREATE index, FK, unique, check, trigger + opsi tabel untuk designer |
| `RULE_EVENTS`, `ConstraintKind::Exclude` (SQL exclude/rule ada di `sql/exclude_rule.rs`, dipanggil dari `parts_sql`) | tab Excludes & Rules (PostgreSQL) |
| `check_read(d, sql, ReadKind)`, `Dialect::{read_only_begin, cap_rows, statement_timeout}` (`CapRows`) | statement yang dijalankan AI sendiri: hanya baca (atau hanya plan), transaksi read-only, batas baris di server, timeout |
| `parse_index_columns(text)`, `index_columns_text(d, &[IndexColumn])`, `index_column_ref(d, col)`, `SORT_ORDERS`, `NULLS_ORDERS` | teks kolom index ↔ baris `IndexColumn` (nama, sub part, collation, operator class, urutan) |
| `Dialect::process_list(hide_empty)` | sesi di server dan query-nya (Server Monitor › Sessions): Id, User, Host, Database, State, Started, Seconds, Query; sesi sendiri tidak ikut; `hide_empty` hanya membuang sesi tanpa statement |
| `fold_regions(sql) -> Vec<FoldRegion>` | bagian skrip yang bisa di-fold di editor: kurung dan komentar blok lintas baris (di luar string/komentar) |

### Data & file
| Fungsi | File | Kegunaan |
|---|---|---|
| `Driver::first_set`, `Driver::rows` | `db/driver.rs` | hasil pertama sebuah query |
| `first_cell(sets)` | `domain/result.rs` | nilai skalar (`SELECT COUNT(*)`) |
| `FieldDef::type_text`, `split_type`, `loaded` | `domain/schema.rs` | tipe kolom ↔ teks |
| `Filter::{single, insert, insert_after, remove, entry_mut, condition_mut}`, `Condition::{set_op, is_complete}`, `FilterOp::{ALL, label, arity}` | `domain/filter.rs` | model filter visual (path = indeks bertingkat ke grup) |
| `TableParts::loaded`, trait `Part` | `domain/table_parts.rs` | index/FK/unique/check/trigger/opsi tabel + nama asal untuk diff |
| `Driver::table_parts` | `db/driver.rs` | baca index/FK/unique/check/trigger/opsi dari server |
| `Driver::routine_ddl`, `Dialect::{routine_call, drop_routine}`, `RoutineInfo::{is_procedure, bare_name, key}`, `DbState::routine(key)` | `db/driver.rs`, `sql/dialect.rs`, `domain/schema.rs`, `app/state.rs` | definisi function/procedure (Design Function), statement pemanggilnya (Execute Function) dan DROP-nya; `key` = nama + `(args)` pada overload PostgreSQL, dipakai sebagai `ObjRef::name` |
| `Driver::index_choices`, `IndexChoices::{collations_in, opclasses_for}` | `db/driver.rs`, `domain/index_choices.rs` | daftar schema, collation, operator class untuk dropdown index |
| `Driver::db_choices` (`Req::DbChoices`), `DbChoices::{collations_for, available_extensions}`, `NewDatabase`, `MssqlDatabase::{add_file, setting, set_setting}` | `db/*_parts.rs`, `domain/database.rs` | dialog New Database: owner, template, encoding/charset, collation, tablespace, extension, compatibility level, folder default; dibuat lewat `Req::CreateDatabase` |
| `ConnConfig::blank`, `timeout`, `for_storage`, `set_kind`, `missing`, `server_key` | `domain/connection.rs` | konfigurasi koneksi; `set_kind` ikut mengganti port/user yang masih default, `missing` = isian wajib yang kosong (host), `server_key` = jenis+host+port (satu perekam per server) |
| `SqlAuth::{ALL, label, fields}`, `Need` | `domain/sql_auth.rs` | metode autentikasi SQL Server + field login yang dipakai tiap metode |
| `parse_csv`, `ExportFormat::exporter()`, `ExportSource::{Table, Filtered, Rows}` | `transfer/` | import/export; export seluruh tabel, sesuai filter/sort tab data, atau hasil query (`Act::ExportFrom`) |
| `import_connections(source, path)`, `ConnSource::importer()` | `transfer/conn_import/` | ambil koneksi + password dari Navicat (`.ncx`/registry), HeidiSQL (settings/registry), DBeaver (`data-sources.json`) |
| `ConnConfig::same_login` | `domain/connection.rs` | koneksi ke server + user yang sama (lewati duplikat saat import) |
| `write_backup(path, conns, passphrase)`, `read_backup(path, passphrase)`, `BACKUP_EXTENSION`, `MIN_PASSPHRASE` | `transfer/conn_backup.rs` | backup koneksi DBZ sendiri (+ password tersimpan) terkunci passphrase: PBKDF2-HMAC-SHA256 + AES-256-GCM |
| `Dbz::merge_conns(conns) -> Merged`, `merge_into(&mut conns, incoming, &mut next_id)` (`Merged::{notes, changed}`) | `app/conn_actions.rs`, `app/conn_merge.rs` | tambah koneksi dari luar (import, restore): lewati `same_login`, isi password yang kosong, simpan |
| `dump_archive`, `restore_archive`, `DbKind::archive_tools()` | `transfer/archive.rs`, `domain/connection.rs` | dump/restore format server sendiri (PostgreSQL `.dump`) lewat `pg_dump`/`pg_restore` |
| `Req::task_label()` | `worker/protocol.rs` | request yang memunculkan jendela "Please wait" (otomatis lewat `Dbz::send`) |
| `fmt_time`, `now_string`, `fmt_bytes`, `sanitize`, `default_dir`, `data_dir` | `shared/` | helper umum |
| `Store::folder`, `Store::list_sql_files` | `app/persistence.rs` | folder query/backup tersimpan |
| `Store::{load_recovery, save_recovery}`, `RecoveryEntry`, `Act::Recover` | `app/persistence.rs`, `app/recovery.rs` | `recovery.json`: query tab yang belum disimpan (ditulis tiap 2 detik + saat keluar), ditawarkan lewat dialog Recovery saat start |
| `ai::{parse_reply, segments, format_sets, format_objects, format_table, clip, system_prompt, backend_for}` | `ai/` | protokol alat AI, potong hasil untuk AI, system prompt, pilih backend |
| `worker::list_ai_models(cfg, work_dir, tx, ctx)`, `AiBackend::models`, `AiConfig::{current_model, set_model}` | `worker/ai_thread.rs`, `ai/`, `domain/ai.rs` | daftar model untuk pemilih model di chat AI (9router: `GET /models`; CLI: default + alias) |
| `Req::Processes`, `MonitorTab` (`ui/views/monitor`), `app/monitor.rs` (`monitor_send`, `monitor_tab`) | Server Monitor: worker sendiri per tab (pola sama dengan koneksi AI); halaman Sessions refresh saat tampil; `MonitorTab::{query, follow_selection, detail_page}` = panel di bawah daftar dengan tab SQL / Result (QueryTab tertanam, balasan lewat `Tab::query_mut`; isi tab dari `query::{editor_only, results_only}`) |
| `ActivityEvent`, `EventKind::{ALL, label}`, `recording::{recorder_for, tag_views, Mode, Recorder, Taken}`, `Req::{RecordStart(Mode), RecordRead, RecordStop}` | `domain/activity.rs`, `recording/`, `worker/recording.rs` | halaman Log Server Monitor: Live (default, tanpa hak admin) atau rekam lengkap, kejadian per jenis, tanda view |
| `ActivityLog` (`push`, `warn`, `clear`, `apply_view`, `selected`, `status`), `RecState` | `ui/views/monitor/log_state.rs` | log maks 10.000 kejadian, filter jenis + cari, seleksi bertahan |
| `Recordings`, `RestoreEntry`, `Store::{load,save}_monitor_restore` | `app/recording.rs`, `app/persistence.rs` | siklus Start/Stop, baca tiap 1 detik, Stop otomatis (tab/koneksi ditutup, keluar), `monitor_restore.json` untuk crash |
| `worker::ask_ai(AiAsk, tx, ctx)`, `Req::AiRead` | `worker/ai_thread.rs`, `worker/ai_reads.rs` | panggil AI di thread sendiri (flag cancel); alat baca AI di koneksi milik AI |

### Tab data — `ui/views/data`
| Fungsi | File | Kegunaan |
|---|---|---|
| `DataTab::{select_cell, press_cell, extend_to, move_sel, edit_clicked, cell_range, cell_selected}`, `CellRange` | `cell_pick.rs` | blok sel: `sel` = sel aktif, `block` = dua sudut blok; pindah seleksi selalu lewat `select_cell` |
| `DataTab::{start_edit, commit_edit, commit_fill, fill, paste, clear_cells, selection_text}` | `cell_edit.rs` | ubah satu atau banyak sel (`commit_edit` mengisi seluruh blok bila lebih dari satu sel terpilih); nilai yang tidak cocok dengan kolomnya dilewati |
| `FieldKind::{of, read, accepts, options}`, `Clock`, `with_clock`, `with_day` | `form_fields.rs`, `field_values.rs` | tipe kolom → input, validasi teks → nilai |
| `date_picker`, `calendar_button` | `form_calendar.rs` | kalender + jam (grid dan form view) |
| `tsv::{line, parse}` | `tsv.rs` | isi clipboard spreadsheet (baris kosong dipertahankan, beda dengan `parse_csv`) |

### Model app — `crate::app`
| Item | Kegunaan |
|---|---|
| `Workspace::{conn, conn_mut, db_mut, kind_of, dialect_of, query_target, tab_mut, showing, refresh_acts, active_data, export_target}` | akses state; `export_target` = tabel di tab data yang tampil, atau tabel terpilih |
| `Sel::{conn, db, in_schema, conn_db}`, `ObjRef::new`, `FolderRef` | selection dan referensi objek/folder |
| `Sel::{click, pick_all, pick_span, unpick, keep_listed, holds, picked_names}` + `Pick` (`app/multi_select.rs`) | pilih banyak objek di tab Objects: Shift+klik, Ctrl+klik, Ctrl+A; `Sel.obj` tetap jangkar |
| `Dbz::{send, confirm, alert, save_config, scan_files}` | kirim `Req`, dialog konfirmasi, simpan |
| `AiChat` (`begin_turn`, `accept` → `Step`, `tool_result`, `stop`, `reset`), `ChatItem`, `AiTarget` | state panel chat AI tanpa egui (`app/ai_state.rs`); loop-nya di `app/ai_actions.rs` |

### Pola yang sudah ada — ikuti, jangan buat paralel
- Aksi UI → push `Act` ke `acts: &mut Vec<Act>`, diproses `Dbz::do_act` (`app/dispatch.rs`). Widget tidak mengubah state app.
- Kerja DB → kirim `Req` ke worker thread, balasan lewat `Resp` di `app/replies.rs`. Jangan blok thread UI.
- Konfirmasi destruktif → `Dbz::confirm(title, msg, Confirm::...)`, dijalankan di `app/confirm.rs`.
- State tab kerja (`QueryTab`, `DataTab`, `DesignTab`) tanpa egui di `state.rs` → logika bisa dites tanpa UI.

Tambahkan fungsi baru yang bersifat global ke katalog ini saat membuatnya.
