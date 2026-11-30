use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

/// Tabular Data Analyzer (TDA) — fast parallel CLI engine for inspecting tabular datasets.
#[derive(Debug, Parser)]
#[command(
    name = "tda",
    version,
    about = "Tabular Data Analyzer (TDA) — fast parallel CSV inspection engine",
    long_about = "TDA analyzes CSV datasets in parallel using Rayon and presents colorful, structured terminal reports."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Run a data-quality or structural check on a tabular file
    Check(CheckArgs),
}

#[derive(Debug, Args)]
pub struct CheckArgs {
    /// Path to the CSV file to analyze
    #[arg(short, long, value_name = "FILE")]
    pub path: PathBuf,

    /// Analysis operation to perform
    #[arg(short, long, value_enum)]
    pub operation: Operation,

    /// Treat the first row as data instead of column headers
    #[arg(long, default_value_t = false)]
    pub no_header: bool,

    /// Field delimiter character
    #[arg(short, long, default_value_t = ',')]
    pub delimiter: char,

    /// Generate a Markdown (.md) report file detailing missing values
    #[arg(
        long,
        default_value_t = false,
        num_args = 0..=1,
        default_missing_value = "true",
        value_name = "BOOL"
    )]
    pub report: bool,

    /// Custom output path for the Markdown report (defaults to <filename>_<operation>_report.md)
    #[arg(long, value_name = "FILE")]
    pub report_path: Option<PathBuf>,

    /// Column name to use as the ID/key for duplicate checks (defaults to 'id' or first column)
    #[arg(short, long, value_name = "COLUMN")]
    pub key: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Operation {
    /// Detect missing/null/empty values per column and display a summary table
    Missing,
    /// Detect duplicate rows sharing the same ID/key column
    Duplicates,
    /// Infer column data types and flag type mismatches
    Types,
    /// Detect numeric outliers using IQR / Z-score
    Outliers,
    /// Compute per-column summary statistics (min, max, mean, median, std dev, unique)
    Stats,
    /// Run all checks (missing, duplicates, types, outliers, stats) with a health score
    All,
}
