use colored::Colorize;
use comfy_table::modifiers::UTF8_ROUND_CORNERS;
use comfy_table::presets::UTF8_FULL;
use comfy_table::{Attribute, Cell, CellAlignment, Color, ContentArrangement, Table};

use crate::engine::duplicates::DuplicateReport;
use crate::engine::missing::{ColumnMissingStats, MissingReport};
use crate::engine::outliers::OutlierReport;
use crate::engine::stats::{ColumnKindStats, StatsReport};
use crate::engine::types::TypeReport;

/// Renders the missing-value analysis report with a colorful summary and table view.
pub fn render_missing_report(report: &MissingReport) {
    println!();
    println!(
        "{} {}",
        "◆ TDA".bright_cyan().bold(),
        "— Tabular Data Analyzer (Missing Value Check)"
            .bright_white()
            .bold()
    );
    println!("{}", "─".repeat(64).bright_black());

    let completeness_pct = if report.total_cells == 0 {
        100.0
    } else {
        ((report.total_cells - report.total_missing) as f64 / report.total_cells as f64) * 100.0
    };

    let completeness_str = format!("{completeness_pct:.2}%");
    let completeness_colored = if report.total_missing == 0 {
        completeness_str.bright_green().bold()
    } else if completeness_pct >= 80.0 {
        completeness_str.bright_yellow().bold()
    } else {
        completeness_str.bright_red().bold()
    };

    println!(
        "  {} {}",
        "File:".bright_black(),
        report.file_path.display().to_string().bright_white()
    );
    println!(
        "  {} {} rows × {} columns ({} cells)",
        "Shape:".bright_black(),
        report.total_rows.to_string().cyan().bold(),
        report.total_columns.to_string().cyan().bold(),
        report.total_cells.to_string().white()
    );
    println!(
        "  {} {} missing cells | Completeness: {}",
        "Quality:".bright_black(),
        if report.total_missing == 0 {
            "0".bright_green().bold()
        } else {
            report.total_missing.to_string().bright_red().bold()
        },
        completeness_colored
    );
    println!(
        "  {} {:.2?} (parallel across {} threads)",
        "Runtime:".bright_black(),
        report.elapsed,
        rayon::current_num_threads().to_string().magenta()
    );
    println!();

    if report.columns.is_empty() {
        println!("  {}", "No columns found in dataset.".yellow());
        return;
    }

    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(vec![
            header_cell("#"),
            header_cell("Column"),
            header_cell("Missing"),
            header_cell("Present"),
            header_cell("Missing %"),
            header_cell("Status"),
            header_cell("Sample Missing Rows"),
        ]);

    for col in &report.columns {
        table.add_row(build_column_row(col));
    }

    println!("{table}");
    println!();

    if report.total_missing == 0 {
        println!(
            "  {} {}",
            "✔".bright_green().bold(),
            "No missing values detected across all columns!"
                .bright_green()
                .bold()
        );
    } else {
        let affected_cols = report
            .columns
            .iter()
            .filter(|c| c.missing_count > 0)
            .count();
        println!(
            "  {} {} of {} columns contain missing values (empty, NA, N/A, null, none, nan, nil).",
            "!".bright_yellow().bold(),
            affected_cols.to_string().bright_yellow().bold(),
            report.total_columns
        );

        render_affected_rows_preview(report);
    }
    println!();
}

const TERMINAL_ROW_PREVIEW_LIMIT: usize = 10;

fn render_affected_rows_preview(report: &MissingReport) {
    if report.affected_rows.is_empty() {
        return;
    }

    let shown = report.affected_rows.len().min(TERMINAL_ROW_PREVIEW_LIMIT);
    println!();
    println!(
        "  {} {} (showing {} of {} affected rows; missing cells highlighted in red)",
        "▸".bright_cyan().bold(),
        "Affected Rows Preview".bright_white().bold(),
        shown.to_string().cyan().bold(),
        report.affected_rows.len().to_string().cyan().bold()
    );

    let mut preview = Table::new();
    preview
        .load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic);

    let mut headers = vec![header_cell("Row #")];
    headers.extend(report.columns.iter().map(|c| header_cell(&c.name)));
    preview.set_header(headers);

    for row in report.affected_rows.iter().take(TERMINAL_ROW_PREVIEW_LIMIT) {
        let mut cells = vec![
            Cell::new(row.row_number)
                .set_alignment(CellAlignment::Right)
                .fg(Color::DarkGrey),
        ];

        for entry in &row.cells {
            if entry.is_missing {
                let label = if entry.value.trim().is_empty() {
                    " MISSING ".to_string()
                } else {
                    format!(" {} ", entry.value.trim())
                };
                cells.push(
                    Cell::new(label)
                        .fg(Color::White)
                        .bg(Color::Red)
                        .add_attribute(Attribute::Bold),
                );
            } else {
                cells.push(Cell::new(&entry.value).fg(Color::White));
            }
        }

        preview.add_row(cells);
    }

    println!("{preview}");
}

