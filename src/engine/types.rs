use std::fmt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rayon::prelude::*;

use crate::engine::Dataset;
use crate::engine::missing::is_missing_value;
use crate::progress::create_progress_bar;

const MAX_SAMPLE_MISMATCHES: usize = 5;

/// Inferred primitive type for a non-missing CSV cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InferredType {
    Integer,
    Float,
    Boolean,
    Date,
    String,
}

impl fmt::Display for InferredType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Integer => write!(f, "int"),
            Self::Float => write!(f, "float"),
            Self::Boolean => write!(f, "bool"),
            Self::Date => write!(f, "date"),
            Self::String => write!(f, "string"),
        }
    }
}

/// Classifies a single non-missing string into its most specific inferred type.
#[inline]
pub fn classify_value(raw: &str) -> InferredType {
    let s = raw.trim();
    if s.eq_ignore_ascii_case("true") || s.eq_ignore_ascii_case("false") {
        return InferredType::Boolean;
    }
    if s.parse::<i64>().is_ok() {
        return InferredType::Integer;
    }
    if s.parse::<f64>().is_ok_and(f64::is_finite) {
        return InferredType::Float;
    }
    if looks_like_date(s) {
        return InferredType::Date;
    }
    InferredType::String
}

fn looks_like_date(s: &str) -> bool {
    // Matches YYYY-MM-DD or YYYY/MM/DD
    let bytes = s.as_bytes();
    if bytes.len() != 10 {
        return false;
    }
    let sep = bytes[4];
    if (sep != b'-' && sep != b'/') || bytes[7] != sep {
        return false;
    }
    bytes[0..4].iter().all(u8::is_ascii_digit)
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[8..10].iter().all(u8::is_ascii_digit)
}

#[inline]
fn is_compatible(expected: InferredType, actual: InferredType) -> bool {
    match expected {
        InferredType::Float => matches!(actual, InferredType::Float | InferredType::Integer),
        _ => expected == actual,
    }
}

#[derive(Debug, Clone)]
pub struct TypeMismatchSample {
    pub row_number: usize,
    pub value: String,
    pub detected: InferredType,
}

#[derive(Debug, Clone)]
pub struct ColumnTypeStats {
    pub index: usize,
    pub name: String,
    pub dominant_type: InferredType,
    pub non_missing_count: usize,
    pub mismatch_count: usize,
    pub mismatch_pct: f64,
    pub sample_mismatches: Vec<TypeMismatchSample>,
}

#[derive(Debug, Clone)]
pub struct TypeMismatchCell {
    pub value: String,
    pub is_mismatch: bool,
}

#[derive(Debug, Clone)]
pub struct TypeMismatchRow {
    pub row_number: usize,
    pub cells: Vec<TypeMismatchCell>,
}

#[derive(Debug, Clone)]
pub struct TypeReport {
    pub file_path: PathBuf,
    pub headers: Vec<String>,
    pub total_rows: usize,
    pub total_columns: usize,
    pub total_mismatches: usize,
    pub elapsed: Duration,
    pub columns: Vec<ColumnTypeStats>,
    pub mismatch_rows: Vec<TypeMismatchRow>,
}

#[derive(Clone, Default)]
struct TypeCounts {
    int_count: usize,
    float_count: usize,
    bool_count: usize,
    date_count: usize,
    str_count: usize,
}

impl TypeCounts {
    fn add(&mut self, t: InferredType) {
        match t {
            InferredType::Integer => self.int_count += 1,
            InferredType::Float => self.float_count += 1,
            InferredType::Boolean => self.bool_count += 1,
            InferredType::Date => self.date_count += 1,
            InferredType::String => self.str_count += 1,
        }
    }

    fn merge(&mut self, other: &Self) {
        self.int_count += other.int_count;
        self.float_count += other.float_count;
        self.bool_count += other.bool_count;
        self.date_count += other.date_count;
        self.str_count += other.str_count;
    }

    fn dominant(&self) -> InferredType {
        let numeric = self.int_count + self.float_count;
        let candidates = [
            (numeric, if self.float_count > 0 { InferredType::Float } else { InferredType::Integer }),
            (self.bool_count, InferredType::Boolean),
            (self.date_count, InferredType::Date),
            (self.str_count, InferredType::String),
        ];

        candidates
            .into_iter()
            .max_by_key(|(count, _)| *count)
            .filter(|(count, _)| *count > 0)
            .map_or(InferredType::String, |(_, t)| t)
    }
}

