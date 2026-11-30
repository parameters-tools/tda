use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use rayon::prelude::*;

use crate::engine::Dataset;
use crate::engine::missing::is_missing_value;
use crate::progress::create_progress_bar;

/// A group of rows sharing the same duplicate ID/key value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateGroup {
    pub id_value: String,
    pub count: usize,
    pub extra_copies: usize,
    pub row_numbers: Vec<usize>,
}

/// A full CSV row that belongs to a duplicate ID group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateRow {
    pub row_number: usize,
    pub id_value: String,
    pub cells: Vec<String>,
}

/// Aggregated duplicate-ID analysis report.
#[derive(Debug, Clone)]
pub struct DuplicateReport {
    pub file_path: PathBuf,
    pub key_column_index: usize,
    pub key_column_name: String,
    pub headers: Vec<String>,
    pub total_rows: usize,
    pub unique_ids: usize,
    pub duplicate_id_count: usize,
    pub total_extra_rows: usize,
    pub missing_key_rows: usize,
    pub elapsed: Duration,
    pub groups: Vec<DuplicateGroup>,
    pub duplicate_rows: Vec<DuplicateRow>,
}

/// Resolves which column index and name to use as the ID/key.
pub fn resolve_key_column(headers: &[String], requested: Option<&str>) -> Result<(usize, String)> {
    if headers.is_empty() {
        bail!("Cannot check duplicates: dataset has no columns.");
    }

    if let Some(target) = requested {
        if let Some(idx) = headers.iter().position(|h| h == target) {
            return Ok((idx, headers[idx].clone()));
        }
        let target_lower = target.to_ascii_lowercase();
        if let Some(idx) = headers
            .iter()
            .position(|h| h.to_ascii_lowercase() == target_lower)
        {
            return Ok((idx, headers[idx].clone()));
        }
        bail!(
            "Key column '{}' not found. Available columns: {}",
            target,
            headers.join(", ")
        );
    }

    if let Some(idx) = headers
        .iter()
        .position(|h| h.eq_ignore_ascii_case("id"))
    {
        return Ok((idx, headers[idx].clone()));
    }

    Ok((0, headers[0].clone()))
}

#[derive(Default)]
struct DupAccumulator {
    id_rows: HashMap<String, Vec<usize>>,
    missing_key_rows: usize,
}