/// Renders the duplicate-ID analysis report with a colorful summary and table view.
pub fn render_duplicate_report(report: &DuplicateReport) {
    println!();
    println!(
        "{} {}",
        "◆ TDA".bright_cyan().bold(),
        "— Tabular Data Analyzer (Duplicate ID Check)"
            .bright_white()
            .bold()
    );
    println!("{}", "─".repeat(64).bright_black());

    println!(
        "  {} {}",
        "File:".bright_black(),
        report.file_path.display().to_string().bright_white()
    );
    println!(
        "  {} {} (column #{})",
        "Key Column:".bright_black(),
        report.key_column_name.bright_cyan().bold(),
        report.key_column_index + 1
    );
    println!(
        "  {} {} rows | {} unique IDs | {} duplicate IDs ({} extra rows)",
        "Summary:".bright_black(),
        report.total_rows.to_string().cyan().bold(),
        report.unique_ids.to_string().green().bold(),
        if report.duplicate_id_count == 0 {
            "0".bright_green().bold()
        } else {
            report.duplicate_id_count.to_string().bright_red().bold()
        },
        report.total_extra_rows.to_string().yellow()
    );
    if report.missing_key_rows > 0 {
        println!(
            "  {} {} rows had a missing/empty key (excluded from duplicate grouping)",
            "Notice:".bright_black(),
            report.missing_key_rows.to_string().yellow().bold()
        );
    }
    println!(
        "  {} {:.2?} (parallel across {} threads)",
        "Runtime:".bright_black(),
        report.elapsed,
        rayon::current_num_threads().to_string().magenta()
    );
    println!();

    if report.groups.is_empty() {
        println!(
            "  {} {}",
            "✔".bright_green().bold(),
            format!(
                "No duplicate IDs found in column '{}'!",
                report.key_column_name
            )
            .bright_green()
            .bold()
        );
        println!();
        return;
    }

    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(vec![
            header_cell("#"),
            header_cell(&format!("ID ({})", report.key_column_name)),
            header_cell("Occurrences"),
            header_cell("Extra Copies"),
            header_cell("Row Numbers"),
        ]);

    for (idx, group) in report.groups.iter().enumerate() {
        let rows_str = if group.row_numbers.len() > 8 {
            let head: Vec<String> = group.row_numbers[..8]
                .iter()
                .map(ToString::to_string)
                .collect();
            format!("{} … (+{})", head.join(", "), group.row_numbers.len() - 8)
        } else {
            group
                .row_numbers
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        };

        let count_color = if group.count >= 3 {
            Color::Red
        } else {
            Color::Yellow
        };

        table.add_row(vec![
            Cell::new(idx + 1)
                .set_alignment(CellAlignment::Right)
                .fg(Color::DarkGrey),
            Cell::new(&group.id_value)
                .fg(Color::White)
                .bg(Color::Red)
                .add_attribute(Attribute::Bold),
            Cell::new(group.count)
                .set_alignment(CellAlignment::Right)
                .fg(count_color)
                .add_attribute(Attribute::Bold),
            Cell::new(group.extra_copies)
                .set_alignment(CellAlignment::Right)
                .fg(Color::Yellow),
            Cell::new(rows_str).fg(Color::White),
        ]);
    }

    println!("{table}");
    render_duplicate_rows_preview(report);
    println!();
}

