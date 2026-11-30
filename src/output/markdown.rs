use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::engine::duplicates::DuplicateReport;
use crate::engine::missing::MissingReport;

/// Resolves the output Markdown report path for a given operation suffix.
pub fn resolve_report_path(input_csv: &Path, custom_path: Option<&Path>, suffix: &str) -> PathBuf {
    if let Some(path) = custom_path {
        return path.to_path_buf();
    }

    let stem = input_csv
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("dataset");

    PathBuf::from(format!("{stem}_{suffix}_report.md"))
}

/// Escapes pipe characters and newlines so values fit cleanly inside Markdown table cells.
fn escape_md_cell(value: &str) -> String {
    value
        .replace('|', "\\|")
        .replace('\r', "")
        .replace('\n', " ")
}

/// Builds the full Markdown report string for a missing-value analysis.
pub fn build_missing_markdown(report: &MissingReport) -> String {
    let mut md = String::new();

    let completeness_pct = if report.total_cells == 0 {
        100.0
    } else {
        ((report.total_cells - report.total_missing) as f64 / report.total_cells as f64) * 100.0
    };

    let _ = writeln!(md, "# TDA Missing Value Report\n");
    let _ = writeln!(md, "## Summary\n");
    let _ = writeln!(md, "| Metric | Value |");
    let _ = writeln!(md, "| --- | --- |");
    let _ = writeln!(md, "| **File** | `{}` |", report.file_path.display());
    let _ = writeln!(
        md,
        "| **Shape** | {} rows × {} columns ({} cells) |",
        report.total_rows, report.total_columns, report.total_cells
    );
    let _ = writeln!(md, "| **Missing Cells** | {} |", report.total_missing);
    let _ = writeln!(md, "| **Affected Rows** | {} |", report.affected_rows.len());
    let _ = writeln!(md, "| **Completeness** | {completeness_pct:.2}% |");
    let _ = writeln!(md, "| **Runtime** | {:.2?} |\n", report.elapsed);

    let _ = writeln!(md, "## Column Summary\n");
    let _ = writeln!(
        md,
        "| # | Column | Missing | Present | Missing % | Status | Sample Missing Rows |"
    );
    let _ = writeln!(md, "| ---: | --- | ---: | ---: | ---: | --- | --- |");

    for col in &report.columns {
        let status = if col.missing_count == 0 {
            "🟢 OK"
        } else if col.missing_pct < 20.0 {
            "🟡 Partial"
        } else {
            "🔴 High"
        };

        let samples = if col.sample_rows.is_empty() {
            "—".to_string()
        } else {
            let joined: Vec<String> = col.sample_rows.iter().map(ToString::to_string).collect();
            if col.missing_count > col.sample_rows.len() {
                format!("{} …", joined.join(", "))
            } else {
                joined.join(", ")
            }
        };

        let _ = writeln!(
            md,
            "| {} | {} | {} | {} | {:.2}% | {} | {} |",
            col.index + 1,
            escape_md_cell(&col.name),
            col.missing_count,
            col.present_count,
            col.missing_pct,
            status,
            samples
        );
    }

    let _ = writeln!(md, "\n## Affected Rows Detail\n");
    if report.affected_rows.is_empty() {
        let _ = writeln!(md, "No missing values were detected in any row.");
        return md;
    }

    let _ = writeln!(
        md,
        "Showing all **{}** rows containing at least one missing value:\n",
        report.affected_rows.len()
    );

    let _ = write!(md, "| Row # |");
    for col in &report.columns {
        let _ = write!(md, " {} |", escape_md_cell(&col.name));
    }
    let _ = writeln!(md);

    let _ = write!(md, "| ---: |");
    for _ in &report.columns {
        let _ = write!(md, " --- |");
    }
    let _ = writeln!(md);

    for row in &report.affected_rows {
        let _ = write!(md, "| {} |", row.row_number);
        for cell in &row.cells {
            if cell.is_missing {
                let raw = cell.value.trim();
                if raw.is_empty() {
                    let _ = write!(md, " 🟥 **MISSING** |");
                } else {
                    let _ = write!(md, " 🟥 **MISSING** (`{}`) |", escape_md_cell(raw));
                }
            } else {
                let _ = write!(md, " {} |", escape_md_cell(&cell.value));
            }
        }
        let _ = writeln!(md);
    }

    md
}

/// Writes the missing-value Markdown report to disk and returns the written path.
pub fn write_missing_markdown_report(
    report: &MissingReport,
    custom_path: Option<&Path>,
) -> Result<PathBuf> {
    let out_path = resolve_report_path(&report.file_path, custom_path, "missing");
    write_markdown_file(&out_path, &build_missing_markdown(report))?;
    Ok(out_path)
}

