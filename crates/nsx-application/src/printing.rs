//! One fixed text layout for both the preview and printer adapter.
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub const COLUMNS: usize = 80;
pub const ROWS: usize = 60;
const MAX_PAGES: usize = 10_000;

pub fn paginate(source: &str, tab_width: usize) -> Result<Vec<String>, String> {
    let mut pages = Vec::new();
    let mut page = String::new();
    let mut column = 0;
    let mut row = 0;
    let mut newline = |page: &mut String, row: &mut usize| -> Result<(), String> {
        *row += 1;
        if *row == ROWS {
            if pages.len() + 1 >= MAX_PAGES {
                return Err("More than 10,000 pages. Print a smaller document.".into());
            }
            pages.push(std::mem::take(page));
            *row = 0;
        } else {
            page.push('\n');
        }
        Ok(())
    };
    let tab_width = tab_width.clamp(1, 8);
    for cluster in source.graphemes(true) {
        if matches!(cluster, "\n" | "\r\n" | "\r") {
            newline(&mut page, &mut row)?;
            column = 0;
            continue;
        }
        let tab = cluster == "\t";
        let width = if tab {
            tab_width - column % tab_width
        } else {
            cluster.width()
        };
        if column + width > COLUMNS {
            newline(&mut page, &mut row)?;
            column = 0;
        }
        if tab {
            page.extend(std::iter::repeat_n(' ', width));
        } else {
            page.push_str(cluster);
        }
        column += width;
    }
    if !page.is_empty() || pages.is_empty() {
        pages.push(page);
    }
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries_and_graphemes() {
        assert_eq!(paginate("", 4).unwrap(), [""]);
        assert_eq!(paginate(&"x\n".repeat(60), 4).unwrap().len(), 1);
        let p = paginate(
            &format!("{}a\tb\r\n{}界e\u{301}", "\n".repeat(60), "a".repeat(79)),
            4,
        )
        .unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[1], format!("a   b\n{}\n界e\u{301}", "a".repeat(79)));
    }
}
