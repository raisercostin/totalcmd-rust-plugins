//DESCRIPTION browses SQLite 3 databases (grid, tables, queries, records) read-only with a current SQLite; Total Commander lister plugin
//DEPS rusqlite:0.32:bundled,hooks windows-sys:0.59:Win32_Foundation,Win32_Graphics_Gdi,Win32_System_LibraryLoader,Win32_UI_WindowsAndMessaging,Win32_UI_Input_KeyboardAndMouse,Win32_UI_Controls,Win32_UI_Shell,Win32_System_DataExchange,Win32_System_Memory
//OUTPUT ${NAME}.wlx64
//PACKAGE ${NAME}.zip
//FILE pluginst.inf [plugininstall]
//FILE pluginst.inf description=${NAME} - ${DESCRIPTION}
//FILE pluginst.inf type=wlx
//FILE pluginst.inf file=${NAME}.wlx
//FILE pluginst.inf defaultdir=${NAME}
//FILE pluginst.inf version=${VERSION}
//ICON <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
//ICON <ellipse cx="16" cy="7" rx="10" ry="4" fill="#dfe8f5" stroke="#2f4a73" stroke-width="1.5"/>
//ICON <path d="M6 7v18c0 2.2 4.5 4 10 4s10-1.8 10-4V7" fill="#f4f7fb" stroke="#2f4a73" stroke-width="1.5"/>
//ICON <path d="M6 13c0 2.2 4.5 4 10 4s10-1.8 10-4M6 19c0 2.2 4.5 4 10 4s10-1.8 10-4" fill="none" stroke="#2f4a73" stroke-width="1.2"/>
//ICON <rect x="10" y="10" width="4" height="1.6" fill="#3a7bd5"/><rect x="15" y="10" width="7" height="1.6" fill="#8a96a8"/>
//ICON </svg>

//! SQLiteFreeViewer - Total Commander lister plugin (WLX) for SQLite 3 databases: a table dropdown, a query box, a grid
//! that fetches only the rows on screen (so a table of millions of rows opens at once and scrolls), a record view,
//! a database info page (tables, row counts, columns, schema), copy as TSV, search and a status bar. It carries a
//! current SQLite (rusqlite, bundled), so newer databases (STRICT tables, generated columns) open where older
//! plugins give up and Lister falls back to hex.
//!
//! Read-only and safe on live databases: opened with mode=ro (SQLite itself refuses any write, also from the
//! query box); when a writer holds a lock it reads what is on disk instead (immutable=1, shown in the status bar).
//! Each query stops after a second or two, so Lister never hangs.
//!
//!   rbang build SQLiteFreeViewer.rs                       # SQLiteFreeViewer.wlx64 and the install package SQLiteFreeViewer.zip
//!   rbang test SQLiteFreeViewer.rs                        # unit tests
//!   rbang test SQLiteFreeViewer.rs --ignored --nocapture  # opens the viewer window on a sample database
#![crate_type = "cdylib"]

const VERSION: &str = "0.3.0";

/// The full version from the builder (rbang, scoopix); a plain rustc or cargo build shows VERSION alone.
fn full_version() -> &'static str {
    option_env!("SCRIPT_VERSION").unwrap_or(VERSION)
}

/// Opening a database safely and turning values and schema into text.
mod render {
    use rusqlite::types::ValueRef;
    use rusqlite::{Connection, OpenFlags};
    use std::io::Read;
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// Widest a column is shown in the info page; longer values end with an ellipsis.
    pub const WIDTH: usize = 40;
    /// Longest a value is shown in a grid cell.
    pub const CELL_MAX: usize = 255;

    pub fn is_sqlite(path: &Path) -> bool {
        let mut head = [0u8; 16];
        std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == b"SQLite format 3\0"
    }

    /// `file:` URI for SQLite: forward slashes, and the characters that mean something in a URI escaped.
    pub fn uri(path: &Path, query: &str) -> String {
        let mut p = String::new();
        for c in path.to_string_lossy().chars() {
            match c {
                '\\' => p.push('/'),
                '%' => p.push_str("%25"),
                '?' => p.push_str("%3f"),
                '#' => p.push_str("%23"),
                ' ' => p.push_str("%20"),
                c => p.push(c),
            }
        }
        if !p.starts_with('/') {
            p.insert(0, '/');
        }
        format!("file:{p}?{query}")
    }

    pub const READ_ONLY: &str = "read-only";
    pub const ON_DISK: &str = "read-only, as it is on disk (the database is busy: locks and journal ignored)";

    /// Read-only; when that fails (a writer holds a lock, a hot journal, no write access for a WAL index) the
    /// file as it is on disk, ignoring locks and journals.
    pub fn open(path: &Path) -> rusqlite::Result<(Connection, &'static str)> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        // rusqlite waits up to 5 s on a busy database by default: Lister would freeze. Fall back at once instead.
        let normal = Connection::open_with_flags(uri(path, "mode=ro"), flags).and_then(|c| {
            c.busy_timeout(Duration::ZERO)?;
            c.query_row("select count(*) from sqlite_master", [], |r| r.get::<_, i64>(0)).map(|_| c)
        });
        match normal {
            Ok(c) => Ok((c, READ_ONLY)),
            Err(_) => Connection::open_with_flags(uri(path, "mode=ro&immutable=1"), flags).map(|c| {
                let _ = c.busy_timeout(Duration::ZERO);
                (c, ON_DISK)
            }),
        }
    }

    /// Stops any query that runs longer than its limit; `start` before each query.
    pub struct Deadline(Arc<Mutex<(Instant, Duration)>>);

    impl Deadline {
        pub fn on(conn: &Connection) -> Deadline {
            let state = Arc::new(Mutex::new((Instant::now(), Duration::from_secs(1))));
            let seen = state.clone();
            conn.progress_handler(10_000, Some(move || seen.lock().is_ok_and(|s| s.0.elapsed() > s.1)));
            Deadline(state)
        }
        pub fn start(&self, limit: Duration) {
            if let Ok(mut s) = self.0.lock() {
                *s = (Instant::now(), limit);
            }
        }
    }

    pub fn quote(name: &str) -> String {
        format!("\"{}\"", name.replace('"', "\"\""))
    }

    /// One value for a grid cell: NULL, numbers, text on one line (cut at CELL_MAX), blobs by size.
    pub fn cell(v: ValueRef) -> String {
        match v {
            ValueRef::Text(t) => fit(&one_line(&String::from_utf8_lossy(t)), CELL_MAX),
            other => full(other),
        }
    }

    /// One value in full (record view, copy): text as it is, blobs by size with text or the first bytes in hex.
    pub fn full(v: ValueRef) -> String {
        match v {
            ValueRef::Null => "NULL".into(),
            ValueRef::Integer(i) => i.to_string(),
            ValueRef::Real(f) => f.to_string(),
            ValueRef::Text(t) => String::from_utf8_lossy(t).into_owned(),
            ValueRef::Blob(b) => blob(b),
        }
    }

    pub fn blob(b: &[u8]) -> String {
        if b.starts_with(b"bplist00") {
            return format!("<bplist {} bytes>", b.len());
        }
        if let Ok(s) = std::str::from_utf8(b) {
            if !s.is_empty() && s.chars().all(|c| !c.is_control() || c == '\n' || c == '\t') {
                return format!("<blob {} bytes, text> {}", b.len(), fit(&one_line(s), 150));
            }
        }
        let hex: Vec<String> = b.iter().take(16).map(|x| format!("{x:02x}")).collect();
        format!("<blob {} bytes> {}{}", b.len(), hex.join(" "), if b.len() > 16 { " ..." } else { "" })
    }

    pub fn one_line(s: &str) -> String {
        s.replace('\r', "\\r").replace('\n', "\\n").replace('\t', "\\t")
    }

    /// CREATE statements on one line, whitespace runs collapsed.
    pub fn one_line_sql(s: &str) -> String {
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    pub fn fit(s: &str, width: usize) -> String {
        if s.chars().count() <= width {
            return s.to_string();
        }
        let mut t: String = s.chars().take(width.saturating_sub(1)).collect();
        t.push('…');
        t
    }

    fn pad(s: &str, width: usize) -> String {
        let n = s.chars().count();
        if n >= width { s.to_string() } else { format!("{s}{}", " ".repeat(width - n)) }
    }

    /// Aligned columns with a dashed line under the first row.
    pub fn grid(rows: &[Vec<String>], indent: &str, out: &mut String) {
        let n = rows.iter().map(|r| r.len()).max().unwrap_or(0);
        let widths: Vec<usize> =
            (0..n).map(|i| rows.iter().filter_map(|r| r.get(i)).map(|c| c.chars().count().min(WIDTH)).max().unwrap_or(0)).collect();
        for (k, row) in rows.iter().enumerate() {
            let line: Vec<String> = row.iter().zip(&widths).map(|(c, w)| pad(&fit(c, *w), *w)).collect();
            out.push_str(indent);
            out.push_str(line.join(" | ").trim_end());
            out.push('\n');
            if k == 0 {
                let dashes: Vec<String> = widths.iter().map(|w| "-".repeat(*w)).collect();
                out.push_str(indent);
                out.push_str(&dashes.join("-+-"));
                out.push('\n');
            }
        }
    }

    pub fn thousands(n: u64) -> String {
        let s = n.to_string();
        let mut out = String::new();
        for (i, c) in s.chars().enumerate() {
            if i > 0 && (s.len() - i) % 3 == 0 {
                out.push(',');
            }
            out.push(c);
        }
        out
    }

    /// Windows edit controls need CRLF.
    pub fn crlf(s: &str) -> String {
        s.replace("\r\n", "\n").replace('\n', "\r\n")
    }
}

/// The database behind a viewer: what is shown (a table or a query), its rows fetched a page at a time.
mod data {
    use crate::render::{self, Deadline, quote};
    use rusqlite::Connection;
    use std::collections::{BTreeMap, HashMap, VecDeque};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    /// Rows fetched at once.
    pub const PAGE: usize = 256;
    /// Pages kept; older ones are dropped and fetched again when scrolled back to.
    pub const CACHED_PAGES: usize = 64;
    /// Rows kept from a statement that cannot be paged (pragma, explain).
    pub const RAW_MAX: usize = 10_000;
    /// Rows copied at most at once.
    pub const COPY_MAX: usize = 50_000;