fn render_duplicate_rows_preview(report: &DuplicateReport) {
    if report.duplicate_rows.is_empty() {
        return;
    }

    let shown = report.duplicate_rows.len().min(TERMINAL_ROW_PREVIEW_LIMIT);
    println!();
    println!(
        "  {} {} (showing {} of {} duplicate rows; duplicate IDs highlighted in red)",
        "▸".bright_cyan().bold(),
        "Duplicate Rows Preview".bright_white().bold(),
        shown.to_string().cyan().bold(),
        report.duplicate_rows.len().to_string().cyan().bold()
    );

    let mut preview = Table::new();
    preview
        .load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic);

    let mut headers = vec![header_cell("Row #")];
    headers.extend(report.headers.iter().map(|h| header_cell(h)));
    preview.set_header(headers);

    for row in report.duplicate_rows.iter().take(TERMINAL_ROW_PREVIEW_LIMIT) {
        let mut cells = vec![
            Cell::new(row.row_number)
                .set_alignment(CellAlignment::Right)
                .fg(Color::DarkGrey),
        ];

        for (col_idx, val) in row.cells.iter().enumerate() {
            if col_idx == report.key_column_index {
                cells.push(
                    Cell::new(format!(" {} ", val.trim()))
                        .fg(Color::White)
                        .bg(Color::Red)
                        .add_attribute(Attribute::Bold),
                );
            } else {
                cells.push(Cell::new(val).fg(Color::White));
            }
        }

        preview.add_row(cells);
    }

    println!("{preview}");
}

/// Renders the column type-inference and mismatch report.
pub fn render_type_report(report: &TypeReport) {
    println!();
    println!(
        "{} {}",
        "◆ TDA".bright_cyan().bold(),
        "— Tabular Data Analyzer (Type Check)"
            .bright_white()
            .bold()
    );
    println!("{}", "─".repeat(64).bright_black());
    println!(
        "  {} {}",
        "File:".bright_black(),
        report.file_path.display().to_string().bright_white()
    );
    println!(
        "  {} {} rows × {} columns | {} type mismatches",
        "Summary:".bright_black(),
        report.total_rows.to_string().cyan().bold(),
        report.total_columns.to_string().cyan().bold(),
        if report.total_mismatches == 0 {
            "0".bright_green().bold()
        } else {
            report.total_mismatches.to_string().bright_red().bold()
        }
    );
    println!(
        "  {} {:.2?} (parallel across {} threads)",
        "Runtime:".bright_black(),
        report.elapsed,
        rayon::current_num_threads().to_string().magenta()
    );
    println!();

    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(vec![
            header_cell("#"),
            header_cell("Column"),
            header_cell("Inferred Type"),
            header_cell("Non-Missing"),
            header_cell("Mismatches"),
            header_cell("Mismatch %"),
            header_cell("Status"),
            header_cell("Sample Mismatches"),
        ]);

    for col in &report.columns {
        let color = if col.mismatch_count == 0 {
            Color::Green
        } else if col.mismatch_pct < 10.0 {
            Color::Yellow
        } else {
            Color::Red
        };
        let status = if col.mismatch_count == 0 {
            "OK"
        } else {
            "Mismatch"
        };
        let samples = if col.sample_mismatches.is_empty() {
            "—".to_string()
        } else {
            col.sample_mismatches
                .iter()
                .map(|s| format!("r{}: '{}' ({})", s.row_number, s.value, s.detected))
                .collect::<Vec<_>>()
                .join(", ")
        };

        table.add_row(vec![
            Cell::new(col.index + 1)
                .set_alignment(CellAlignment::Right)
                .fg(Color::DarkGrey),
            Cell::new(&col.name).add_attribute(Attribute::Bold),
            Cell::new(col.dominant_type.to_string()).fg(Color::Cyan),
            Cell::new(col.non_missing_count).set_alignment(CellAlignment::Right),
            Cell::new(col.mismatch_count)
                .set_alignment(CellAlignment::Right)
                .fg(color),
            Cell::new(format!("{:.2}%", col.mismatch_pct))
                .set_alignment(CellAlignment::Right)
                .fg(color),
            Cell::new(status).fg(color).add_attribute(Attribute::Bold),
            Cell::new(samples).fg(if col.sample_mismatches.is_empty() {
                Color::DarkGrey
            } else {
                Color::White
            }),
        ]);
    }

    println!("{table}");

    if report.total_mismatches == 0 {
        println!();
        println!(
            "  {} {}",
            "✔".bright_green().bold(),
            "All non-missing values match their inferred column types!"
                .bright_green()
                .bold()
        );
    } else if !report.mismatch_rows.is_empty() {
        let shown = report.mismatch_rows.len().min(TERMINAL_ROW_PREVIEW_LIMIT);
        println!();
        println!(
            "  {} {} (showing {} of {} rows; mismatched cells highlighted in red)",
            "▸".bright_cyan().bold(),
            "Type Mismatch Rows Preview".bright_white().bold(),
            shown.to_string().cyan().bold(),
            report.mismatch_rows.len().to_string().cyan().bold()
        );

        let mut preview = Table::new();
        preview
            .load_preset(UTF8_FULL)
            .apply_modifier(UTF8_ROUND_CORNERS)
            .set_content_arrangement(ContentArrangement::Dynamic);

        let mut headers = vec![header_cell("Row #")];
        headers.extend(report.headers.iter().map(|h| header_cell(h)));
        preview.set_header(headers);

        for row in report.mismatch_rows.iter().take(TERMINAL_ROW_PREVIEW_LIMIT) {
            let mut cells = vec![
                Cell::new(row.row_number)
                    .set_alignment(CellAlignment::Right)
                    .fg(Color::DarkGrey),
            ];
            for entry in &row.cells {
                if entry.is_mismatch {
                    cells.push(
                        Cell::new(format!(" {} ", entry.value.trim()))
                            .fg(Color::White)
                            .bg(Color::Red)
                            .add_attribute(Attribute::Bold),
                    );
                } else {
                    cells.push(Cell::new(&entry.value).fg(Color::White));
                }
            }
            preview.add_row(cells);
        }
        println!("{preview}");
    }
    println!();
}

