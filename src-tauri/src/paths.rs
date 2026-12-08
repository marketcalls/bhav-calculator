//! Layout of the data folder:
//!
//! ```text
//! data/
//!   nse.db                      SQLite database with the stored stock prices
//!   bhavcopy/zip/<year>/...     archives exactly as downloaded from NSE
//!   bhavcopy/csv/<year>/...     CSV files extracted from those archives
//!   span/                       uploaded SPAN files, NSE lot sizes and ELM rates
//! ```

use std::path::{Path, PathBuf};

use chrono::{Datelike, NaiveDate};

use crate::source::Format;

#[derive(Debug, Clone)]
pub struct DataPaths {
    pub root: PathBuf,
    pub db: PathBuf,
    pub zip_dir: PathBuf,
    pub csv_dir: PathBuf,
    pub span_dir: PathBuf,
}

impl DataPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let bhavcopy = root.join("bhavcopy");
        Self {
            db: root.join("nse.db"),
            zip_dir: bhavcopy.join("zip"),
            csv_dir: bhavcopy.join("csv"),
            span_dir: root.join("span"),
            root,
        }
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.zip_dir)?;
        std::fs::create_dir_all(&self.csv_dir)?;
        std::fs::create_dir_all(&self.span_dir)
    }

    pub fn zip_path(&self, format: Format, date: NaiveDate) -> PathBuf {
        self.zip_dir
            .join(date.year().to_string())
            .join(format.zip_name(date))
    }

    /// Where the CSV extracted from an archive is kept. Only the file name of the
    /// archive entry is used, so an entry path can never point outside the data folder.
    pub fn csv_path(&self, date: NaiveDate, entry_name: &str) -> PathBuf {
        let file_name = Path::new(entry_name)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("bhavcopy_{}.csv", date.format("%Y%m%d")));
        self.csv_dir.join(date.year().to_string()).join(file_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_path_ignores_directories_in_entry_name() {
        let paths = DataPaths::new("data");
        let date = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let path = paths.csv_path(date, "../../evil/BhavCopy.csv");
        assert_eq!(path, Path::new("data/bhavcopy/csv/2026/BhavCopy.csv"));
    }
}