    const QUERY: Duration = Duration::from_secs(1);
    /// A page read may walk far (a jump into the middle of a huge table, or a query without rowids).
    const PAGE_READ: Duration = Duration::from_secs(3);
    const COUNT: Duration = Duration::from_secs(2);
    const SEARCH: Duration = Duration::from_secs(3);

    pub struct Item {
        pub kind: String,
        pub name: String,
    }

    #[derive(Clone, PartialEq, Debug)]
    pub enum Shown {
        Info,
        Table(usize),
        Query(String),
    }

    pub struct Data {
        pub path: PathBuf,
        conn: Connection,
        pub how: &'static str,
        deadline: Deadline,
        /// Tables, then views: what the dropdown offers.
        pub items: Vec<Item>,
        pub shown: Shown,
        pub columns: Vec<String>,
        /// Exact row count when known (counting stops after COUNT).
        pub count: Option<usize>,
        /// The SELECT being shown, paged with LIMIT/OFFSET; None for a statement kept whole in `pages`.
        sql: Option<String>,
        /// A table with rowids (the quoted name): paged by rowid instead, see `fetch_keyset`.
        keyset: Option<String>,
        /// Page -> every row of that page has a rowid above this. Kept for pages already seen, so going back to
        /// any of them, or near one, is an index lookup however deep it is.
        after: BTreeMap<usize, i64>,
        pages: HashMap<usize, Vec<Vec<String>>>,
        /// The rowids of the rows in `pages` (keyset tables only).
        rowids: HashMap<usize, Vec<i64>>,
        order: VecDeque<usize>,
        /// Rows seen so far and whether the end was reached (for an unknown count).
        seen: usize,
        exhausted: bool,
        pub error: Option<String>,
        pub note: Option<String>,
    }

    fn page_sql(sql: &str, page: usize) -> String {
        format!("select * from ({sql}) limit {PAGE} offset {}", page * PAGE)
    }

    impl Data {
        /// None when the file is not an SQLite 3 database.
        pub fn open(path: &Path) -> Option<Data> {
            if !render::is_sqlite(path) {
                return None;
            }
            let (conn, how) = render::open(path).ok()?;
            let deadline = Deadline::on(&conn);
            deadline.start(QUERY);
            let mut items: Vec<Item> = conn
                .prepare("select type, name from sqlite_master where type in ('table', 'view') order by type, name")
                .and_then(|mut s| s.query_map([], |r| Ok(Item { kind: r.get(0)?, name: r.get(1)? }))?.collect())
                .unwrap_or_default();
            items.sort_by(|a, b| (a.kind != "table", &a.name).cmp(&(b.kind != "table", &b.name)));
            let mut data = Data {
                path: path.to_path_buf(),
                conn,
                how,
                deadline,
                items,
                shown: Shown::Info,
                columns: Vec::new(),
                count: None,
                sql: None,
                keyset: None,
                after: BTreeMap::new(),
                pages: HashMap::new(),
                rowids: HashMap::new(),
                order: VecDeque::new(),
                seen: 0,
                exhausted: false,
                error: None,
                note: None,
            };
            if !data.items.is_empty() {
                data.show_table(0);
            }
            Some(data)
        }

        fn reset(&mut self) {
            self.columns.clear();
            self.count = None;
            self.sql = None;
            self.keyset = None;
            self.after.clear();
            self.pages.clear();
            self.rowids.clear();
            self.order.clear();
            self.seen = 0;
            self.exhausted = false;
            self.error = None;
            self.note = None;
        }

        pub fn show_info(&mut self) {
            self.reset();
            self.shown = Shown::Info;
        }

        pub fn show_table(&mut self, i: usize) {
            self.reset();
            self.shown = Shown::Table(i);
            if let Some((name, kind)) = self.items.get(i).map(|t| (quote(&t.name), t.kind.clone())) {
                let sql = format!("select * from {name}");
                if let Err(e) = self.set(&sql) {
                    self.error = Some(e);
                    return;
                }
                // Tables with rowids are paged by rowid (WITHOUT ROWID tables and views refuse `rowid`).
                if kind == "table" && self.conn.prepare(&format!("select rowid from {name} limit 0")).is_ok() {
                    self.keyset = Some(name);
                }
            }
        }

        /// Runs what the user typed. The connection is read-only: SQLite refuses any write.
        pub fn run_query(&mut self, text: &str) -> bool {
            self.reset();
            let sql = text.trim().trim_end_matches(';').trim().to_string();
            self.shown = Shown::Query(sql.clone());
            if sql.is_empty() {
                self.error = Some("type a query, e.g. select * from sqlite_master".into());
                return false;
            }
            match self.set(&sql) {
                Ok(()) => true,
                Err(e) => {
                    self.error = Some(e);
                    false
                }
            }
        }

        /// A SELECT is paged; any other statement (pragma, explain) is run once and kept whole (RAW_MAX rows).
        fn set(&mut self, sql: &str) -> Result<(), String> {
            self.deadline.start(QUERY);
            let paged = self.conn.prepare(&format!("select * from ({sql}) limit 0")).map(|s| s.column_names().iter().map(|c| c.to_string()).collect::<Vec<_>>());
            match paged {
                Ok(columns) => {
                    self.columns = columns;
                    self.sql = Some(sql.to_string());
                    self.deadline.start(COUNT);
                    self.count = self
                        .conn
                        .query_row(&format!("select count(*) from ({sql})"), [], |r| r.get::<_, i64>(0))
                        .ok()
                        .map(|n| n as usize);
                    if self.count.is_none() {
                        self.note = Some("counting stopped after 2 s: the grid grows while you scroll".into());
                    }
                    Ok(())
                }
                Err(_) => {
                    let mut stmt = self.conn.prepare(sql).map_err(|e| e.to_string())?;
                    if !stmt.readonly() {
                        return Err("this viewer is read-only: only queries that read are run".into());
                    }
                    self.columns = stmt.column_names().iter().map(|c| c.to_string()).collect();
                    let n = self.columns.len();
                    let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
                    let mut all = Vec::new();
                    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
                        all.push((0..n).map(|i| row.get_ref(i).map(render::cell).unwrap_or_default()).collect());
                        if all.len() == RAW_MAX {
                            self.note = Some(format!("first {RAW_MAX} rows"));
                            break;
                        }
                    }
                    self.count = Some(all.len());
                    for (p, chunk) in all.chunks(PAGE).enumerate() {
                        self.pages.insert(p, chunk.to_vec());
                    }
                    Ok(())
                }
            }
        }

        /// Rows the grid shows: the count, or for an unknown count what was seen plus a page while more come.
        pub fn rows(&self) -> usize {
            match (self.count, &self.sql) {
                (Some(n), _) => n,
                (None, None) => 0,
                (None, Some(_)) if self.exhausted => self.seen,
                (None, Some(_)) => self.seen + PAGE,
            }
        }

        fn fetch(&mut self, sql: &str, page: usize, cells: fn(rusqlite::types::ValueRef) -> String) -> Vec<Vec<String>> {
            self.deadline.start(PAGE_READ);
            let n = self.columns.len();
            let rows = self.conn.prepare(&page_sql(sql, page)).and_then(|mut s| {
                let mut rows = s.query([])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push((0..n).map(|i| row.get_ref(i).map(cells).unwrap_or_default()).collect());
                }
                Ok(out)
            });
            rows.unwrap_or_else(|e| {
                self.note = Some(format!("rows from {} on not read: {e}", page * PAGE + 1));
                Vec::new()
            })
        }

