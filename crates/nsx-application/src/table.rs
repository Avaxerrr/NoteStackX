//! Byte ranges keep untouched field spelling, separators and embedded newlines intact.
use std::ops::Range;
#[derive(Clone, Debug)]
pub struct Table {
    rows: Vec<Row>,
    bytes: usize,
    cells: usize,
    pub sep: char,
    pub columns: usize,
}
/// All byte ranges are relative to the record. Changing field length never
/// invalidates later records, even after quoted line breaks.
#[derive(Clone, Debug)]
struct Row {
    first_line: usize,
    last_line: usize,
    fields: Vec<Range<usize>>,
}
impl Row {
    fn len(&self) -> usize {
        self.fields.last().unwrap().end
    }
}
#[derive(Debug, PartialEq)]
pub struct CellEdit {
    pub line: usize,
    pub columns: Range<usize>,
    pub replacement: String,
}
impl Table {
    pub fn len(&self) -> usize {
        self.rows.len()
    }
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
    pub fn lines(&self, row: usize) -> Range<usize> {
        self.rows[row].first_line..self.rows[row].last_line + 1
    }
    pub fn records<'a>(&'a self, text: &'a str) -> impl Iterator<Item = &'a str> {
        self.rows.iter().scan(0, move |at, row| {
            let end = *at + row.len();
            let record = &text[*at..end];
            *at = end + 1;
            Some(record)
        })
    }
    pub fn matching(&self, text: &str, query: &str) -> Vec<usize> {
        let query = query.to_lowercase();
        self.records(text)
            .enumerate()
            .filter_map(|(i, row)| (i == 0 || row.to_lowercase().contains(&query)).then_some(i))
            .collect()
    }
    pub fn parse(text: &str, tsv: bool) -> Result<Self, &'static str> {
        if text.len() > 2_000_000 {
            return Err("Table view supports up to 2 MB. Edit this file in Source.");
        }
        let mut sep = if tsv { '\t' } else { ',' };
        if !tsv {
            let mut quoted = false;
            let mut counts = [0; 3];
            for c in text.chars() {
                if c == '"' {
                    quoted = !quoted
                }
                if !quoted {
                    match c {
                        '\n' => break,
                        ',' => counts[0] += 1,
                        ';' => counts[1] += 1,
                        '\t' => counts[2] += 1,
                        _ => {}
                    }
                }
            }
            if counts[1] > counts[0] {
                sep = ';'
            }
            if counts[2] > counts[0].max(counts[1]) {
                sep = '\t'
            }
        }
        let mut offset = 0;
        let mut line = 0;
        let mut rows = Vec::new();
        let mut fields = Vec::new();
        let mut pos = 0;
        let bytes = text.as_bytes();
        let mut total = 0;
        loop {
            let begin = pos;
            if bytes.get(pos) == Some(&b'"') {
                pos += 1;
                loop {
                    match bytes.get(pos) {
                        None => return Err("Unclosed quoted field. Correct it in Source."),
                        Some(b'"') if bytes.get(pos + 1) == Some(&b'"') => pos += 2,
                        Some(b'"') => {
                            pos += 1;
                            break;
                        }
                        _ => pos += 1,
                    }
                }
            } else {
                while pos < bytes.len() && bytes[pos] != sep as u8 && bytes[pos] != b'\n' {
                    if bytes[pos] == b'"' {
                        return Err("Unexpected quote. Correct it in Source.");
                    }
                    pos += 1
                }
            }
            total += 1;
            if total > 100_000 || fields.len() >= 128 {
                return Err("Table limit reached. Use Source for large files.");
            }
            fields.push(begin - offset..pos - offset);
            if bytes.get(pos) == Some(&(sep as u8)) {
                pos += 1;
                continue;
            }
            if pos < bytes.len() && bytes[pos] != b'\n' {
                return Err("Unexpected text after a quoted field. Check the delimiter in Source.");
            }
            let first_line = line;
            line += text[offset..pos].bytes().filter(|&b| b == b'\n').count();
            rows.push(Row {
                fields: std::mem::take(&mut fields),
                first_line,
                last_line: line,
            });
            line += 1;
            offset = pos + 1;
            if pos + 1 >= bytes.len() {
                break;
            }
            pos += 1;
        }
        let columns = rows.iter().map(|r| r.fields.len()).max().unwrap_or(1);
        Ok(Self {
            rows,
            sep,
            columns,
            bytes: text.len(),
            cells: total,
        })
    }
    pub fn value(&self, record: &str, r: usize, c: usize) -> String {
        let Some(field) = self.rows.get(r).and_then(|row| row.fields.get(c)) else {
            return String::new();
        };
        let raw = &record[field.clone()];
        if raw.starts_with('"') {
            raw[1..raw.len() - 1].replace("\"\"", "\"")
        } else {
            raw.into()
        }
    }
    /// Validate first, then patch this record's index and return the exact
    /// single-line splice for the editor. Structural edits use Source mode.
    pub fn edit_cell(
        &mut self,
        record: &str,
        r: usize,
        c: usize,
        value: &str,
    ) -> Result<Option<CellEdit>, &'static str> {
        let row = self.rows.get_mut(r).ok_or("Missing row.")?;
        if c >= self.columns || record.len() != row.len() || value.contains(['\r', '\n', '\0']) {
            return Err("Edit multiline or structural changes in Source.");
        }
        let end = row.len();
        let range = row.fields.get(c).cloned().unwrap_or(end..end);
        let raw = record
            .get(range.clone())
            .ok_or("The row changed. Reopen Table view.")?;
        if raw.contains('\n') {
            return Err("Edit multiline fields in Source.");
        }
        let added = (c + 1).saturating_sub(row.fields.len());
        if self.cells + added > 100_000 {
            return Err("Too many cells.");
        }
        let mut replacement = self.sep.to_string().repeat(added);
        if raw.starts_with('"') || value.contains([',', ';', '\t', '"']) || value.is_empty() {
            replacement.push('"');
            replacement.push_str(&value.replace('"', "\"\""));
            replacement.push('"');
        } else {
            replacement.push_str(value)
        }
        if raw == replacement {
            return Ok(None);
        }
        let size = self.bytes - range.len() + replacement.len();
        if size > 2_000_000 {
            return Err("Table view supports up to 2 MB.");
        }
        let prefix = &record[..range.start];
        let line = row.first_line + prefix.bytes().filter(|&b| b == b'\n').count();
        let start = prefix.rsplit('\n').next().unwrap().len();
        let delta = replacement.len() as isize - range.len() as isize;
        for i in 1..=added {
            row.fields.push(end + i..end + i)
        }
        row.fields[c].end = range.start + replacement.len();
        for field in &mut row.fields[c + 1..] {
            field.start = field.start.saturating_add_signed(delta);
            field.end = field.end.saturating_add_signed(delta);
        }
        self.cells += added;
        self.bytes = size;
        Ok(Some(CellEdit {
            line,
            columns: start..start + range.len(),
            replacement,
        }))
    }
    pub fn append_column(&self, text: &str) -> Result<String, &'static str> {
        if self.rows.len() * (self.columns + 1) > 100_000 || self.columns >= 128 {
            return Err("Too many cells.");
        }
        let mut result = String::new();
        for (row, record) in self.rows.iter().zip(self.records(text)) {
            result.push_str(record);
            result.extend(std::iter::repeat_n(
                self.sep,
                self.columns + 1 - row.fields.len(),
            ));
            result.push('\n')
        }
        if !text.ends_with('\n') {
            result.pop();
        }
        Ok(result)
    }
    pub fn sorted(&self, text: &str, col: usize, descending: bool) -> String {
        let records: Vec<_> = self.records(text).collect();
        let mut order: Vec<_> = (1..self.rows.len()).collect();
        order.sort_by_cached_key(|&r| self.value(records[r], r, col).to_lowercase());
        if descending {
            order.reverse()
        }
        let mut lines = std::iter::once(0)
            .chain(order)
            .map(|r| records[r])
            .collect::<Vec<_>>()
            .join("\n");
        if text.ends_with('\n') {
            lines.push('\n')
        }
        lines
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn csv_preserves_unedited_fields() {
        let s = "name,id,notes\n猫,001,\"a,\nb\"\nA,002,\"x\"\"z\"\n";
        let mut t = Table::parse(s, false).unwrap();
        let rows: Vec<_> = t.records(s).collect();
        assert_eq!(t.value(rows[1], 1, 2), "a,\nb");
        assert_eq!(t.value(rows[2], 2, 2), "x\"z");
        assert!(t.sorted(s, 0, false).starts_with("name,id,notes\nA,002"));
        let change = t
            .edit_cell("猫,001,\"a,\nb\"", 1, 0, "A,B")
            .unwrap()
            .unwrap();
        assert_eq!(change.replacement, "\"A,B\"");
        assert_eq!(change.columns, 0..3);
        assert_eq!(change.line, 1);
        assert!(Table::parse("\"unfinished", false).is_err());
        assert_eq!(Table::parse("A;B\n1;2", false).unwrap().sep, ';');
    }
    #[test]
    fn tsv_edits_empty_and_ragged_rows() {
        let s = "a\tb\tc\n1\n2\t\t3";
        let mut t = Table::parse(s, true).unwrap();
        assert_eq!(t.append_column(s).unwrap(), "a\tb\tc\t\n1\t\t\t\n2\t\t3\t");
        let change = t.edit_cell("1", 1, 2, "a\tb").unwrap().unwrap();
        assert_eq!(change.replacement, "\t\t\"a\tb\"");
        assert_eq!(t.value("1\t\t\"a\tb\"", 1, 2), "a\tb");
    }
}
