use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rayon::prelude::*;

use crate::engine::Dataset;
use crate::engine::missing::is_missing_value;
use crate::progress::create_progress_bar;

#[derive(Debug, Clone)]
pub enum ColumnKindStats {
    Numeric {
        min: f64,
        max: f64,
        mean: f64,
        median: f64,
        std_dev: f64,
    },
    Text {
        top_value: String,
        top_count: usize,
        avg_len: f64,
    },
}

#[derive(Debug, Clone)]
pub struct ColumnSummaryStats {
    pub index: usize,
    pub name: String,
    pub non_missing_count: usize,
    pub missing_count: usize,
    pub unique_count: usize,
    pub kind: ColumnKindStats,
}

#[derive(Debug, Clone)]
pub struct StatsReport {
    pub file_path: PathBuf,
    pub total_rows: usize,
    pub total_columns: usize,
    pub elapsed: Duration,
    pub columns: Vec<ColumnSummaryStats>,
}

/// Computes per-column descriptive statistics in parallel across columns.
pub fn analyze_stats(dataset: &Dataset, file_path: PathBuf, show_progress: bool) -> StatsReport {
    let start = Instant::now();
    let total_rows = dataset.records.len();
    let total_columns = dataset.headers.len();

    if total_columns == 0 {
        return StatsReport {
            file_path,
            total_rows,
            total_columns,
            elapsed: start.elapsed(),
            columns: Vec::new(),
        };
    }

    let pb = if show_progress {
        Some(create_progress_bar(
            total_columns as u64,
            "Computing column statistics...",
        ))
    } else {
        None
    };

    let columns: Vec<ColumnSummaryStats> = (0..total_columns)
        .into_par_iter()
        .map(|col_idx| {
            let mut non_missing_count = 0usize;
            let mut missing_count = 0usize;
            let mut freq: HashMap<String, usize> = HashMap::new();
            let mut nums: Vec<f64> = Vec::new();
            let mut total_len = 0usize;

            for record in &dataset.records {
                let raw = record.get(col_idx).unwrap_or("");
                if is_missing_value(raw) {
                    missing_count += 1;
                } else {
                    non_missing_count += 1;
                    let trimmed = raw.trim();
                    total_len += trimmed.len();
                    *freq.entry(trimmed.to_string()).or_insert(0) += 1;
                    if let Ok(v) = trimmed.parse::<f64>()
                        && v.is_finite()
                    {
                        nums.push(v);
                    }
                }
            }

            if let Some(ref bar) = pb {
                bar.inc(1);
            }

            let unique_count = freq.len();
            let kind = if !nums.is_empty() && nums.len() * 2 >= non_missing_count {
                nums.sort_by(f64::total_cmp);
                let min = nums[0];
                let max = nums[nums.len() - 1];
                let mean = nums.iter().sum::<f64>() / nums.len() as f64;
                let median = if nums.len() % 2 == 1 {
                    nums[nums.len() / 2]
                } else {
                    (nums[nums.len() / 2 - 1] + nums[nums.len() / 2]) / 2.0
                };
                let var = nums
                    .iter()
                    .map(|v| (v - mean).powi(2))
                    .sum::<f64>()
                    / nums.len() as f64;
                ColumnKindStats::Numeric {
                    min,
                    max,
                    mean,
                    median,
                    std_dev: var.sqrt(),
                }
            } else {
                let (top_value, top_count) = freq
                    .into_iter()
                    .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
                    .unwrap_or_else(|| ("—".to_string(), 0));
                let avg_len = if non_missing_count == 0 {
                    0.0
                } else {
                    total_len as f64 / non_missing_count as f64
                };
                ColumnKindStats::Text {
                    top_value,
                    top_count,
                    avg_len,
                }
            };

            ColumnSummaryStats {
                index: col_idx,
                name: dataset.headers[col_idx].clone(),
                non_missing_count,
                missing_count,
                unique_count,
                kind,
            }
        })
        .collect();

    if let Some(bar) = pb {
        bar.finish_with_message("Stats complete");
    }

    StatsReport {
        file_path,
        total_rows,
        total_columns,
        elapsed: start.elapsed(),
        columns,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use csv::StringRecord;

    #[test]
    fn computes_numeric_and_text_stats() {
        let dataset = Dataset {
            headers: vec!["dept".into(), "salary".into()],
            records: vec![
                StringRecord::from(vec!["Eng", "100"]),
                StringRecord::from(vec!["Eng", "200"]),
                StringRecord::from(vec!["Sales", "300"]),
                StringRecord::from(vec!["NA", "400"]),
            ],
        };

        let report = analyze_stats(&dataset, PathBuf::from("stats.csv"), false);
        assert_eq!(report.columns[0].unique_count, 2);
        match &report.columns[0].kind {
            ColumnKindStats::Text {
                top_value,
                top_count,
                ..
            } => {
                assert_eq!(top_value, "Eng");
                assert_eq!(*top_count, 2);
            }
            _ => panic!("expected text stats"),
        }

        match &report.columns[1].kind {
            ColumnKindStats::Numeric {
                min,
                max,
                mean,
                median,
                ..
            } => {
                assert_eq!(*min, 100.0);
                assert_eq!(*max, 400.0);
                assert_eq!(*mean, 250.0);
                assert_eq!(*median, 250.0);
            }
            _ => panic!("expected numeric stats"),
        }
    }
}