        /// One page of a rowid table, in rowid order. Starts from the nearest page already seen at or before it
        /// (`rowid > after`, an index lookup) and skips the pages in between; when the end is nearer, reads
        /// backwards from the last row instead. So scrolling, going back, and jumps to the end are instant at any
        /// depth; only a first jump into the middle of a huge table walks part of it, once.
        fn fetch_keyset(&mut self, table: &str, page: usize) -> (Vec<Vec<String>>, Vec<i64>) {
            let n = self.columns.len();
            let (known, after) = self.after.range(..=page).next_back().map(|(p, a)| (*p, *a)).unwrap_or((0, i64::MIN));
            let skip_front = (page - known) * PAGE;
            // Rows after this page, when the count is known: reading backwards skips those.
            let behind = self.count.map(|c| c.saturating_sub((page + 1) * PAGE));
            let (sql, reverse) = match (behind, self.count) {
                (Some(behind), Some(count)) if behind < skip_front => {
                    let len = count.saturating_sub(page * PAGE).min(PAGE);
                    (format!("select rowid, * from {table} where rowid > ?1 order by rowid desc limit {len} offset {behind}"), true)
                }
                _ => (format!("select rowid, * from {table} where rowid > ?1 order by rowid limit {PAGE} offset {skip_front}"), false),
            };
            // Backwards reads start from the end: no lower bound.
            let bound = if reverse { i64::MIN } else { after };
            self.deadline.start(PAGE_READ);
            let read = self.conn.prepare(&sql).and_then(|mut s| {
                let mut rows = s.query([bound])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    let id: i64 = row.get(0)?;
                    out.push((id, (1..=n).map(|i| row.get_ref(i).map(render::cell).unwrap_or_default()).collect::<Vec<String>>()));
                }
                Ok(out)
            });
            let mut rows = read.unwrap_or_else(|e| {
                self.note = Some(format!("rows from {} on not read: {e}", page * PAGE + 1));
                Vec::new()
            });
            if reverse {
                rows.reverse();
            }
            if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
                self.after.insert(page, first.0 - 1);
                if rows.len() == PAGE {
                    self.after.insert(page + 1, last.0);
                }
            }
            rows.into_iter().map(|(id, cells)| (cells, id)).unzip()
        }

        fn page(&mut self, page: usize) -> Option<&Vec<Vec<String>>> {
            if !self.pages.contains_key(&page) {
                let sql = self.sql.clone()?;
                let rows = match self.keyset.clone() {
                    Some(table) => {
                        let (rows, ids) = self.fetch_keyset(&table, page);
                        self.rowids.insert(page, ids);
                        rows
                    }
                    None => self.fetch(&sql, page, render::cell),
                };
                let end = page * PAGE + rows.len();
                self.seen = self.seen.max(end);
                if rows.len() < PAGE {
                    self.exhausted = true;
                }
                if self.pages.len() >= CACHED_PAGES {
                    if let Some(old) = self.order.pop_front() {
                        self.pages.remove(&old);
                        self.rowids.remove(&old);
                    }
                }
                self.pages.insert(page, rows);
                self.order.push_back(page);
            }
            self.pages.get(&page)
        }

        /// The grid text of one cell ("" past the end).
        pub fn cell(&mut self, row: usize, col: usize) -> String {
            self.page(row / PAGE).and_then(|p| p.get(row % PAGE)).and_then(|r| r.get(col)).cloned().unwrap_or_default()
        }

        /// The rowid of a row of a keyset table (reads its page when needed).
        fn rowid(&mut self, row: usize) -> Option<i64> {
            self.keyset.as_ref()?;
            self.page(row / PAGE)?;
            self.rowids.get(&(row / PAGE)).and_then(|ids| ids.get(row % PAGE)).copied()
        }

        fn full_row(&mut self, row: usize) -> Option<Vec<String>> {
            if let (Some(table), Some(id)) = (self.keyset.clone(), self.rowid(row)) {
                self.deadline.start(QUERY);
                let n = self.columns.len();
                return self
                    .conn
                    .query_row(&format!("select * from {table} where rowid = ?1"), [id], |r| Ok((0..n).map(|i| r.get_ref(i).map(render::full).unwrap_or_default()).collect()))
                    .ok();
            }
            match self.sql.clone() {
                Some(sql) => {
                    self.deadline.start(QUERY);
                    let n = self.columns.len();
                    self.conn
                        .query_row(&format!("select * from ({sql}) limit 1 offset {row}"), [], |r| {
                            Ok((0..n).map(|i| r.get_ref(i).map(render::full).unwrap_or_default()).collect())
                        })
                        .ok()
                }
                None => self.pages.get(&(row / PAGE)).and_then(|p| p.get(row % PAGE)).cloned(),
            }
        }

        /// One row as `column: value` lines, values in full.
        pub fn record(&mut self, row: usize) -> String {
            let Some(values) = self.full_row(row) else { return format!("row {} could not be read", row + 1) };
            let width = self.columns.iter().map(|c| c.chars().count()).max().unwrap_or(0);
            let mut out = format!("{}  -  row {} of {}  (Enter or Backspace: back to the grid)\n\n", self.title(), row + 1, render::thousands(self.rows() as u64));
            for (c, v) in self.columns.iter().zip(values) {
                let pad = " ".repeat(width - c.chars().count());
                let v = v.replace('\n', &format!("\n{}", " ".repeat(width + 2)));
                out.push_str(&format!("{c}{pad}  {v}\n"));
            }
            out
        }

        /// The given rows with a header line, values in full, tab separated (tabs and line breaks escaped).
        pub fn tsv(&mut self, rows: &[usize]) -> String {
            let mut out = self.columns.join("\t");
            out.push('\n');
            let sql = self.sql.clone();
            let mut k = 0;
            while k < rows.len().min(COPY_MAX) {
                let start = rows[k];
                // Consecutive rows come from one query: a whole selection is a few page reads, not one per row.
                let mut end = k;
                while end + 1 < rows.len().min(COPY_MAX) && rows[end + 1] == rows[end] + 1 && end + 1 - k < PAGE {
                    end += 1;
                }
                // A keyset table: the run's rows are exactly the rowids from its first to its last row.
                let range = match (self.keyset.clone(), self.rowid(start), self.rowid(rows[end])) {
                    (Some(t), Some(a), Some(b)) => Some(format!("select * from {t} where rowid between {a} and {b} order by rowid")),
                    _ => None,
                };
                let lines: Vec<Vec<String>> = match &sql {
                    Some(sql) => {
                        self.deadline.start(PAGE_READ);
                        let n = self.columns.len();
                        let q = range.unwrap_or_else(|| format!("select * from ({sql}) limit {} offset {start}", end - k + 1));
                        self.conn
                            .prepare(&q)
                            .and_then(|mut s| {
                                let mut r = s.query([])?;
                                let mut v = Vec::new();
                                while let Some(row) = r.next()? {
                                    v.push((0..n).map(|i| row.get_ref(i).map(render::full).unwrap_or_default()).collect());
                                }
                                Ok(v)
                            })
                            .unwrap_or_default()
                    }
                    None => (k..=end).filter_map(|j| self.pages.get(&(rows[j] / PAGE)).and_then(|p| p.get(rows[j] % PAGE)).cloned()).collect(),
                };
                for line in lines {
                    let cells: Vec<String> = line.iter().map(|c| render::one_line(c)).collect();
                    out.push_str(&cells.join("\t"));
                    out.push('\n');
                }
                k = end + 1;
            }
            out
        }

        /// The next row (after `from`, or before it backwards) with a cell containing `needle`; searches for at
        /// most SEARCH. Err(row reached) when time ran out.
        pub fn find(&mut self, from: Option<usize>, backwards: bool, needle: &str, case: bool) -> Result<Option<usize>, usize> {
            let needle = if case { needle.to_string() } else { needle.to_lowercase() };
            let started = Instant::now();
            let mut row = match (from, backwards) {
                (None, false) => 0,
                (None, true) => self.rows(),
                (Some(r), false) => r + 1,
                (Some(r), true) => r,
            };
            loop {
                if backwards {
                    if row == 0 {
                        return Ok(None);
                    }
                    row -= 1;
                } else if row >= self.rows() {
                    return Ok(None);
                }
                if started.elapsed() > SEARCH {
                    return Err(row);
                }
                let n = self.columns.len();
                let hit = (0..n).any(|c| {
                    let text = self.cell(row, c);
                    if case { text.contains(&needle) } else { text.to_lowercase().contains(&needle) }
                });
                if hit {
                    return Ok(Some(row));
                }
                if !backwards {
                    row += 1;
                }
            }
        }

        pub fn title(&self) -> String {
            match &self.shown {
                Shown::Info => "database info".into(),
                Shown::Table(i) => self.items.get(*i).map(|t| format!("{} {}", t.kind, t.name)).unwrap_or_default(),
                Shown::Query(_) => "query".into(),
            }
        }

        pub fn status(&self) -> String {
            let place = match &self.shown {
                Shown::Info => format!("{} tables and views", self.items.len()),
                Shown::Table(i) => format!("{} {}/{}: {}", self.items.get(*i).map_or("table", |t| t.kind.as_str()), i + 1, self.items.len(), self.items.get(*i).map_or("", |t| t.name.as_str())),
                Shown::Query(_) => "query".into(),
            };
            let what = match (&self.error, &self.shown) {
                (Some(e), _) => format!("error: {e}"),
                (None, Shown::Info) => String::new(),
                (None, _) => {
                    let rows = match self.count {
                        Some(n) => render::thousands(n as u64),
                        None if self.exhausted => render::thousands(self.seen as u64),
                        None => format!("{}+", render::thousands(self.seen as u64)),
                    };
                    format!("{rows} rows, {} columns", self.columns.len())
                }
            };
            let mut parts = vec![place];
            if !what.is_empty() {
                parts.push(what);
            }
            if let Some(n) = &self.note {
                parts.push(n.clone());
            }
            parts.push(format!("SQLite {}, {}", rusqlite::version(), self.how));
            parts.join("  ·  ")
        }

        /// The info page: file facts, tables with row and column counts, each table's columns and schema, views,
        /// indexes and triggers.
        pub fn info(&mut self) -> String {
            let name = self.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let size = std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
            let pragma = |conn: &Connection, p: &str| {
                conn.query_row(&format!("pragma {p}"), [], |r| r.get_ref(0).map(render::full)).unwrap_or_else(|_| "?".into())
            };
            self.deadline.start(QUERY);
            let mut out = format!(
                "{name}  -  SQLite 3 database, {} bytes  -  SQLiteFreeViewer {} (SQLite {})\nopened {}; page size {}, {} pages, journal {}, encoding {}, user_version {}\n",
                render::thousands(size),
                crate::full_version(),
                rusqlite::version(),
                self.how,
                pragma(&self.conn, "page_size"),
                pragma(&self.conn, "page_count"),
                pragma(&self.conn, "journal_mode"),
                pragma(&self.conn, "encoding"),
                pragma(&self.conn, "user_version"),
            );
            struct Obj {
                kind: String,
                name: String,
                table: String,
                sql: String,
            }
            self.deadline.start(QUERY);
            let objects: Vec<Obj> = self
                .conn
                .prepare("select type, name, tbl_name, coalesce(sql, '') from sqlite_master order by type, name")
                .and_then(|mut s| s.query_map([], |r| Ok(Obj { kind: r.get(0)?, name: r.get(1)?, table: r.get(2)?, sql: r.get(3)? }))?.collect())
                .unwrap_or_default();
            let tables: Vec<&Obj> = objects.iter().filter(|o| o.kind == "table").collect();
            let mut overview = vec![vec!["table".to_string(), "rows".into(), "columns".into()]];
            let mut details = String::new();
            for t in &tables {
                self.deadline.start(QUERY);
                let rows = self
                    .conn
                    .query_row(&format!("select count(*) from {}", quote(&t.name)), [], |r| r.get::<_, i64>(0))
                    .map(|n| render::thousands(n as u64))
                    .unwrap_or_else(|_| "?".into());
                let mut cols = vec![vec!["column".to_string(), "type".into(), "not null".into(), "key".into(), "default".into()]];
                if let Ok(mut s) = self.conn.prepare(&format!("pragma table_xinfo({})", quote(&t.name))) {
                    let _ = s
                        .query_map([], |r| {
                            Ok(vec![
                                r.get::<_, String>(1)?,
                                r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                                if r.get::<_, i64>(3)? != 0 { "yes".into() } else { String::new() },
                                match r.get::<_, i64>(5)? {
                                    0 => String::new(),
                                    k => format!("primary {k}"),
                                },
                                r.get_ref(4).map(render::full).map(|d| if d == "NULL" { String::new() } else { d }).unwrap_or_default(),
                            ])
                        })
                        .map(|it| cols.extend(it.flatten()));
                }
                overview.push(vec![t.name.clone(), rows.clone(), (cols.len() - 1).to_string()]);
                details.push_str(&format!("\n== {} ({rows} rows) ==\n", t.name));
                render::grid(&cols, "", &mut details);
                details.push_str(&format!("{}\n", render::one_line_sql(&t.sql)));
            }
            out.push_str(&format!("\nTables ({}):\n", tables.len()));
            render::grid(&overview, "  ", &mut out);
            out.push_str(&details);
            for (kind, title) in [("view", "Views"), ("index", "Indexes"), ("trigger", "Triggers")] {
                let list: Vec<&Obj> = objects.iter().filter(|o| o.kind == kind).collect();
                if list.is_empty() {
                    continue;
                }
                out.push_str(&format!("\n== {title} ({}) ==\n", list.len()));
                for o in list {
                    let sql = if o.sql.is_empty() { "(created automatically for a key or unique constraint)".into() } else { render::one_line_sql(&o.sql) };
                    out.push_str(&format!("{} on {}: {sql}\n", o.name, o.table));
                }
            }
            out
        }
    }
}

