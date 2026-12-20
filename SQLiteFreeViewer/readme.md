# SQLiteFreeViewer

Total Commander lister plugin (F3, Quick View) for SQLite 3 databases, with a current SQLite built in (3.46). It
opens newer databases (STRICT tables, generated columns) that older plugins refuse, after which Lister falls back
to hex: SimpleX's `simplex_v1_chat.db` is one.

- **Table dropdown**: database info, then every table, then the views.
- **Grid**: resizable and movable columns, every second row tinted, values on one line (cut at 255 characters,
  blobs by size with text or the first bytes in hex). It fetches only the rows on screen, a page at a time, and
  keeps the last 64 pages: a table of millions of rows opens at once and scrolls. Tables are paged by rowid, so
  scrolling, going back and jumping to the end are instant at any depth (5 million rows: jump to the last row
  0.000 s, into the middle once 0.4 s, then around it 0.001 s).
- **Query box**: type any query, Enter runs it. SQLite itself refuses writes (the database is opened read-only),
  and statements that would change something are not run. Pragmas work too (`pragma table_info(x)`).
- **Record view**: Enter or double click on a row shows every column in full; Enter or Backspace goes back.
- **Database info**: file facts, tables with row and column counts, each table's columns (type, not null, key,
  default) and `CREATE` statement, views, indexes, triggers.
- **Copy** (Ctrl+C): the selected rows as TSV with the column names, values in full. **Search** (F7, then F3 /
  Shift+F3): the next row with a cell containing the text, at most 3 s per search.
- **Status bar**: table n of m, rows and columns, SQLite version, how the file was opened.
- Keys: Tab moves between grid, query box and dropdown; Esc, N, P, 1-7, F2, F7 go to Lister as usual.
- Safe on live databases: opened with `mode=ro`, never written. When a program holds a write lock, SQLiteFreeViewer
  does not wait: it reads the file as it is on disk and says so. Each query has a time limit (1-3 s), so Lister
  never hangs; a count that takes longer than 2 s is left open and the grid grows while you scroll.
- Detects SQLite by its header (`SQLite format 3`) as well as by extension (`.db`, `.db3`, `.sqlite`, `.sqlite3`,
  `.sqlitedb`, `.fossil`): `Manifest.db`, `sms.db` and files without an extension open; a `.db` that is not
  SQLite (`Thumbs.db`) goes to the next viewer.

## Install

Open `SQLiteFreeViewer.zip` in Total Commander (Enter on it) and accept; 64-bit Total Commander. If another SQLite
lister (e.g. SQLiteViewer) is installed, move SQLiteFreeViewer above it in Configuration > Plugins > Lister, or remove
the old one.

## Build and test

```bash
rbang build SQLiteFreeViewer.rs                         # SQLiteFreeViewer.wlx64 and SQLiteFreeViewer.zip
rbang test SQLiteFreeViewer.rs                          # unit tests (paging, queries, records, copy, search, locks)
rbang test SQLiteFreeViewer.rs --ignored --nocapture    # live: the viewer window; SQLITEFREEVIEWER_FILE=x.db times a real file
```