/// Runs parallel duplicate-ID detection across all rows using Rayon.
pub fn analyze_duplicates(
    dataset: &Dataset,
    file_path: PathBuf,
    key_col: Option<&str>,
    show_progress: bool,
) -> Result<DuplicateReport> {
    let start = Instant::now();
    let (key_idx, key_name) = resolve_key_column(&dataset.headers, key_col)?;
    let total_rows = dataset.records.len();

    if total_rows == 0 {
        return Ok(DuplicateReport {
            file_path,
            key_column_index: key_idx,
            key_column_name: key_name,
            headers: dataset.headers.clone(),
            total_rows: 0,
            unique_ids: 0,
            duplicate_id_count: 0,
            total_extra_rows: 0,
            missing_key_rows: 0,
            elapsed: start.elapsed(),
            groups: Vec::new(),
            duplicate_rows: Vec::new(),
        });
    }

    let pb = if show_progress {
        Some(create_progress_bar(
            total_rows as u64,
            &format!("Checking IDs in '{key_name}'..."),
        ))
    } else {
        None
    };

    let chunk_size = (total_rows / (rayon::current_num_threads() * 4)).clamp(64, 4096);

    let acc = dataset
        .records
        .par_chunks(chunk_size)
        .enumerate()
        .map(|(chunk_idx, chunk)| {
            let mut local = DupAccumulator::default();
            let base_row = chunk_idx * chunk_size;

            for (offset, record) in chunk.iter().enumerate() {
                let row_num = base_row + offset + 1;
                let raw = record.get(key_idx).unwrap_or("");
                if is_missing_value(raw) {
                    local.missing_key_rows += 1;
                } else {
                    local
                        .id_rows
                        .entry(raw.trim().to_string())
                        .or_default()
                        .push(row_num);
                }
            }

            if let Some(ref bar) = pb {
                bar.inc(chunk.len() as u64);
            }

            local
        })
        .reduce(DupAccumulator::default, |mut a, b| {
            a.missing_key_rows += b.missing_key_rows;
            for (k, v) in b.id_rows {
                a.id_rows.entry(k).or_default().extend(v);
            }
            a
        });

    if let Some(bar) = pb {
        bar.finish_with_message("Duplicate check complete");
    }

    let unique_ids = acc.id_rows.len();
    let mut groups: Vec<DuplicateGroup> = acc
        .id_rows
        .into_iter()
        .filter(|(_, rows)| rows.len() > 1)
        .map(|(id_value, mut row_numbers)| {
            row_numbers.sort_unstable();
            let count = row_numbers.len();
            DuplicateGroup {
                id_value,
                count,
                extra_copies: count - 1,
                row_numbers,
            }
        })
        .collect();

    groups.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.row_numbers[0].cmp(&b.row_numbers[0]))
    });

    let duplicate_id_count = groups.len();
    let total_extra_rows: usize = groups.iter().map(|g| g.extra_copies).sum();

    let mut duplicate_rows = Vec::new();
    for group in &groups {
        for &row_num in &group.row_numbers {
            let record = &dataset.records[row_num - 1];
            let cells = (0..dataset.headers.len())
                .map(|i| record.get(i).unwrap_or("").to_string())
                .collect();
            duplicate_rows.push(DuplicateRow {
                row_number: row_num,
                id_value: group.id_value.clone(),
                cells,
            });
        }
    }
    duplicate_rows.sort_unstable_by_key(|r| r.row_number);

    Ok(DuplicateReport {
        file_path,
        key_column_index: key_idx,
        key_column_name: key_name,
        headers: dataset.headers.clone(),
        total_rows,
        unique_ids,
        duplicate_id_count,
        total_extra_rows,
        missing_key_rows: acc.missing_key_rows,
        elapsed: start.elapsed(),
        groups,
        duplicate_rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use csv::StringRecord;

    #[test]
    fn resolves_id_column_automatically_or_by_name() {
        let headers = vec!["name".into(), "ID".into(), "email".into()];
        assert_eq!(resolve_key_column(&headers, None).unwrap(), (1, "ID".into()));
        assert_eq!(
            resolve_key_column(&headers, Some("email")).unwrap(),
            (2, "email".into())
        );
        assert!(resolve_key_column(&headers, Some("missing_col")).is_err());
    }

    #[test]
    fn detects_duplicate_ids_in_parallel() {
        let dataset = Dataset {
            headers: vec!["id".into(), "name".into()],
            records: vec![
                StringRecord::from(vec!["101", "Alice"]),
                StringRecord::from(vec!["102", "Bob"]),
                StringRecord::from(vec!["101", "Alice Copy"]),
                StringRecord::from(vec!["", "No ID"]),
                StringRecord::from(vec!["103", "Charlie"]),
                StringRecord::from(vec!["102", "Bob 2"]),
                StringRecord::from(vec!["101", "Alice 3"]),
            ],
        };

        let report = analyze_duplicates(&dataset, PathBuf::from("dups.csv"), None, false).unwrap();

        assert_eq!(report.key_column_name, "id");
        assert_eq!(report.total_rows, 7);
        assert_eq!(report.unique_ids, 3);
        assert_eq!(report.duplicate_id_count, 2);
        assert_eq!(report.total_extra_rows, 3);
        assert_eq!(report.missing_key_rows, 1);

        assert_eq!(report.groups[0].id_value, "101");
        assert_eq!(report.groups[0].count, 3);
        assert_eq!(report.groups[0].row_numbers, vec![1, 3, 7]);

        assert_eq!(report.groups[1].id_value, "102");
        assert_eq!(report.groups[1].count, 2);
        assert_eq!(report.groups[1].row_numbers, vec![2, 6]);
    }
}