/// Small helpers for the read-only text panel (info page, record view).
mod window {
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Gdi::{CLEARTYPE_QUALITY, CreateFontW, DEFAULT_CHARSET, FF_MODERN, FIXED_PITCH, FW_NORMAL};
    use windows_sys::Win32::UI::Controls::{EM_GETSEL, EM_SCROLLCARET, EM_SETSEL};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowTextLengthW, GetWindowTextW, SendMessageW};
    use windows_sys::w;

    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn mono_font() -> isize {
        static FONT: OnceLock<isize> = OnceLock::new();
        // SAFETY: creates one GDI font for all viewer windows; kept for the life of the plugin.
        *FONT.get_or_init(|| unsafe {
            CreateFontW(-14, 0, 0, 0, FW_NORMAL as i32, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, (FIXED_PITCH | FF_MODERN) as u32, w!("Consolas")) as isize
        })
    }

    /// The window's text as UTF-16.
    pub fn text(edit: HWND) -> Vec<u16> {
        // SAFETY: the buffer is sized from GetWindowTextLengthW plus the terminator.
        unsafe {
            let len = GetWindowTextLengthW(edit).max(0) as usize;
            let mut buf = vec![0u16; len + 1];
            let n = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
            buf.truncate(n);
            buf
        }
    }

    pub fn selection(edit: HWND) -> (usize, usize) {
        let (mut start, mut end) = (0u32, 0u32);
        // SAFETY: EM_GETSEL writes two DWORDs.
        unsafe { SendMessageW(edit, EM_GETSEL, &mut start as *mut u32 as usize, &mut end as *mut u32 as isize) };
        (start as usize, end as usize)
    }

    pub fn select(edit: HWND, start: usize, end: usize) {
        // SAFETY: plain messages to our edit control.
        unsafe {
            SendMessageW(edit, EM_SETSEL, start, end as isize);
            SendMessageW(edit, EM_SCROLLCARET, 0, 0);
        }
    }
}

/// Text search the way Lister asks for it (F7, then F3 / Shift+F3 to repeat).
mod search {
    pub const FIRST: i32 = 1;
    pub const MATCH_CASE: i32 = 2;
    pub const WHOLE_WORDS: i32 = 4;
    pub const BACKWARDS: i32 = 8;

    fn fold(c: u16, case: bool) -> u16 {
        if case {
            return c;
        }
        char::from_u32(u32::from(c))
            .and_then(|ch| {
                let mut l = ch.to_lowercase();
                match (l.next(), l.next()) {
                    (Some(one), None) if (one as u32) <= 0xFFFF => Some(one as u32 as u16),
                    _ => None,
                }
            })
            .unwrap_or(c)
    }

    fn word(c: u16) -> bool {
        char::from_u32(u32::from(c)).is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
    }

    /// The (start, end) of the next match in `text`, searching from `from` (forwards) or before it (backwards).
    pub fn find(text: &[u16], needle: &[u16], from: usize, flags: i32) -> Option<(usize, usize)> {
        if needle.is_empty() || needle.len() > text.len() {
            return None;
        }
        let case = flags & MATCH_CASE != 0;
        let at = |i: usize| {
            text[i..i + needle.len()].iter().zip(needle).all(|(a, b)| fold(*a, case) == fold(*b, case))
                && (flags & WHOLE_WORDS == 0
                    || ((i == 0 || !word(text[i - 1])) && (i + needle.len() == text.len() || !word(text[i + needle.len()]))))
        };
        let last = text.len() - needle.len();
        let hit = if flags & BACKWARDS != 0 {
            (0..=from.min(last + 1).saturating_sub(1).min(last)).rev().find(|&i| at(i) && i < from)
        } else {
            (from.min(last + 1)..=last).find(|&i| at(i))
        };
        hit.map(|i| (i, i + needle.len()))
    }
}

