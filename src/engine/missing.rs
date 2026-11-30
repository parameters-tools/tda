use std::path::PathBuf;
use std::time::{Duration, Instant};

use rayon::prelude::*;

use crate::engine::Dataset;
use crate::progress::create_progress_bar;

const MAX_SAMPLE_ROWS: usize = 5;

/// Per-column missing-value statistics.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnMissingStats {
    pub index: usize,
    pub name: String,
    pub missing_count: usize,
    pub present_count: usize,
    pub missing_pct: f64,
    /// 1-based data row indices where this column had a missing value (capped at `MAX_SAMPLE_ROWS`).
    pub sample_rows: Vec<usize>,
}

/// A single cell's value and whether it was classified as missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellEntry {
    pub value: String,
    pub is_missing: bool,
}

/// A CSV data row that contains at least one missing value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AffectedRow {
    pub row_number: usize,
    pub cells: Vec<CellEntry>,
}

/// Aggregated missing-value report for a dataset.
#[derive(Debug, Clone)]
pub struct MissingReport {
    pub file_path: PathBuf,
    pub total_rows: usize,
    pub total_columns: usize,
    pub total_cells: usize,
    pub total_missing: usize,
    pub elapsed: Duration,
    pub columns: Vec<ColumnMissingStats>,
    pub affected_rows: Vec<AffectedRow>,
}

/// Returns true if a cell value represents a missing/null entry.
#[inline]
pub fn is_missing_value(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }

    matches!(
        trimmed.to_ascii_lowercase().as_str(),
        "na" | "n/a" | "null" | "none" | "nan" | "nil"
    )
}

#[derive(Clone)]
struct ColAccumulator {
    missing_count: usize,
    sample_rows: Vec<usize>,
}

impl ColAccumulator {
    fn new() -> Self {
        Self {
            missing_count: 0,
            sample_rows: Vec::with_capacity(MAX_SAMPLE_ROWS),
        }
    }

    fn record_missing(&mut self, row_num: usize) {
        self.missing_count += 1;
        if self.sample_rows.len() < MAX_SAMPLE_ROWS {
            self.sample_rows.push(row_num);
        }
    }

    fn merge(&mut self, other: Self) {
        self.missing_count += other.missing_count;
        for row_num in other.sample_rows {
            if self.sample_rows.len() >= MAX_SAMPLE_ROWS {
                break;
            }
            self.sample_rows.push(row_num);
        }
    }
}