/// Builds the full Markdown report string for a duplicate-ID analysis.
pub fn build_duplicates_markdown(report: &DuplicateReport) -> String {
    let mut md = String::new();

    let _ = writeln!(md, "# TDA Duplicate ID Report\n");
    let _ = writeln!(md, "## Summary\n");
    let _ = writeln!(md, "| Metric | Value |");
    let _ = writeln!(md, "| --- | --- |");
    let _ = writeln!(md, "| **File** | `{}` |", report.file_path.display());
    let _ = writeln!(
        md,
        "| **Key Column** | `{}` (column #{}) |",
        report.key_column_name,
        report.key_column_index + 1
    );
    let _ = writeln!(md, "| **Total Rows** | {} |", report.total_rows);
    let _ = writeln!(md, "| **Unique IDs** | {} |", report.unique_ids);
    let _ = writeln!(
        md,
        "| **Duplicate IDs** | {} |",
        report.duplicate_id_count
    );
    let _ = writeln!(
        md,
        "| **Extra Duplicate Rows** | {} |",
        report.total_extra_rows
    );
    let _ = writeln!(md, "| **Missing Key Rows** | {} |", report.missing_key_rows);
    let _ = writeln!(md, "| **Runtime** | {:.2?} |\n", report.elapsed);

    let _ = writeln!(md, "## Duplicate ID Groups\n");
    if report.groups.is_empty() {
        let _ = writeln!(
            md,
            "No duplicate IDs were found in column `{}`.",
            report.key_column_name
        );
        return md;
    }

    let _ = writeln!(
        md,
        "| # | ID ({}) | Occurrences | Extra Copies | Row Numbers |",
        escape_md_cell(&report.key_column_name)
    );
    let _ = writeln!(md, "| ---: | --- | ---: | ---: | --- |");

    for (idx, group) in report.groups.iter().enumerate() {
        let rows_str = group
            .row_numbers
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(
            md,
            "| {} | 🔴 `{}` | {} | {} | {} |",
            idx + 1,
            escape_md_cell(&group.id_value),
            group.count,
            group.extra_copies,
            rows_str
        );
    }

    let _ = writeln!(md, "\n## Duplicate Rows Detail\n");
    let _ = write!(md, "| Row # |");
    for h in &report.headers {
        let _ = write!(md, " {} |", escape_md_cell(h));
    }
    let _ = writeln!(md);

    let _ = write!(md, "| ---: |");
    for _ in &report.headers {
        let _ = write!(md, " --- |");
    }
    let _ = writeln!(md);

    for row in &report.duplicate_rows {
        let _ = write!(md, "| {} |", row.row_number);
        for (col_idx, val) in row.cells.iter().enumerate() {
            if col_idx == report.key_column_index {
                let _ = write!(md, " 🔴 **{}** |", escape_md_cell(val.trim()));
            } else {
                let _ = write!(md, " {} |", escape_md_cell(val));
            }
        }
        let _ = writeln!(md);
    }

    md
}

/// Writes the duplicate-ID Markdown report to disk and returns the written path.
pub fn write_duplicates_markdown_report(
    report: &DuplicateReport,
    custom_path: Option<&Path>,
) -> Result<PathBuf> {
    let out_path = resolve_report_path(&report.file_path, custom_path, "duplicates");
    write_markdown_file(&out_path, &build_duplicates_markdown(report))?;
    Ok(out_path)
}

fn write_markdown_file(out_path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory {}", parent.display()))?;
    }

    fs::write(out_path, content)
        .with_context(|| format!("Failed to write Markdown report to {}", out_path.display()))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Dataset;
    use crate::engine::missing::analyze_missing;
    use csv::StringRecord;

    #[test]
    fn resolves_default_and_custom_report_paths() {
        assert_eq!(
            resolve_report_path(Path::new("examples/sample.csv"), None, "missing"),
            PathBuf::from("sample_missing_report.md")
        );
        assert_eq!(
            resolve_report_path(Path::new("examples/sample.csv"), None, "duplicates"),
            PathBuf::from("sample_duplicates_report.md")
        );
        assert_eq!(
            resolve_report_path(
                Path::new("examples/sample.csv"),
                Some(Path::new("out/r.md")),
                "missing"
            ),
            PathBuf::from("out/r.md")
        );
    }

    #[test]
    fn renders_markdown_report_with_affected_rows() {
        let dataset = Dataset {
            headers: vec!["id".into(), "name".into(), "score".into()],
            records: vec![
                StringRecord::from(vec!["1", "Alice", "95"]),
                StringRecord::from(vec!["2", "", "NA"]),
            ],
        };
        let report = analyze_missing(&dataset, PathBuf::from("data.csv"), false);
        let md = build_missing_markdown(&report);

        assert!(md.contains("# TDA Missing Value Report"));
        assert!(md.contains("| 2 | name | 1 | 1 | 50.00% | 🔴 High | 2 |"));
        assert!(!md.contains("| 1 | 1 | Alice |"));
        assert!(md.contains("| 2 | 2 | 🟥 **MISSING** | 🟥 **MISSING** (`NA`) |"));
    }
}