/// The viewer window: table dropdown and query box on top, the grid (a virtual list view: rows are asked for as
/// they come on screen) or the text panel in the middle, a status bar below.
mod ui {
    use crate::data::{Data, Shown};
    use crate::{render, window};
    use std::cell::{Cell, RefCell};
    use std::path::Path;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{DEFAULT_GUI_FONT, GetStockObject, InvalidateRect};
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    use windows_sys::Win32::UI::Controls::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus, VK_BACK, VK_ESCAPE, VK_F2, VK_F7, VK_RETURN, VK_TAB};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    use windows_sys::w;

    const WM_ROWS: u32 = WM_APP + 1;
    const WM_FOCUS: u32 = WM_APP + 2;

    /// The grid, or the text panel when it is shown.
    fn focus_main(v: &Viewer) {
        // SAFETY: focus one of our own controls.
        unsafe { SetFocus(if v.mode.get() == Mode::Grid { v.list } else { v.text }) };
    }
    const TOP: i32 = 34;
    const ODD_ROW: u32 = 0x00F6_F2EE; // BGR: a light blue-grey for every second row
    const CF_UNICODETEXT: u32 = 13;

    #[derive(Clone, Copy, PartialEq)]
    enum Mode {
        Grid,
        Text,
        Record,
    }

    pub struct Viewer {
        data: RefCell<Data>,
        hwnd: HWND,
        pub list: HWND,
        combo: HWND,
        query: HWND,
        status: HWND,
        text: HWND,
        mode: Cell<Mode>,
        shown_rows: Cell<usize>,
    }

    fn module() -> windows_sys::Win32::Foundation::HINSTANCE {
        // SAFETY: the module of this DLL's host process; only used to create windows.
        unsafe { GetModuleHandleW(std::ptr::null()) }
    }

    /// The list view, status bar and combo box classes (system classes: nothing of ours is registered).
    ///
    /// No window class of our own: Total Commander unloads a lister plugin when Lister closes, and a class
    /// registered by the plugin stays behind with its window procedure pointing into the unloaded DLL. The next
    /// view then got that stale class and Total Commander crashed (access violation in ntdll). The container is a
    /// plain STATIC control with a subclass instead, and every subclass is removed in WM_NCDESTROY.
    fn init_controls() {
        static DONE: OnceLock<()> = OnceLock::new();
        DONE.get_or_init(|| {
            // SAFETY: registers the common control classes in comctl32 (a system DLL), once per plugin load.
            unsafe {
                let icc = INITCOMMONCONTROLSEX { dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES | ICC_BAR_CLASSES | ICC_STANDARD_CLASSES };
                InitCommonControlsEx(&icc);
            }
        });
    }

    fn child(class: *const u16, text: &str, style: u32, ex: u32, parent: HWND, id: usize) -> HWND {
        let text = window::wide(text);
        // SAFETY: plain child window creation; the control belongs to `parent`.
        unsafe {
            let h = CreateWindowExW(ex, class, text.as_ptr(), WS_CHILD | style, 0, 0, 10, 10, parent, id as HMENU, module(), std::ptr::null());
            SendMessageW(h, WM_SETFONT, GetStockObject(DEFAULT_GUI_FONT) as usize, 1);
            h
        }
    }

    /// The viewer for `path` inside Lister's window `parent`, or null when it is not an SQLite database.
    pub fn create(parent: HWND, path: &Path, wrap: bool) -> HWND {
        let Some(data) = Data::open(path) else { return std::ptr::null_mut() };
        init_controls();
        // SAFETY: Win32 window creation on Lister's thread; the viewer state lives in a Box owned by the window
        // (GWLP_USERDATA) and freed in WM_NCDESTROY.
        unsafe {
            let mut rect: RECT = std::mem::zeroed();
            GetClientRect(parent, &mut rect);
            let hwnd = CreateWindowExW(0, w!("STATIC"), std::ptr::null(), WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN, 0, 0, rect.right - rect.left, rect.bottom - rect.top, parent, std::ptr::null_mut(), module(), std::ptr::null());
            if hwnd.is_null() {
                return hwnd;
            }
            const SS_CENTERIMAGE: u32 = 0x200; // static text centred vertically
            let label = child(w!("STATIC"), "Table:", WS_VISIBLE | SS_CENTERIMAGE, 0, hwnd, 10);
            let _ = label;
            let combo = child(WC_COMBOBOXW, "", WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32, 0, hwnd, 11);
            let query = child(w!("EDIT"), "", WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32, WS_EX_CLIENTEDGE, hwnd, 12);
            let cue = window::wide("SQL query, Enter runs it (read-only)");
            SendMessageW(query, EM_SETCUEBANNER, 1, cue.as_ptr() as isize);
            let list = child(WC_LISTVIEWW, "", WS_VISIBLE | WS_TABSTOP | LVS_REPORT | LVS_OWNERDATA | LVS_SHOWSELALWAYS, WS_EX_CLIENTEDGE, hwnd, 13);
            let ex = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_HEADERDRAGDROP;
            SendMessageW(list, LVM_SETEXTENDEDLISTVIEWSTYLE, ex as usize, ex as isize);
            let mut tstyle = WS_VSCROLL | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL | ES_NOHIDESEL) as u32;
            if !wrap {
                tstyle |= WS_HSCROLL | ES_AUTOHSCROLL as u32;
            }
            let text = child(w!("EDIT"), "", tstyle, WS_EX_CLIENTEDGE, hwnd, 14);
            SendMessageW(text, WM_SETFONT, window::mono_font() as usize, 1);
            SendMessageW(text, EM_SETLIMITTEXT, 0, 0);
            let status = child(STATUSCLASSNAMEW, "", WS_VISIBLE, 0, hwnd, 15);

            let viewer = Box::new(Viewer { data: RefCell::new(data), hwnd, list, combo, query, status, text, mode: Cell::new(Mode::Grid), shown_rows: Cell::new(0) });
            let ptr = Box::into_raw(viewer);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
            SetWindowSubclass(hwnd, Some(container), 0, 0);
            for (h, id) in [(list, 1), (query, 2), (combo, 3), (text, 4)] {
                SetWindowSubclass(h, Some(keys), id, ptr as usize);
            }
            let v = &*ptr;
            let entries: Vec<String> = {
                let d = v.data.borrow();
                std::iter::once("(database info)".to_string())
                    .chain(d.items.iter().map(|i| if i.kind == "table" { i.name.clone() } else { format!("{}  (view)", i.name) }))
                    .collect()
            };
            for e in entries {
                let e = window::wide(&e);
                SendMessageW(combo, CB_ADDSTRING, 0, e.as_ptr() as isize);
            }
            layout(v);
            refresh(v);
            // Keys go to the grid (arrows move through rows), not the dropdown (arrows would switch tables). Again
            // after Lister has finished its own setup, which may move the focus.
            focus_main(v);
            PostMessageW(hwnd, WM_FOCUS, 0, 0);
            hwnd
        }
    }

    /// The viewer of a window made by create().
    pub fn viewer<'a>(hwnd: HWND) -> Option<&'a Viewer> {
        // SAFETY: GWLP_USERDATA of our class holds the Box<Viewer> pointer until WM_NCDESTROY clears it.
        unsafe {
            let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Viewer;
            if p.is_null() { None } else { Some(&*p) }
        }
    }

    fn layout(v: &Viewer) {
        // SAFETY: moves our own child windows.
        unsafe {
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(v.hwnd, &mut r);
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            SendMessageW(v.status, WM_SIZE, 0, 0);
            let mut s: RECT = std::mem::zeroed();
            GetWindowRect(v.status, &mut s);
            let sh = s.bottom - s.top;
            let label = GetDlgItem(v.hwnd, 10);
            MoveWindow(label, 8, 6, 40, 22, 1);
            MoveWindow(v.combo, 50, 6, 260, 400, 1);
            MoveWindow(v.query, 320, 6, (w - 328).max(60), 23, 1);
            for c in [v.list, v.text] {
                MoveWindow(c, 0, TOP, w, (h - TOP - sh).max(0), 1);
            }
        }
    }

    fn set_status(v: &Viewer, text: &str) {
        let t = window::wide(text);
        // SAFETY: status bar part 0.
        unsafe { SendMessageW(v.status, SB_SETTEXTW, 0, t.as_ptr() as isize) };
    }

    fn show(v: &Viewer, mode: Mode) {
        v.mode.set(mode);
        // SAFETY: show/hide our own children.
        unsafe {
            ShowWindow(v.list, if mode == Mode::Grid { SW_SHOW } else { SW_HIDE });
            ShowWindow(v.text, if mode == Mode::Grid { SW_HIDE } else { SW_SHOW });
        }
    }

    fn set_text(v: &Viewer, text: &str) {
        let t = window::wide(&render::crlf(text));
        // SAFETY: our edit control.
        unsafe { SetWindowTextW(v.text, t.as_ptr()) };
    }

    /// After the data changed: dropdown selection, columns, row count, status, grid or text.
    fn refresh(v: &Viewer) {
        let (shown, columns, widths, rows, status, info) = {
            let Ok(mut d) = v.data.try_borrow_mut() else { return };
            let info = if d.shown == Shown::Info { Some(d.info()) } else { None };
            let columns = d.columns.clone();
            // Widths from the header and the first rows on screen, in characters.
            let sample = d.rows().min(40);
            let widths: Vec<i32> = (0..columns.len())
                .map(|c| {
                    let longest = (0..sample).map(|r| d.cell(r, c).chars().count()).max().unwrap_or(0).max(columns[c].chars().count());
                    (longest.min(40) as i32) * 7 + 16
                })
                .collect();
            (d.shown.clone(), columns, widths, d.rows(), d.status(), info)
        };
        // SAFETY: messages to our own controls; no RefCell borrow is held while they run.
        unsafe {
            let sel = match &shown {
                Shown::Info => 0,
                Shown::Table(i) => *i as isize + 1,
                Shown::Query(_) => -1,
            };
            SendMessageW(v.combo, CB_SETCURSEL, sel as usize, 0);
            while SendMessageW(v.list, LVM_DELETECOLUMN, 0, 0) != 0 {}
            for (i, (name, width)) in columns.iter().zip(&widths).enumerate() {
                let mut text = window::wide(name);
                let col = LVCOLUMNW { mask: LVCF_TEXT | LVCF_WIDTH, fmt: 0, cx: *width, pszText: text.as_mut_ptr(), cchTextMax: 0, iSubItem: 0, iImage: 0, iOrder: 0, cxMin: 0, cxDefault: 0, cxIdeal: 0 };
                SendMessageW(v.list, LVM_INSERTCOLUMNW, i, &col as *const LVCOLUMNW as isize);
            }
            v.shown_rows.set(rows);
            SendMessageW(v.list, LVM_SETITEMCOUNT, rows, 0);
            select_row(v, if rows > 0 { Some(0) } else { None });
            InvalidateRect(v.list, std::ptr::null(), 1);
        }
        set_status(v, &status);
        match info {
            Some(text) => {
                set_text(v, &text);
                show(v, Mode::Text);
            }
            None => show(v, Mode::Grid),
        }
    }

    fn select_row(v: &Viewer, row: Option<usize>) {
        // SAFETY: LVM_SETITEMSTATE with a valid LVITEMW; -1 = all items.
        unsafe {
            let mut clear: LVITEMW = std::mem::zeroed();
            clear.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
            SendMessageW(v.list, LVM_SETITEMSTATE, usize::MAX, &clear as *const LVITEMW as isize);
            if let Some(r) = row {
                let mut it: LVITEMW = std::mem::zeroed();
                it.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
                it.state = LVIS_SELECTED | LVIS_FOCUSED;
                SendMessageW(v.list, LVM_SETITEMSTATE, r, &it as *const LVITEMW as isize);
                SendMessageW(v.list, LVM_ENSUREVISIBLE, r, 0);
            }
        }
    }

    fn selected(v: &Viewer) -> Vec<usize> {
        let mut out = Vec::new();
        let mut at: isize = -1;
        // SAFETY: LVM_GETNEXTITEM walks the selection.
        unsafe {
            loop {
                at = SendMessageW(v.list, LVM_GETNEXTITEM, at as usize, LVNI_SELECTED as isize);
                if at < 0 || out.len() >= crate::data::COPY_MAX {
                    break;
                }
                out.push(at as usize);
            }
        }
        out
    }

    fn focused(v: &Viewer) -> Option<usize> {
        // SAFETY: LVM_GETNEXTITEM for the focused item.
        let at = unsafe { SendMessageW(v.list, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize) };
        if at >= 0 { Some(at as usize) } else { selected(v).first().copied() }
    }

    pub fn show_table(v: &Viewer, combo_index: usize) {
        {
            let Ok(mut d) = v.data.try_borrow_mut() else { return };
            if combo_index == 0 { d.show_info() } else { d.show_table(combo_index - 1) }
        }
        refresh(v);
    }

    pub fn run_query(v: &Viewer, sql: &str) {
        {
            let Ok(mut d) = v.data.try_borrow_mut() else { return };
            d.run_query(sql);
        }
        refresh(v);
        // SAFETY: focus our grid.
        unsafe { SetFocus(v.list) };
    }

    fn open_record(v: &Viewer) {
        let Some(row) = focused(v) else { return };
        let text = {
            let Ok(mut d) = v.data.try_borrow_mut() else { return };
            d.record(row)
        };
        set_text(v, &text);
        show(v, Mode::Record);
        // SAFETY: focus the text panel.
        unsafe { SetFocus(v.text) };
    }

    fn close_record(v: &Viewer) {
        show(v, Mode::Grid);
        // SAFETY: focus the grid.
        unsafe { SetFocus(v.list) };
    }

    pub fn copy(v: &Viewer) {
        if v.mode.get() != Mode::Grid {
            // SAFETY: the edit control copies its selection.
            unsafe { SendMessageW(v.text, WM_COPY, 0, 0) };
            return;
        }
        let rows = selected(v);
        if rows.is_empty() {
            return;
        }
        let text = {
            let Ok(mut d) = v.data.try_borrow_mut() else { return };
            d.tsv(&rows)
        };
        clipboard(v.hwnd, &render::crlf(&text));
        set_status(v, &format!("{} rows copied as TSV (tab separated, with the column names)", rows.len()));
    }

    pub fn select_all(v: &Viewer) {
        // SAFETY: select all items (-1) or all text.
        unsafe {
            if v.mode.get() == Mode::Grid {
                let mut it: LVITEMW = std::mem::zeroed();
                it.stateMask = LVIS_SELECTED;
                it.state = LVIS_SELECTED;
                SendMessageW(v.list, LVM_SETITEMSTATE, usize::MAX, &it as *const LVITEMW as isize);
            } else {
                SendMessageW(v.text, EM_SETSEL, 0, -1);
            }
        }
    }

    fn clipboard(owner: HWND, text: &str) {
        let wide = window::wide(text);
        // SAFETY: standard clipboard sequence; the global memory belongs to the clipboard after SetClipboardData.
        unsafe {
            if OpenClipboard(owner) == 0 {
                return;
            }
            EmptyClipboard();
            let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
            if !mem.is_null() {
                let p = GlobalLock(mem) as *mut u16;
                if !p.is_null() {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                    GlobalUnlock(mem);
                    SetClipboardData(CF_UNICODETEXT, mem as _);
                }
            }
            CloseClipboard();
        }
    }

    /// F7 search: in the grid from the selected row on, in the text panel from the selection on.
    pub fn search(v: &Viewer, needle: &str, flags: i32) -> bool {
        use crate::search::{BACKWARDS, FIRST, MATCH_CASE};
        let first = flags & FIRST != 0;
        let backwards = flags & BACKWARDS != 0;
        if v.mode.get() != Mode::Grid {
            let needle: Vec<u16> = needle.encode_utf16().collect();
            let text = window::text(v.text);
            let (start, end) = window::selection(v.text);
            let from = match (first, backwards) {
                (true, false) => 0,
                (true, true) => text.len(),
                (false, false) => end,
                (false, true) => start,
            };
            return match crate::search::find(&text, &needle, from, flags) {
                Some((s, e)) => {
                    window::select(v.text, s, e);
                    true
                }
                None => false,
            };
        }
        let from = if first { None } else { focused(v) };
        let found = {
            let Ok(mut d) = v.data.try_borrow_mut() else { return false };
            d.find(from, backwards, needle, flags & MATCH_CASE != 0)
        };
        match found {
            Ok(Some(row)) => {
                select_row(v, Some(row));
                true
            }
            Ok(None) => false,
            Err(reached) => {
                set_status(v, &format!("search stopped after 3 s at row {}: F3 continues from the selected row", reached + 1));
                select_row(v, Some(reached));
                false
            }
        }
    }

    /// Keys Lister uses that a control should pass on (close, next/previous file, view modes, search).
    fn for_lister(key: u32, typing: bool) -> bool {
        key == u32::from(VK_ESCAPE) || key == u32::from(VK_F2) || key == u32::from(VK_F7) || (!typing && matches!(char::from_u32(key), Some('N' | 'P' | '1'..='7')))
    }

    fn cycle(v: &Viewer, from: usize, back: bool) {
        let grid = if v.mode.get() == Mode::Grid { v.list } else { v.text };
        let order = [grid, v.query, v.combo];
        let at = match from {
            1 | 4 => 0,
            2 => 1,
            _ => 2,
        };
        let next = if back { (at + 2) % 3 } else { (at + 1) % 3 };
        // SAFETY: focus one of our controls.
        unsafe { SetFocus(order[next]) };
    }

    unsafe extern "system" fn keys(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, id: usize, data: usize) -> LRESULT {
        let handled = std::panic::catch_unwind(|| {
            // SAFETY: `data` is the Viewer pointer given to SetWindowSubclass; it outlives the subclass.
            if msg == WM_NCDESTROY {
                // SAFETY: a subclass must be removed before its window is gone (nothing may point into this DLL
                // after Total Commander unloads it).
                unsafe { RemoveWindowSubclass(hwnd, Some(keys), id) };
                return None;
            }
            let v = unsafe { &*(data as *const Viewer) };
            let ctrl = unsafe { GetKeyState(0x11) } < 0;
            let shift = unsafe { GetKeyState(0x10) } < 0;
            let typing = id == 2;
            if msg == WM_KEYDOWN {
                let key = wparam as u32;
                if key == u32::from(VK_TAB) {
                    cycle(v, id, shift);
                    return Some(0);
                }
                if !ctrl && for_lister(key, typing) {
                    // SAFETY: Lister is the parent of our container.
                    unsafe { PostMessageW(GetParent(v.hwnd), msg, wparam, lparam) };
                    return Some(0);
                }
                match (id, key) {
                    (2, k) if k == u32::from(VK_RETURN) => {
                        let sql = String::from_utf16_lossy(&window::text(v.query));
                        run_query(v, &sql);
                        return Some(0);
                    }
                    (1, k) if k == u32::from(VK_RETURN) => {
                        open_record(v);
                        return Some(0);
                    }
                    (1, k) if ctrl && k == u32::from(b'C') => {
                        copy(v);
                        return Some(0);
                    }
                    (1, k) if ctrl && k == u32::from(b'A') => {
                        select_all(v);
                        return Some(0);
                    }
                    (4, k) if v.mode.get() == Mode::Record && (k == u32::from(VK_RETURN) || k == u32::from(VK_BACK)) => {
                        close_record(v);
                        return Some(0);
                    }
                    _ => {}
                }
            }
            if msg == WM_CHAR {
                let c = wparam as u32;
                // Enter and Tab are handled on key down: no beep; Lister's letters are not type-ahead in the grid.
                if c == 13 || c == 9 || (!typing && !ctrl && matches!(char::from_u32(c).map(|c| c.to_ascii_uppercase()), Some('N' | 'P' | '1'..='7'))) {
                    return Some(0);
                }
            }
            None
        });
        match handled {
            Ok(Some(r)) => r,
            // SAFETY: the default processing of the subclassed control.
            _ => unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) },
        }
    }

    fn dispinfo(v: &Viewer, info: &mut NMLVDISPINFOW) {
        if info.item.mask & LVIF_TEXT == 0 || info.item.pszText.is_null() || info.item.cchTextMax <= 0 {
            return;
        }
        let text = match v.data.try_borrow_mut() {
            Ok(mut d) => d.cell(info.item.iItem.max(0) as usize, info.item.iSubItem.max(0) as usize),
            Err(_) => String::new(),
        };
        let wide: Vec<u16> = text.encode_utf16().take(info.item.cchTextMax as usize - 1).chain(Some(0)).collect();
        // SAFETY: the list view gives a buffer of cchTextMax characters; we write at most that many.
        unsafe { std::ptr::copy_nonoverlapping(wide.as_ptr(), info.item.pszText, wide.len()) };
        // An unknown count grows as pages come in: tell the list view outside this notification.
        let rows = v.data.try_borrow().map(|d| d.rows()).unwrap_or(0);
        if rows != v.shown_rows.get() {
            // SAFETY: posts to our own window.
            unsafe { PostMessageW(v.hwnd, WM_ROWS, 0, 0) };
        }
    }

    /// The container's subclass procedure (the container is a STATIC control, see init_controls).
    unsafe extern "system" fn container(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
        let handled = std::panic::catch_unwind(|| {
            let v = viewer(hwnd)?;
            match msg {
                WM_SIZE => {
                    layout(v);
                    Some(0)
                }
                WM_SETFOCUS | WM_FOCUS => {
                    focus_main(v);
                    Some(0)
                }
                WM_COMMAND if lparam == v.combo as isize && ((wparam >> 16) & 0xFFFF) as u32 == CBN_SELCHANGE => {
                    // SAFETY: read the dropdown selection.
                    let i = unsafe { SendMessageW(v.combo, CB_GETCURSEL, 0, 0) };
                    if i >= 0 {
                        show_table(v, i as usize);
                    }
                    Some(0)
                }
                WM_ROWS => {
                    let rows = v.data.try_borrow().map(|d| (d.rows(), d.status()));
                    if let Ok((rows, status)) = rows {
                        v.shown_rows.set(rows);
                        // SAFETY: grow the virtual list without scrolling it.
                        unsafe { SendMessageW(v.list, LVM_SETITEMCOUNT, rows, LVSICF_NOSCROLL as isize) };
                        set_status(v, &status);
                    }
                    Some(0)
                }
                WM_NOTIFY => {
                    // SAFETY: WM_NOTIFY carries an NMHDR at lparam; the specific structs start with it.
                    let hdr = unsafe { &*(lparam as *const NMHDR) };
                    if hdr.hwndFrom != v.list {
                        return None;
                    }
                    match hdr.code {
                        LVN_GETDISPINFOW => {
                            dispinfo(v, unsafe { &mut *(lparam as *mut NMLVDISPINFOW) });
                            Some(0)
                        }
                        NM_DBLCLK => {
                            open_record(v);
                            Some(0)
                        }
                        NM_CUSTOMDRAW => {
                            let cd = unsafe { &mut *(lparam as *mut NMLVCUSTOMDRAW) };
                            match cd.nmcd.dwDrawStage {
                                CDDS_PREPAINT => Some(CDRF_NOTIFYITEMDRAW as isize),
                                CDDS_ITEMPREPAINT => {
                                    if cd.nmcd.dwItemSpec % 2 == 1 {
                                        cd.clrTextBk = ODD_ROW;
                                    }
                                    Some(CDRF_NEWFONT as isize)
                                }
                                _ => Some(CDRF_DODEFAULT as isize),
                            }
                        }
                        _ => None,
                    }
                }
                WM_NCDESTROY => {
                    // SAFETY: the children are gone by now (their subclasses removed themselves); remove ours,
                    // then take back the Box made in create(); nothing uses the pointer afterwards.
                    unsafe {
                        RemoveWindowSubclass(hwnd, Some(container), 0);
                        let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Viewer;
                        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                        if !p.is_null() {
                            drop(Box::from_raw(p));
                        }
                    }
                    None
                }
                _ => None,
            }
        });
        match handled {
            Ok(Some(r)) => r,
            // SAFETY: the STATIC control's own processing for everything else.
            _ => unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) },
        }
    }
}

