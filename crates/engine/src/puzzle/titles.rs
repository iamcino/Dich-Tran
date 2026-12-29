//! Tên hiển thị tiếng Việt của kho đóng gói, tách khỏi dữ liệu thế và bằng chứng.
use std::collections::HashMap;

use super::{CatalogError, Entry};

const TEXT: &str = include_str!("../../puzzles/title-vi.tsv");

pub(super) struct Titles(HashMap<&'static str, (&'static str, &'static str, &'static str)>);

impl Titles {
    pub(super) fn load() -> Result<Self, CatalogError> {
        let mut names = HashMap::new();
        for (index, line) in TEXT.lines().enumerate() {
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            let bad = || CatalogError::Format(format!("title-vi.tsv dòng {}", index + 1));
            let mut cells = line.split('\t');
            let id = cells.next().ok_or_else(bad)?;
            let han = cells.next().ok_or_else(bad)?;
            let title = cells.next().ok_or_else(bad)?;
            let meaning = cells.next().ok_or_else(bad)?;
            if cells.next().is_some()
                || [id, han, title, meaning].iter().any(|s| {
                    s.is_empty()
                        || s.trim() != *s
                        || s.chars().any(|c| c.is_control() || c == '\u{2014}')
                })
                || names.insert(id, (han, title, meaning)).is_some()
            {
                return Err(bad());
            }
        }
        Ok(Self(names))
    }

    pub(super) fn display(&self, entry: &Entry) -> String {
        match entry.source_id.as_str() {
            "thich-tinh-nha-thu" => {
                // Không gán nghĩa cũ nếu bản chép chữ Hán được hiệu đính.
                if let Some(&(han, title, meaning)) = self.0.get(entry.puzzle_id.as_str())
                    && han == entry.original_title
                {
                    return if meaning == "-" || meaning == title {
                        title.to_owned()
                    } else {
                        format!("{title} ({meaning})")
                    };
                }
            }
            "tu-dau" => {
                if let Some(number) = entry.title.strip_prefix("Thế tự đấu ")
                    && let Ok(number) = number.parse::<usize>()
                {
                    return format!("Thế luyện tập {number:04}");
                }
            }
            _ => {}
        }
        entry.title.clone()
    }

    #[cfg(test)]
    pub(super) fn matches_book(&self, entry: &Entry) -> bool {
        self.0
            .get(entry.puzzle_id.as_str())
            .is_some_and(|(han, _, _)| *han == entry.original_title)
    }
}