/// Renders the numeric outlier detection report.
pub fn render_outlier_report(report: &OutlierReport) {
    println!();
    println!(
        "{} {}",
        "◆ TDA".bright_cyan().bold(),
        "— Tabular Data Analyzer (Outlier Check)"
            .bright_white()
            .bold()
    );
    println!("{}", "─".repeat(64).bright_black());
    println!(
        "  {} {}",
        "File:".bright_black(),
        report.file_path.display().to_string().bright_white()
    );
    println!(
        "  {} {} numeric columns checked | {} outliers detected",
        "Summary:".bright_black(),
        report.numeric_columns_checked.to_string().cyan().bold(),
        if report.total_outliers == 0 {
            "0".bright_green().bold()
        } else {
            report.total_outliers.to_string().bright_red().bold()
        }
    );
    println!(
        "  {} {:.2?} (parallel across {} threads)",
        "Runtime:".bright_black(),
        report.elapsed,
        rayon::current_num_threads().to_string().magenta()
    );
    println!();

    if report.columns.is_empty() {
        println!(
            "  {}",
            "No numeric columns with enough values (>= 4) found for outlier detection.".yellow()
        );
        println!();
        return;
    }

    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(vec![
            header_cell("#"),
            header_cell("Column"),
            header_cell("Method"),
            header_cell("Valid Nums"),
            header_cell("Fence Range"),
            header_cell("Outliers"),
            header_cell("Sample Outliers"),
        ]);

    for col in &report.columns {
        let color = if col.outlier_count == 0 {
            Color::Green
        } else {
            Color::Red
        };
        let samples = if col.sample_rows.is_empty() {
            "—".to_string()
        } else {
            col.sample_rows
                .iter()
                .map(|(r, v)| format!("r{r}: {v}"))
                .collect::<Vec<_>>()
                .join(", ")
        };

        table.add_row(vec![
            Cell::new(col.index + 1)
                .set_alignment(CellAlignment::Right)
                .fg(Color::DarkGrey),
            Cell::new(&col.name).add_attribute(Attribute::Bold),
            Cell::new(col.method).fg(Color::Cyan),
            Cell::new(col.numeric_count).set_alignment(CellAlignment::Right),
            Cell::new(format!("[{:.2}, {:.2}]", col.lower_fence, col.upper_fence))
                .fg(Color::DarkGrey),
            Cell::new(col.outlier_count)
                .set_alignment(CellAlignment::Right)
                .fg(color)
                .add_attribute(Attribute::Bold),
            Cell::new(samples).fg(if col.sample_rows.is_empty() {
                Color::DarkGrey
            } else {
                Color::White
            }),
        ]);
    }

    println!("{table}");

    if report.total_outliers == 0 {
        println!();
        println!(
            "  {} {}",
            "✔".bright_green().bold(),
            "No numeric outliers detected!".bright_green().bold()
        );
    } else if !report.outlier_rows.is_empty() {
        let shown = report.outlier_rows.len().min(TERMINAL_ROW_PREVIEW_LIMIT);
        println!();
        println!(
            "  {} {} (showing {} of {} rows; outlier cells highlighted in red)",
            "▸".bright_cyan().bold(),
            "Outlier Rows Preview".bright_white().bold(),
            shown.to_string().cyan().bold(),
            report.outlier_rows.len().to_string().cyan().bold()
        );

        let mut preview = Table::new();
        preview
            .load_preset(UTF8_FULL)
            .apply_modifier(UTF8_ROUND_CORNERS)
            .set_content_arrangement(ContentArrangement::Dynamic);

        let mut headers = vec![header_cell("Row #")];
        headers.extend(report.headers.iter().map(|h| header_cell(h)));
        preview.set_header(headers);

        for row in report.outlier_rows.iter().take(TERMINAL_ROW_PREVIEW_LIMIT) {
            let mut cells = vec![
                Cell::new(row.row_number)
                    .set_alignment(CellAlignment::Right)
                    .fg(Color::DarkGrey),
            ];
            for entry in &row.cells {
                if entry.is_outlier {
                    cells.push(
                        Cell::new(format!(" {} ", entry.value.trim()))
                            .fg(Color::White)
                            .bg(Color::Red)
                            .add_attribute(Attribute::Bold),
                    );
                } else {
                    cells.push(Cell::new(&entry.value).fg(Color::White));
                }
            }
            preview.add_row(cells);
        }
        println!("{preview}");
    }
    println!();
}