/// The exported Lister plugin interface (listplug.h).
mod wlx {
    use crate::ui;
    use std::ffi::{CStr, c_char};
    use std::panic::catch_unwind;
    use std::path::PathBuf;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;

    const LISTPLUGIN_OK: i32 = 0;
    const LISTPLUGIN_ERROR: i32 = 1;
    const LCP_WRAPTEXT: i32 = 1;
    const LC_COPY: i32 = 1;
    const LC_SELECTALL: i32 = 4;

    /// The usual extensions, and any file that starts with the SQLite header ("SQLite f"): Manifest.db, sms.db and
    /// files without an extension too. A .db that is not SQLite (Thumbs.db) is refused in ListLoad and goes to the
    /// next viewer.
    pub const DETECT: &str = r#"EXT="DB" | EXT="DB3" | EXT="SQLITE" | EXT="SQLITE3" | EXT="SQLITEDB" | EXT="FOSSIL" | ([0]="S" & [1]="Q" & [2]="L" & [3]="i" & [4]="t" & [5]="e" & [6]=" " & [7]="f")"#;

    fn from_wide(p: *const u16) -> PathBuf {
        if p.is_null() {
            return PathBuf::new();
        }
        // SAFETY: Total Commander passes a NUL-terminated UTF-16 path.
        let s = unsafe {
            let n = (0..).take_while(|&i| *p.add(i) != 0).count();
            std::slice::from_raw_parts(p, n)
        };
        PathBuf::from(String::from_utf16_lossy(s))
    }