/// Runs parallel missing-value analysis across all rows using Rayon.
pub fn analyze_missing(dataset: &Dataset, file_path: PathBuf, show_progress: bool) -> MissingReport {
    let start = Instant::now();
    let total_rows = dataset.records.len();
    let total_columns = dataset.headers.len();
    let total_cells = total_rows * total_columns;

    if total_rows == 0 || total_columns == 0 {
        let columns = dataset
            .headers
            .iter()
            .enumerate()
            .map(|(index, name)| ColumnMissingStats {
                index,
                name: name.clone(),
                missing_count: 0,
                present_count: 0,
                missing_pct: 0.0,
                sample_rows: Vec::new(),
            })
            .collect();

        return MissingReport {
            file_path,
            total_rows,
            total_columns,
            total_cells,
            total_missing: 0,
            elapsed: start.elapsed(),
            columns,
            affected_rows: Vec::new(),
        };
    }

    let pb = if show_progress {
        Some(create_progress_bar(total_rows as u64, "Scanning cells..."))
    } else {
        None
    };

    // Process rows in chunks so Rayon threads avoid per-row atomic contention on the progress bar.
    let chunk_size = (total_rows / (rayon::current_num_threads() * 4)).clamp(64, 4096);

    let (accumulators, mut affected_rows): (Vec<ColAccumulator>, Vec<AffectedRow>) = dataset
        .records
        .par_chunks(chunk_size)
        .enumerate()
        .map(|(chunk_idx, chunk)| {
            let mut local_cols = vec![ColAccumulator::new(); total_columns];
            let mut local_rows = Vec::new();
            let base_row = chunk_idx * chunk_size;

            for (offset, record) in chunk.iter().enumerate() {
                let row_num = base_row + offset + 1;
                let mut row_has_missing = false;
                let mut cells = Vec::with_capacity(total_columns);

                for (col_idx, acc) in local_cols.iter_mut().enumerate() {
                    let raw = record.get(col_idx).unwrap_or("");
                    let missing = record.get(col_idx).is_none() || is_missing_value(raw);
                    if missing {
                        acc.record_missing(row_num);
                        row_has_missing = true;
                    }
                    cells.push(CellEntry {
                        value: raw.to_string(),
                        is_missing: missing,
                    });
                }

                if row_has_missing {
                    local_rows.push(AffectedRow {
                        row_number: row_num,
                        cells,
                    });
                }
            }

            if let Some(ref bar) = pb {
                bar.inc(chunk.len() as u64);
            }

            (local_cols, local_rows)
        })
        .reduce(
            || (vec![ColAccumulator::new(); total_columns], Vec::new()),
            |(mut cols_a, mut rows_a), (cols_b, rows_b)| {
                for (acc_a, acc_b) in cols_a.iter_mut().zip(cols_b) {
                    acc_a.merge(acc_b);
                }
                rows_a.extend(rows_b);
                (cols_a, rows_a)
            },
        );

    affected_rows.sort_unstable_by_key(|r| r.row_number);

    if let Some(bar) = pb {
        bar.finish_with_message("Analysis complete");
    }

    let mut total_missing = 0usize;
    let columns = dataset
        .headers
        .iter()
        .enumerate()
        .zip(accumulators)
        .map(|((index, name), mut acc)| {
            acc.sample_rows.sort_unstable();
            total_missing += acc.missing_count;
            let present_count = total_rows.saturating_sub(acc.missing_count);
            let missing_pct = (acc.missing_count as f64 / total_rows as f64) * 100.0;

            ColumnMissingStats {
                index,
                name: name.clone(),
                missing_count: acc.missing_count,
                present_count,
                missing_pct,
                sample_rows: acc.sample_rows,
            }
        })
        .collect();

    MissingReport {
        file_path,
        total_rows,
        total_columns,
        total_cells,
        total_missing,
        elapsed: start.elapsed(),
        columns,
        affected_rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use csv::StringRecord;

    #[test]
    fn detects_standard_missing_tokens() {
        assert!(is_missing_value(""));
        assert!(is_missing_value("   "));
        assert!(is_missing_value("NA"));
        assert!(is_missing_value("n/a"));
        assert!(is_missing_value("NULL"));
        assert!(is_missing_value("None"));
        assert!(is_missing_value("NaN"));
        assert!(is_missing_value("nil"));
        assert!(!is_missing_value("0"));
        assert!(!is_missing_value("hello"));
    }

    #[test]
    fn analyzes_missing_values_in_parallel() {
        let dataset = Dataset {
            headers: vec!["id".into(), "name".into(), "score".into()],
            records: vec![
                StringRecord::from(vec!["1", "Alice", "95"]),
                StringRecord::from(vec!["2", "", "NA"]),
                StringRecord::from(vec!["3", "Charlie", "null"]),
                StringRecord::from(vec!["4", "Dana", "88"]),
                StringRecord::from(vec!["5", "None"]), // short row: missing score
            ],
        };

        let report = analyze_missing(&dataset, PathBuf::from("test.csv"), false);

        assert_eq!(report.total_rows, 5);
        assert_eq!(report.total_columns, 3);
        assert_eq!(report.total_cells, 15);
        assert_eq!(report.total_missing, 5);

        assert_eq!(report.columns[0].missing_count, 0);
        assert_eq!(report.columns[1].missing_count, 2);
        assert_eq!(report.columns[1].sample_rows, vec![2, 5]);
        assert_eq!(report.columns[2].missing_count, 3);
        assert_eq!(report.columns[2].sample_rows, vec![2, 3, 5]);
    }
}