/// Renders the per-column summary statistics table.
pub fn render_stats_report(report: &StatsReport) {
    println!();
    println!(
        "{} {}",
        "◆ TDA".bright_cyan().bold(),
        "— Tabular Data Analyzer (Column Statistics)"
            .bright_white()
            .bold()
    );
    println!("{}", "─".repeat(64).bright_black());
    println!(
        "  {} {} ({} rows × {} columns) | Runtime: {:.2?}",
        "File:".bright_black(),
        report.file_path.display().to_string().bright_white(),
        report.total_rows.to_string().cyan().bold(),
        report.total_columns.to_string().cyan().bold(),
        report.elapsed
    );
    println!();

    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(vec![
            header_cell("#"),
            header_cell("Column"),
            header_cell("Kind"),
            header_cell("Valid"),
            header_cell("Missing"),
            header_cell("Unique"),
            header_cell("Min / Top"),
            header_cell("Max / Avg Len"),
            header_cell("Mean / Median / StdDev"),
        ]);

    for col in &report.columns {
        match &col.kind {
            ColumnKindStats::Numeric {
                min,
                max,
                mean,
                median,
                std_dev,
            } => {
                table.add_row(vec![
                    Cell::new(col.index + 1)
                        .set_alignment(CellAlignment::Right)
                        .fg(Color::DarkGrey),
                    Cell::new(&col.name).add_attribute(Attribute::Bold),
                    Cell::new("Numeric").fg(Color::Cyan),
                    Cell::new(col.non_missing_count).set_alignment(CellAlignment::Right),
                    Cell::new(col.missing_count)
                        .set_alignment(CellAlignment::Right)
                        .fg(if col.missing_count == 0 {
                            Color::Green
                        } else {
                            Color::Yellow
                        }),
                    Cell::new(col.unique_count).set_alignment(CellAlignment::Right),
                    Cell::new(format!("{min:.2}")).set_alignment(CellAlignment::Right),
                    Cell::new(format!("{max:.2}")).set_alignment(CellAlignment::Right),
                    Cell::new(format!("{mean:.2} / {median:.2} / {std_dev:.2}")).fg(Color::White),
                ]);
            }
            ColumnKindStats::Text {
                top_value,
                top_count,
                avg_len,
            } => {
                table.add_row(vec![
                    Cell::new(col.index + 1)
                        .set_alignment(CellAlignment::Right)
                        .fg(Color::DarkGrey),
                    Cell::new(&col.name).add_attribute(Attribute::Bold),
                    Cell::new("Text").fg(Color::Magenta),
                    Cell::new(col.non_missing_count).set_alignment(CellAlignment::Right),
                    Cell::new(col.missing_count)
                        .set_alignment(CellAlignment::Right)
                        .fg(if col.missing_count == 0 {
                            Color::Green
                        } else {
                            Color::Yellow
                        }),
                    Cell::new(col.unique_count).set_alignment(CellAlignment::Right),
                    Cell::new(format!("{top_value} ({top_count})")),
                    Cell::new(format!("len {avg_len:.1}")).fg(Color::DarkGrey),
                    Cell::new("—").fg(Color::DarkGrey),
                ]);
            }
        }
    }

    println!("{table}");
    println!();
}