    fn load(parent: HWND, path: PathBuf, flags: i32) -> HWND {
        catch_unwind(|| ui::create(parent, &path, flags & LCP_WRAPTEXT != 0)).unwrap_or(std::ptr::null_mut())
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn ListLoadW(parent: HWND, file: *const u16, flags: i32) -> HWND {
        load(parent, from_wide(file), flags)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn ListLoad(parent: HWND, file: *const c_char, flags: i32) -> HWND {
        if file.is_null() {
            return std::ptr::null_mut();
        }
        // SAFETY: Total Commander passes a NUL-terminated ANSI path.
        let path = unsafe { CStr::from_ptr(file) }.to_string_lossy().into_owned();
        load(parent, PathBuf::from(path), flags)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn ListCloseWindow(list: HWND) {
        // SAFETY: the window was created by ListLoad(W); WM_NCDESTROY frees its state.
        let _ = catch_unwind(|| unsafe { DestroyWindow(list) });
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn ListGetDetectString(out: *mut c_char, maxlen: i32) {
        let _ = catch_unwind(|| {
            let bytes = DETECT.as_bytes();
            if out.is_null() || maxlen <= 0 {
                return;
            }
            let n = bytes.len().min(maxlen as usize - 1);
            // SAFETY: Total Commander gives a buffer of maxlen bytes.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), out as *mut u8, n);
                *out.add(n) = 0;
            }
        });
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn ListSearchTextW(list: HWND, needle: *const u16, flags: i32) -> i32 {
        catch_unwind(|| {
            let Some(v) = ui::viewer(list) else { return LISTPLUGIN_ERROR };
            let needle = from_wide(needle).to_string_lossy().into_owned();
            if ui::search(v, &needle, flags) { LISTPLUGIN_OK } else { LISTPLUGIN_ERROR }
        })
        .unwrap_or(LISTPLUGIN_ERROR)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn ListSendCommand(list: HWND, command: i32, _parameter: i32) -> i32 {
        catch_unwind(|| {
            let Some(v) = ui::viewer(list) else { return LISTPLUGIN_ERROR };
            match command {
                LC_COPY => ui::copy(v),
                LC_SELECTALL => ui::select_all(v),
                _ => return LISTPLUGIN_ERROR,
            }
            LISTPLUGIN_OK
        })
        .unwrap_or(LISTPLUGIN_ERROR)
    }
}

#[cfg(test)]
mod tests {
    use crate::data::{Data, PAGE, Shown};
    use rusqlite::Connection;
    use std::path::PathBuf;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("SQLiteFreeViewer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        let _ = std::fs::remove_file(&path);
        path
    }

    /// A database with what older viewers choke on: STRICT and WITHOUT ROWID tables, a generated column; and a
    /// table bigger than a few pages.
    fn sample(path: &PathBuf) -> Connection {
        let c = Connection::open(path).unwrap();
        c.execute_batch(
            "create table contacts (id integer primary key, name text not null, note text, photo blob) strict;
             create table settings (key text primary key, value any) strict, without rowid;
             create table items (n integer, double integer generated always as (n * 2) virtual);
             create view named as select name from contacts where name is not null;
             create index contacts_name on contacts(name);
             create trigger contacts_touch after update on contacts begin select 1; end;
             insert into settings values ('theme', 'dark'), ('size', 14);",
        )
        .unwrap();
        c.execute("insert into contacts (name, note, photo) values ('Ana', 'line one\nline two', x'00ff10')", []).unwrap();
        c.execute("insert into contacts (name, note, photo) values ('Bob', null, cast('plain text' as blob))", []).unwrap();
        c.execute_batch("begin; with recursive k(n) as (select 0 union all select n + 1 from k where n < 999) insert into items (n) select n from k; commit;").unwrap();
        c
    }

    fn open(name: &str) -> Data {
        let path = temp(name);
        drop(sample(&path));
        Data::open(&path).unwrap()
    }

    fn table(d: &mut Data, name: &str) {
        let i = d.items.iter().position(|t| t.name == name).unwrap();
        d.show_table(i);
    }

    #[test]
    fn tables_come_first_then_views_and_the_first_table_is_shown() {
        let d = open("order.db");
        let names: Vec<&str> = d.items.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["contacts", "items", "settings", "named"]);
        assert_eq!(d.shown, Shown::Table(0));
        assert_eq!(d.columns, ["id", "name", "note", "photo"]);
        assert_eq!(d.count, Some(2));
    }

    #[test]
    fn cells_show_values_on_one_line_and_blobs_by_size() {
        let mut d = open("cells.db");
        assert_eq!(d.cell(0, 1), "Ana");
        assert_eq!(d.cell(0, 2), "line one\\nline two");
        assert_eq!(d.cell(0, 3), "<blob 3 bytes> 00 ff 10");
        assert_eq!(d.cell(1, 2), "NULL");
        assert_eq!(d.cell(1, 3), "<blob 10 bytes, text> plain text");
        assert_eq!(d.cell(5, 0), "", "past the end");
    }

    #[test]
    fn big_tables_are_read_a_page_at_a_time() {
        let mut d = open("big.db");
        table(&mut d, "items");
        assert_eq!((d.rows(), d.columns.len()), (1000, 2));
        assert_eq!(d.cell(999, 0), "999");
        assert_eq!(d.cell(999, 1), "1998", "the generated column");
        assert_eq!(d.cell(PAGE + 3, 0), (PAGE + 3).to_string());
        assert!(d.status().contains("1,000 rows, 2 columns"), "{}", d.status());
    }

    #[test]
    fn rowid_paging_gives_the_same_rows_in_any_order_of_jumps() {
        let path = temp("gaps.db");
        let c = sample(&path);
        // Gaps in the rowids: every 7th row deleted.
        c.execute_batch("create table g (v text); with recursive k(n) as (select 1 union all select n + 1 from k where n < 3000) insert into g select 'v' || n from k; delete from g where rowid % 7 = 0;").unwrap();
        let want: Vec<String> = c.prepare("select v from g order by rowid").unwrap().query_map([], |r| r.get(0)).unwrap().map(|v| v.unwrap()).collect();
        drop(c);
        let mut d = Data::open(&path).unwrap();
        table(&mut d, "g");
        assert_eq!(d.rows(), want.len());
        let last = want.len() - 1;
        for row in [last, last - PAGE - 3, want.len() / 2, 5, want.len() / 2 + 1, PAGE * 3 - 1, PAGE * 3, last - 1, 0] {
            assert_eq!(d.cell(row, 0), want[row], "row {row}");
        }
        assert!(d.record(last).contains(&format!("v  {}\n", want[last])), "{}", d.record(last));
        let run: Vec<usize> = (want.len() / 2 - 300..want.len() / 2 + 300).collect();
        let tsv = d.tsv(&run);
        assert_eq!(tsv.lines().nth(1), Some(want[run[0]].as_str()));
        assert_eq!(tsv.lines().last(), Some(want[*run.last().unwrap()].as_str()));
        assert_eq!(tsv.lines().count(), 601);
    }

    #[test]
    fn queries_run_read_only() {
        let mut d = open("query.db");
        assert!(d.run_query("select n, double from items where n >= 995;"));
        assert_eq!((d.rows(), d.cell(4, 1).as_str()), (5, "1998"));
        assert!(d.run_query("pragma table_info(contacts)"), "{:?}", d.error);
        assert_eq!(d.rows(), 4);
        assert!(!d.run_query("delete from items"));
        assert!(d.error.as_deref().unwrap().contains("read-only"), "{:?}", d.error);
        assert!(!d.run_query("select nonsense from"));
        assert!(d.status().starts_with("query  ·  error: "), "{}", d.status());
    }

    #[test]
    fn a_record_shows_every_column_in_full() {
        let mut d = open("record.db");
        let r = d.record(0);
        assert!(r.contains("row 1 of 2"), "{r}");
        assert!(r.contains("name   Ana\n"), "{r}");
        assert!(r.contains("note   line one\n       line two\n"), "{r}");
    }

    #[test]
    fn rows_copy_as_tsv_with_the_column_names() {
        let mut d = open("copy.db");
        assert_eq!(d.tsv(&[0, 1]), "id\tname\tnote\tphoto\n1\tAna\tline one\\nline two\t<blob 3 bytes> 00 ff 10\n2\tBob\tNULL\t<blob 10 bytes, text> plain text\n");
        table(&mut d, "items");
        let many: Vec<usize> = (10..700).collect();
        assert_eq!(d.tsv(&many).lines().count(), 1 + 690, "consecutive rows read in page-sized pieces");
    }

    #[test]
    fn search_finds_rows_forwards_and_backwards() {
        let mut d = open("find.db");
        assert_eq!(d.find(None, false, "bob", false), Ok(Some(1)));
        assert_eq!(d.find(None, false, "bob", true), Ok(None), "case");
        assert_eq!(d.find(Some(1), true, "ana", false), Ok(Some(0)));
        table(&mut d, "items");
        assert_eq!(d.find(Some(10), false, "777", false), Ok(Some(777)));
    }

    #[test]
    fn the_info_page_lists_tables_columns_and_schema() {
        let mut d = open("info.db");
        d.show_info();
        let text = d.info();
        for part in [
            "info.db  -  SQLite 3 database, ",
            "opened read-only; page size",
            "Tables (3):",
            "contacts | 2     | 4",
            "items    | 1,000 | 2",
            "== contacts (2 rows) ==\ncolumn | type    | not null | key       | default",
            "id     | INTEGER |          | primary 1 |",
            "name   | TEXT    | yes      |           |",
            "CREATE TABLE contacts (id integer primary key, name text not null, note text, photo blob) strict",
            "== Views (1) ==\nnamed on named: CREATE VIEW named",
            "contacts_name on contacts: CREATE INDEX",
        ] {
            assert!(text.contains(part), "missing {part:?} in\n{text}");
        }
    }

    #[test]
    fn a_locked_database_is_read_as_it_is_on_disk() {
        let path = temp("locked.db");
        let writer = sample(&path);
        writer.execute_batch("begin exclusive; insert into items (n) values (5000);").unwrap();
        let started = std::time::Instant::now();
        let mut d = Data::open(&path).unwrap();
        assert!(started.elapsed().as_secs() < 2, "no waiting on the lock");
        assert!(d.how.contains("as it is on disk"), "{}", d.how);
        table(&mut d, "items");
        assert_eq!(d.rows(), 1000, "the uncommitted row is not shown");
        writer.execute_batch("rollback").unwrap();
    }

    #[test]
    fn other_files_are_left_to_other_viewers() {
        let path = temp("Thumbs.db");
        std::fs::write(&path, b"\xd0\xcf\x11\xe0 not sqlite").unwrap();
        assert!(Data::open(&path).is_none());
        assert!(Data::open(&temp("missing.db")).is_none());
    }

    #[test]
    fn values_and_names_display_safely() {
        use crate::render::*;
        assert_eq!(blob(b"bplist00xyz"), "<bplist 11 bytes>");
        assert_eq!(fit("abcdef", 4), "abc…");
        assert_eq!(quote("we\"ird"), "\"we\"\"ird\"");
        assert_eq!(thousands(1454080), "1,454,080");
        assert_eq!(crlf("a\nb\r\nc"), "a\r\nb\r\nc");
        assert_eq!(uri(std::path::Path::new(r"C:\a b\x#1?.db"), "mode=ro"), "file:/C:/a%20b/x%231%3f.db?mode=ro");
    }

    #[test]
    fn detect_string_covers_extensions_and_the_header() {
        assert!(crate::wlx::DETECT.starts_with("EXT=\"DB\""));
        assert!(crate::wlx::DETECT.contains("[7]=\"f\""));
    }

    /// Prints the info page overview of the database in SQLITEFREEVIEWER_FILE (no rows: the file may be private):
    /// `SQLITEFREEVIEWER_FILE=x.db rbang test SQLiteFreeViewer.rs --ignored --nocapture a_real`
    #[test]
    #[ignore]
    fn a_real_database_from_sqlitefreeviewer_file() {
        let Ok(file) = std::env::var("SQLITEFREEVIEWER_FILE") else { return };
        let started = std::time::Instant::now();
        let mut d = Data::open(std::path::Path::new(&file)).expect("not an SQLite database");
        println!("opened in {:.2}s: {}", started.elapsed().as_secs_f64(), d.status());
        let rows = d.rows();
        for (what, row) in [("last row", rows.saturating_sub(1)), ("middle", rows / 2), ("next page after the middle", rows / 2 + 300), ("back near the start", 1000), ("one before the last", rows.saturating_sub(2))] {
            let jump = std::time::Instant::now();
            let _ = d.cell(row, 0);
            println!("jump to the {what} (row {}): {:.3}s", row + 1, jump.elapsed().as_secs_f64());
        }
        let text = d.info();
        let overview: Vec<&str> = text.lines().take_while(|l| !l.starts_with("== ")).collect();
        println!("{}\n... info page rendered in {:.2}s", overview.join("\n"), started.elapsed().as_secs_f64());
    }

    /// What Total Commander does: load the built plugin, show a view, close it, unload the DLL; three times. Nothing
    /// of the plugin may stay registered after an unload (a stale window class crashed Total Commander on the next
    /// view). Needs `rbang build SQLiteFreeViewer.rs` first.
    #[test]
    #[ignore]
    fn the_plugin_survives_being_loaded_and_unloaded_like_total_commander_does() {
        use windows_sys::Win32::Foundation::{FreeLibrary, HWND};
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, GetClassInfoW, WNDCLASSW, WS_OVERLAPPEDWINDOW};
        // SQLITEFREEVIEWER_DLL tests another build, e.g. an installed one.
        let dll = std::env::var("SQLITEFREEVIEWER_DLL").map(PathBuf::from).unwrap_or_else(|_| std::path::Path::new(file!()).with_extension("wlx64"));
        assert!(dll.exists(), "build it first: {}", dll.display());
        let path = temp("reload.db");
        drop(sample(&path));
        let db = crate::window::wide(&path.to_string_lossy());
        // SAFETY: a throwaway top-level window as Lister's stand-in; the DLL's exports have the listplug.h types.
        unsafe {
            let parent = CreateWindowExW(0, windows_sys::w!("STATIC"), windows_sys::w!("reload test"), WS_OVERLAPPEDWINDOW, 0, 0, 800, 500, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            for round in 0..3 {
                let module = LoadLibraryW(crate::window::wide(&dll.to_string_lossy()).as_ptr());
                assert!(!module.is_null(), "round {round}: cannot load {}", dll.display());
                let load: extern "system" fn(HWND, *const u16, i32) -> HWND = std::mem::transmute(GetProcAddress(module, c"ListLoadW".as_ptr() as *const u8).unwrap());
                let close: extern "system" fn(HWND) = std::mem::transmute(GetProcAddress(module, c"ListCloseWindow".as_ptr() as *const u8).unwrap());
                let view = load(parent, db.as_ptr(), 0);
                assert!(!view.is_null(), "round {round}: no view");
                close(view);
                assert_ne!(FreeLibrary(module), 0);
                let mut wc: WNDCLASSW = std::mem::zeroed();
                for name in ["SQLiteFreeViewer", "sqliteview"] {
                    let found = GetClassInfoW(GetModuleHandleW(std::ptr::null()), crate::window::wide(name).as_ptr(), &mut wc) != 0;
                    assert!(!found, "round {round}: window class {name} left behind after the unload");
                }
            }
            DestroyWindow(parent);
        }
    }

    /// The viewer inside a real window: grid rows, a query from the query box, search, record view.
    #[test]
    #[ignore]
    fn the_viewer_window_browses_queries_and_searches() {
        use windows_sys::Win32::UI::Controls::LVM_GETITEMCOUNT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, SendMessageW, WS_OVERLAPPEDWINDOW};
        let path = temp("live.db");
        drop(sample(&path));
        // SAFETY: a throwaway top-level window as Lister's stand-in.
        let parent = unsafe {
            CreateWindowExW(0, windows_sys::w!("STATIC"), windows_sys::w!("SQLiteFreeViewer test"), WS_OVERLAPPEDWINDOW, 0, 0, 800, 500, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null())
        };
        assert!(!parent.is_null());
        let wide = crate::window::wide(&path.to_string_lossy());
        let hwnd = crate::wlx::ListLoadW(parent, wide.as_ptr(), 0);
        assert!(!hwnd.is_null(), "the viewer window was not created");
        let v = crate::ui::viewer(hwnd).unwrap();
        let count = || unsafe { SendMessageW(v.list, LVM_GETITEMCOUNT, 0, 0) };
        assert_eq!(count(), 2, "contacts");
        crate::ui::show_table(v, 2); // items
        assert_eq!(count(), 1000);
        let needle = crate::window::wide("777");
        assert_eq!(crate::wlx::ListSearchTextW(hwnd, needle.as_ptr(), crate::search::FIRST), 0);
        crate::ui::run_query(v, "select * from items where n < 10");
        assert_eq!(count(), 10);
        // The grid has the keyboard focus, not the table dropdown.
        assert_eq!(unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() }, v.list);
        crate::wlx::ListCloseWindow(hwnd);
        // SAFETY: created above.
        unsafe { DestroyWindow(parent) };
    }
}
