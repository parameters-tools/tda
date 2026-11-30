use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rayon::prelude::*;

use crate::engine::Dataset;
use crate::engine::missing::is_missing_value;
use crate::progress::create_progress_bar;

const MAX_SAMPLE_OUTLIERS: usize = 5;

#[derive(Debug, Clone)]
pub struct ColumnOutlierStats {
    pub index: usize,
    pub name: String,
    pub numeric_count: usize,
    pub outlier_count: usize,
    pub lower_fence: f64,
    pub upper_fence: f64,
    pub method: &'static str,
    pub sample_rows: Vec<(usize, f64)>,
}

#[derive(Debug, Clone)]
pub struct OutlierCell {
    pub value: String,
    pub is_outlier: bool,
}

#[derive(Debug, Clone)]
pub struct OutlierRow {
    pub row_number: usize,
    pub cells: Vec<OutlierCell>,
}

#[derive(Debug, Clone)]
pub struct OutlierReport {
    pub file_path: PathBuf,
    pub headers: Vec<String>,
    pub numeric_columns_checked: usize,
    pub total_outliers: usize,
    pub elapsed: Duration,
    pub columns: Vec<ColumnOutlierStats>,
    pub outlier_rows: Vec<OutlierRow>,
}

fn percentile_sorted(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let pos = p * (sorted.len() - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = pos - lo as f64;
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
}

/// Detects numeric outliers across columns in parallel using IQR (falling back to Z-score when IQR == 0).
pub fn analyze_outliers(
    dataset: &Dataset,
    file_path: PathBuf,
    show_progress: bool,
) -> OutlierReport {
    let start = Instant::now();
    let total_rows = dataset.records.len();
    let total_columns = dataset.headers.len();

    if total_rows == 0 || total_columns == 0 {
        return OutlierReport {
            file_path,
            headers: dataset.headers.clone(),
            numeric_columns_checked: 0,
            total_outliers: 0,
            elapsed: start.elapsed(),
            columns: Vec::new(),
            outlier_rows: Vec::new(),
        };
    }

    let pb = if show_progress {
        Some(create_progress_bar(
            total_columns as u64,
            "Scanning numeric columns for outliers...",
        ))
    } else {
        None
    };

    // Analyze each column in parallel
    let col_results: Vec<Option<(ColumnOutlierStats, HashSet<usize>)>> = (0..total_columns)
        .into_par_iter()
        .map(|col_idx| {
            let mut values: Vec<(usize, f64)> = Vec::new();
            let mut non_missing = 0usize;

            for (row_idx, record) in dataset.records.iter().enumerate() {
                if let Some(raw) = record.get(col_idx)
                    && !is_missing_value(raw)
                {
                    non_missing += 1;
                    if let Ok(v) = raw.trim().parse::<f64>()
                        && v.is_finite()
                    {
                        values.push((row_idx + 1, v));
                    }
                }
            }

            if let Some(ref bar) = pb {
                bar.inc(1);
            }

            // Require at least 4 numeric values and >= 50% numeric to treat column as numeric
            if values.len() < 4 || values.len() * 2 < non_missing {
                return None;
            }

            let mut sorted: Vec<f64> = values.iter().map(|&(_, v)| v).collect();
            sorted.sort_by(f64::total_cmp);

            let q1 = percentile_sorted(&sorted, 0.25);
            let q3 = percentile_sorted(&sorted, 0.75);
            let iqr = q3 - q1;

            let (lower_fence, upper_fence, method) = if iqr > 0.0 {
                (q1 - 1.5 * iqr, q3 + 1.5 * iqr, "IQR (1.5x)")
            } else {
                let mean = sorted.iter().sum::<f64>() / sorted.len() as f64;
                let var = sorted
                    .iter()
                    .map(|v| (v - mean).powi(2))
                    .sum::<f64>()
                    / sorted.len() as f64;
                let std_dev = var.sqrt();
                if std_dev == 0.0 {
                    (mean, mean, "IQR (constant)")
                } else {
                    (mean - 3.0 * std_dev, mean + 3.0 * std_dev, "Z-score (3σ)")
                }
            };

            let mut flagged_rows = HashSet::new();
            let mut sample_rows = Vec::new();

            for &(row_num, v) in &values {
                if v < lower_fence || v > upper_fence {
                    flagged_rows.insert(row_num);
                    if sample_rows.len() < MAX_SAMPLE_OUTLIERS {
                        sample_rows.push((row_num, v));
                    }
                }
            }

            let stats = ColumnOutlierStats {
                index: col_idx,
                name: dataset.headers[col_idx].clone(),
                numeric_count: values.len(),
                outlier_count: flagged_rows.len(),
                lower_fence,
                upper_fence,
                method,
                sample_rows,
            };

            Some((stats, flagged_rows))
        })
        .collect();

    if let Some(bar) = pb {
        bar.finish_with_message("Outlier check complete");
    }

    let mut columns = Vec::new();
    let mut col_flagged: Vec<(usize, HashSet<usize>)> = Vec::new();
    let mut all_flagged_rows: HashSet<usize> = HashSet::new();
    let mut total_outliers = 0usize;

    for item in col_results.into_iter().flatten() {
        total_outliers += item.0.outlier_count;
        all_flagged_rows.extend(&item.1);
        col_flagged.push((item.0.index, item.1));
        columns.push(item.0);
    }

    let mut row_nums: Vec<usize> = all_flagged_rows.into_iter().collect();
    row_nums.sort_unstable();

    let outlier_rows = row_nums
        .into_iter()
        .map(|row_num| {
            let record = &dataset.records[row_num - 1];
            let cells = (0..total_columns)
                .map(|col_idx| {
                    let is_outlier = col_flagged
                        .iter()
                        .any(|(idx, set)| *idx == col_idx && set.contains(&row_num));
                    OutlierCell {
                        value: record.get(col_idx).unwrap_or("").to_string(),
                        is_outlier,
                    }
                })
                .collect();
            OutlierRow { row_number: row_num, cells }
        })
        .collect();

    let numeric_columns_checked = columns.len();
    OutlierReport {
        file_path,
        headers: dataset.headers.clone(),
        numeric_columns_checked,
        total_outliers,
        elapsed: start.elapsed(),
        columns,
        outlier_rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use csv::StringRecord;

    #[test]
    fn detects_numeric_outliers_with_iqr() {
        let dataset = Dataset {
            headers: vec!["name".into(), "score".into()],
            records: vec![
                StringRecord::from(vec!["A", "10"]),
                StringRecord::from(vec!["B", "12"]),
                StringRecord::from(vec!["C", "11"]),
                StringRecord::from(vec!["D", "13"]),
                StringRecord::from(vec!["E", "10"]),
                StringRecord::from(vec!["F", "12"]),
                StringRecord::from(vec!["G", "250"]),
            ],
        };

        let report = analyze_outliers(&dataset, PathBuf::from("out.csv"), false);
        assert_eq!(report.numeric_columns_checked, 1);
        assert_eq!(report.total_outliers, 1);
        assert_eq!(report.columns[0].sample_rows[0], (7, 250.0));
    }
}