/// Infers column types in parallel and flags any cells that don't match their column's dominant type.
pub fn analyze_types(dataset: &Dataset, file_path: PathBuf, show_progress: bool) -> TypeReport {
    let start = Instant::now();
    let total_rows = dataset.records.len();
    let total_columns = dataset.headers.len();

    if total_rows == 0 || total_columns == 0 {
        let columns = dataset
            .headers
            .iter()
            .enumerate()
            .map(|(index, name)| ColumnTypeStats {
                index,
                name: name.clone(),
                dominant_type: InferredType::String,
                non_missing_count: 0,
                mismatch_count: 0,
                mismatch_pct: 0.0,
                sample_mismatches: Vec::new(),
            })
            .collect();

        return TypeReport {
            file_path,
            headers: dataset.headers.clone(),
            total_rows,
            total_columns,
            total_mismatches: 0,
            elapsed: start.elapsed(),
            columns,
            mismatch_rows: Vec::new(),
        };
    }

    let pb = if show_progress {
        Some(create_progress_bar(total_rows as u64, "Inferring column types..."))
    } else {
        None
    };

    let chunk_size = (total_rows / (rayon::current_num_threads() * 4)).clamp(64, 4096);

    // Pass 1: count types per column in parallel
    let counts = dataset
        .records
        .par_chunks(chunk_size)
        .map(|chunk| {
            let mut local = vec![TypeCounts::default(); total_columns];
            for record in chunk {
                for (col_idx, c) in local.iter_mut().enumerate() {
                    if let Some(raw) = record.get(col_idx)
                        && !is_missing_value(raw)
                    {
                        c.add(classify_value(raw));
                    }
                }
            }
            if let Some(ref bar) = pb {
                bar.inc(chunk.len() as u64);
            }
            local
        })
        .reduce(
            || vec![TypeCounts::default(); total_columns],
            |mut a, b| {
                for (ca, cb) in a.iter_mut().zip(b.iter()) {
                    ca.merge(cb);
                }
                a
            },
        );

    let dominant_types: Vec<InferredType> = counts.iter().map(TypeCounts::dominant).collect();

    // Pass 2: collect mismatches in parallel
    let (mismatch_counts, samples, mut mismatch_rows) = dataset
        .records
        .par_chunks(chunk_size)
        .enumerate()
        .map(|(chunk_idx, chunk)| {
            let mut local_counts = vec![0usize; total_columns];
            let mut local_samples: Vec<Vec<TypeMismatchSample>> = vec![Vec::new(); total_columns];
            let mut local_rows = Vec::new();
            let base_row = chunk_idx * chunk_size;

            for (offset, record) in chunk.iter().enumerate() {
                let row_num = base_row + offset + 1;
                let mut row_has_mismatch = false;
                let mut row_cells = Vec::with_capacity(total_columns);

                for col_idx in 0..total_columns {
                    let raw = record.get(col_idx).unwrap_or("");
                    let mut is_mismatch = false;

                    if !is_missing_value(raw) {
                        let actual = classify_value(raw);
                        if !is_compatible(dominant_types[col_idx], actual) {
                            is_mismatch = true;
                            row_has_mismatch = true;
                            local_counts[col_idx] += 1;
                            if local_samples[col_idx].len() < MAX_SAMPLE_MISMATCHES {
                                local_samples[col_idx].push(TypeMismatchSample {
                                    row_number: row_num,
                                    value: raw.trim().to_string(),
                                    detected: actual,
                                });
                            }
                        }
                    }

                    row_cells.push(TypeMismatchCell {
                        value: raw.to_string(),
                        is_mismatch,
                    });
                }

                if row_has_mismatch {
                    local_rows.push(TypeMismatchRow {
                        row_number: row_num,
                        cells: row_cells,
                    });
                }
            }

            (local_counts, local_samples, local_rows)
        })
        .reduce(
            || {
                (
                    vec![0usize; total_columns],
                    vec![Vec::new(); total_columns],
                    Vec::new(),
                )
            },
            |(mut ca, mut sa, mut ra), (cb, sb, rb)| {
                for i in 0..total_columns {
                    ca[i] += cb[i];
                    for s in sb[i].iter() {
                        if sa[i].len() >= MAX_SAMPLE_MISMATCHES {
                            break;
                        }
                        sa[i].push(s.clone());
                    }
                }
                ra.extend(rb);
                (ca, sa, ra)
            },
        );

    if let Some(bar) = pb {
        bar.finish_with_message("Type check complete");
    }

    mismatch_rows.sort_unstable_by_key(|r| r.row_number);

    let mut total_mismatches = 0usize;
    let columns = dataset
        .headers
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let c = &counts[index];
            let non_missing_count =
                c.int_count + c.float_count + c.bool_count + c.date_count + c.str_count;
            let mismatch_count = mismatch_counts[index];
            total_mismatches += mismatch_count;
            let mismatch_pct = if non_missing_count == 0 {
                0.0
            } else {
                (mismatch_count as f64 / non_missing_count as f64) * 100.0
            };

            let mut sample_mismatches = samples[index].clone();
            sample_mismatches.sort_unstable_by_key(|s| s.row_number);

            ColumnTypeStats {
                index,
                name: name.clone(),
                dominant_type: dominant_types[index],
                non_missing_count,
                mismatch_count,
                mismatch_pct,
                sample_mismatches,
            }
        })
        .collect();

    TypeReport {
        file_path,
        headers: dataset.headers.clone(),
        total_rows,
        total_columns,
        total_mismatches,
        elapsed: start.elapsed(),
        columns,
        mismatch_rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use csv::StringRecord;

    #[test]
    fn classifies_types_and_flags_mismatches() {
        let dataset = Dataset {
            headers: vec!["id".into(), "age".into(), "active".into(), "joined".into()],
            records: vec![
                StringRecord::from(vec!["1", "25", "true", "2026-01-10"]),
                StringRecord::from(vec!["2", "thirty", "false", "2026-02-15"]),
                StringRecord::from(vec!["3", "40", "maybe", "not-a-date"]),
                StringRecord::from(vec!["4", "NA", "true", "2026-03-01"]),
            ],
        };

        let report = analyze_types(&dataset, PathBuf::from("types.csv"), false);
        assert_eq!(report.total_mismatches, 3);
        assert_eq!(report.columns[1].dominant_type, InferredType::Integer);
        assert_eq!(report.columns[1].mismatch_count, 1);
        assert_eq!(report.columns[2].dominant_type, InferredType::Boolean);
        assert_eq!(report.columns[2].mismatch_count, 1);
        assert_eq!(report.columns[3].dominant_type, InferredType::Date);
        assert_eq!(report.columns[3].mismatch_count, 1);
    }
}
