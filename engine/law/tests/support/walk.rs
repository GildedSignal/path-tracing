//! One walk over a witness table.
//!
//! A table is data: rows split by newlines, columns by one separator the whole file shares, `#`
//! lines and blank lines between them that no row is. Every reader of a table used to spell that
//! out again — which comment is a comment, which separator, which line number — so the walk lives
//! here once: the comments and the blanks are skipped, the separator is read from the table's own
//! first row, a carriage return is not a column, and every row carries the file and the line it was
//! written on, so a failure names the row instead of a loop counter.
//!
//! Fields are read by index ([`Row::get`], [`Row::fields`]) and by name ([`Table::names`],
//! [`Row::text`], [`Row::number`]); a name is a word the reader states, because a table carries its
//! column words in a comment, never in a row.
//!
//! A table is one of three shapes, and its reader says which once: no word for one width over the
//! whole table ([`Table::named`]); `kinds` for a width per kind, the row's first field being the
//! kind ([`Table::kinds`]); `own` for a row that states its own length, so the walker holds none
//! ([`Table::ragged`]: `blast.tsv`'s counted tail, `world_hooks.tsv`'s optional column,
//! `attributes.tsv`'s payload behind `|`). In the first two a row that disagrees with its table is a
//! malformed row, not a new shape, and it fails naming its file and its line.

use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

/// A row of a table: the file and the line it was written on, its fields, and the names its reader
/// gives them.
pub struct Row<'f, 't> {
    file: &'f str,
    line: usize,
    written: &'t str,
    fields: Vec<&'t str>,
    names: &'t [&'t str],
}

impl<'f, 't> Row<'f, 't> {
    /// The line of the table this row was written on, counting from one, comments included.
    pub fn line(&self) -> usize {
        self.line
    }

    /// Every field, in written order.
    pub fn fields(&self) -> &[&'t str] {
        &self.fields
    }

    /// The row as it was written, the carriage return aside: a `|` inside a row divides sections,
    /// not columns, and a reader that wants the sections wants the line.
    pub fn written(&self) -> &'t str {
        self.written
    }

    /// How many fields the row holds.
    pub fn len(&self) -> usize {
        self.fields.len()
    }

    /// The row's first field: the kind of row it is.
    pub fn kind(&self) -> &'t str {
        self.get(0)
    }

    /// The field at `index`, naming the row when the row does not reach it.
    pub fn get(&self, index: usize) -> &'t str {
        match self.fields.get(index) {
            Some(field) => field,
            None => panic!("{self}: no field {index}; the row is `{}`", self.fields.join(" ")),
        }
    }

    /// The field the name points at, naming the row when the table gave that name no column.
    pub fn text(&self, name: &str) -> &'t str {
        match self.names.iter().position(|known| *known == name) {
            Some(index) => self.get(index),
            None => panic!("{}: no column named `{name}`; the table states {:?}", self.file, self.names),
        }
    }

    /// The field the name points at, read.
    pub fn number<T: FromStr>(&self, name: &str) -> T
    where
        T::Err: fmt::Display,
    {
        let field = self.text(name);
        match field.parse() {
            Ok(value) => value,
            Err(why) => panic!("{self}: `{name}` is `{field}`, which is not: {why}"),
        }
    }
}

impl fmt::Display for Row<'_, '_> {
    /// `data/containers.tsv:57` — what a failure message carries.
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}:{}", self.file, self.line)
    }
}

impl fmt::Debug for Row<'_, '_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{self} {:?}", self.fields)
    }
}

/// A table, walked: its rows.
pub struct Table<'f, 't> {
    rows: Vec<Row<'f, 't>>,
}

impl<'f, 't> Table<'f, 't> {
    /// Walk `text` as the table `file` names, holding every row to the width of the table's first
    /// row. The file is the row's own name in a message, never a path to read: `include_str!`
    /// already holds the bytes.
    pub fn named(file: &'f str, text: &'t str) -> Self {
        let table = Table::walk(file, text);
        let (width, first) = (table.rows[0].len(), table.rows[0].line());
        for row in &table.rows[1..] {
            if row.len() != width {
                panic!(
                    "{file}:{}: this row states {} fields, and the table's first row states {width} \
                     (`{file}:{first}`)",
                    row.line(),
                    row.len()
                );
            }
        }
        table
    }

    /// Walk a table whose first field names the kind of row, holding every row to the width of the
    /// first row of its kind.
    pub fn kinds(file: &'f str, text: &'t str) -> Self {
        let table = Table::walk(file, text);
        let mut widths: HashMap<&str, (usize, usize)> = HashMap::new();
        for row in &table.rows {
            match widths.entry(row.kind()) {
                Entry::Occupied(known) => {
                    let (width, first) = *known.get();
                    if width != row.len() {
                        panic!(
                            "{file}:{}: a `{}` row states {} fields, and every `{}` row above it \
                             states {width} (`{file}:{first}`)",
                            row.line(),
                            row.kind(),
                            row.len(),
                            row.kind()
                        );
                    }
                }
                Entry::Vacant(fresh) => {
                    fresh.insert((row.len(), row.line()));
                }
            }
        }
        table
    }

    /// Walk a table whose rows state their own length, so the walker holds no width for them.
    pub fn ragged(file: &'f str, text: &'t str) -> Self {
        Table::walk(file, text)
    }

    fn walk(file: &'f str, text: &'t str) -> Self {
        let mut rows = Vec::new();
        let mut tab = None;
        for (index, raw) in text.lines().enumerate() {
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                continue;
            }
            // The table's first row fixes the separator for every row below it.
            let separator = *tab.get_or_insert_with(|| line.contains('\t'));
            let fields = if separator { line.split('\t').collect() } else { line.split_whitespace().collect() };
            rows.push(Row { file, line: index + 1, written: line, fields, names: &[] });
        }
        assert!(!rows.is_empty(), "{file}: the walk found no row; a table is at least one row");
        Table { rows }
    }

    /// The column names this table's reader uses, so a row can be read by name.
    pub fn names(mut self, names: &'t [&'t str]) -> Self {
        for row in &mut self.rows {
            row.names = names;
        }
        self
    }

    /// How many rows the table holds.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// The rows, in written order.
    pub fn rows(&self) -> &[Row<'f, 't>] {
        &self.rows
    }
}

impl<'f, 't> IntoIterator for Table<'f, 't> {
    type Item = Row<'f, 't>;
    type IntoIter = std::vec::IntoIter<Row<'f, 't>>;

    fn into_iter(self) -> Self::IntoIter {
        self.rows.into_iter()
    }
}

/// One table, by the path `include_str!` was handed, so the name in a message and the bytes walked
/// cannot disagree; the shape is a word beside the path, and its absence means one width.
macro_rules! rows {
    ($path:literal) => {
        self::walk::Table::named($path, include_str!($path))
    };
    ($path:literal, kinds) => {
        self::walk::Table::kinds($path, include_str!($path))
    };
    ($path:literal, own) => {
        self::walk::Table::ragged($path, include_str!($path))
    };
}

pub(crate) use rows;

/// The witness's world for `items::tick`'s move, which is the caller's: one plane under a body that
/// rests exactly on it. A downward move stops where the body stands; a horizontal or upward one is
/// left alone. Every item witness here rests on its support, so this is the whole world it needs.
pub fn floor(_at: law::Vec3, wanted: law::Vec3) -> law::Vec3 {
    law::Vec3::new(wanted.x, if wanted.y < 0.0 { 0.0 } else { wanted.y }, wanted.z)
}