/// Renders a unified Dataset Health Score banner when running `--operation all`.
pub fn render_all_health_banner(
    missing: &MissingReport,
    duplicates: &DuplicateReport,
    types: &TypeReport,
    outliers: &OutlierReport,
) {
    let total_cells = missing.total_cells.max(1) as f64;
    let total_rows = missing.total_rows.max(1) as f64;

    let missing_penalty = (missing.total_missing as f64 / total_cells) * 40.0;
    let dup_penalty = (duplicates.total_extra_rows as f64 / total_rows) * 25.0;
    let type_penalty = (types.total_mismatches as f64 / total_cells) * 25.0;
    let outlier_penalty = (outliers.total_outliers as f64 / total_cells) * 10.0;

    let score = (100.0 - missing_penalty - dup_penalty - type_penalty - outlier_penalty).clamp(0.0, 100.0);
    let score_str = format!("{score:.1}%");
    let score_colored = if score >= 90.0 {
        score_str.bright_green().bold()
    } else if score >= 70.0 {
        score_str.bright_yellow().bold()
    } else {
        score_str.bright_red().bold()
    };

    println!();
    println!("{}", "═".repeat(64).bright_cyan());
    println!(
        "  {}  Dataset Health Score: {}",
        "★ TDA FULL AUDIT".bright_white().bold(),
        score_colored
    );
    println!(
        "  Missing: {} | Duplicate Extra Rows: {} | Type Mismatches: {} | Outliers: {}",
        missing.total_missing.to_string().red().bold(),
        duplicates.total_extra_rows.to_string().yellow().bold(),
        types.total_mismatches.to_string().magenta().bold(),
        outliers.total_outliers.to_string().cyan().bold()
    );
    println!("{}", "═".repeat(64).bright_cyan());
}

fn header_cell(label: &str) -> Cell {
    Cell::new(label)
        .fg(Color::Cyan)
        .add_attribute(Attribute::Bold)
}

fn build_column_row(col: &ColumnMissingStats) -> Vec<Cell> {
    let (status_label, color) = if col.missing_count == 0 {
        ("OK", Color::Green)
    } else if col.missing_pct < 20.0 {
        ("Partial", Color::Yellow)
    } else {
        ("High", Color::Red)
    };

    let sample_str = if col.sample_rows.is_empty() {
        "—".to_string()
    } else {
        let joined: Vec<String> = col.sample_rows.iter().map(ToString::to_string).collect();
        if col.missing_count > col.sample_rows.len() {
            format!("{} …", joined.join(", "))
        } else {
            joined.join(", ")
        }
    };

    vec![
        Cell::new(col.index + 1)
            .set_alignment(CellAlignment::Right)
            .fg(Color::DarkGrey),
        Cell::new(&col.name).add_attribute(Attribute::Bold),
        Cell::new(col.missing_count)
            .set_alignment(CellAlignment::Right)
            .fg(color),
        Cell::new(col.present_count)
            .set_alignment(CellAlignment::Right)
            .fg(Color::White),
        Cell::new(format!("{:.2}%", col.missing_pct))
            .set_alignment(CellAlignment::Right)
            .fg(color),
        Cell::new(status_label)
            .fg(color)
            .add_attribute(Attribute::Bold),
        Cell::new(sample_str).fg(if col.sample_rows.is_empty() {
            Color::DarkGrey
        } else {
            Color::White
        }),
    ]
}
