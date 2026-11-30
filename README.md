# TDA — Tabular Data Analyzer

A fast, colorful, parallel CLI engine written in **Rust** for inspecting CSV datasets. Built with [`clap`](https://crates.io/crates/clap), [`rayon`](https://crates.io/crates/rayon), [`indicatif`](https://crates.io/crates/indicatif), and [`comfy-table`](https://crates.io/crates/comfy-table).

## Features

- **Parallel Processing (`rayon`)**: Scans rows across all available CPU cores with chunked reduction.
- **Missing Value Detection (`--operation missing`)**:
  - Detects empty/whitespace cells and standard null tokens (`NA`, `N/A`, `null`, `None`, `NaN`, `nil`, case-insensitive).
  - Displays a color-coded column summary table (`OK`, `Partial`, `High`) and an **Affected Rows Preview** with missing cells highlighted in red.
- **Duplicate ID Detection (`--operation duplicates`)**:
  - Checks for duplicate rows sharing the same ID/key column (`--key <COLUMN>`, auto-detecting `id` or falling back to the first column).
  - Shows duplicate ID groups, occurrence counts, extra copies, row numbers, and a **Duplicate Rows Preview** with duplicate IDs highlighted in red.
- **Type Inference & Mismatch Detection (`--operation types`)**:
  - Infers each column's dominant type (`int`, `float`, `bool`, `date`, `string`) and flags mismatched cells in red.
- **Outlier Detection (`--operation outliers`)**:
  - Detects extreme numeric values using IQR (`1.5×`) with Z-score (`3σ`) fallback, highlighting offending rows in red.
- **Column Statistics (`--operation stats`)**:
  - Computes per-column `min`, `max`, `mean`, `median`, `std_dev`, unique counts, and top frequent text values.
- **Full Audit (`--operation all`)**:
  - Runs `missing`, `duplicates`, `types`, `outliers`, and `stats` in one pass with a unified **Dataset Health Score**.
- **Spinning Progress Indicators (`indicatif`)**: Braille spinner during CSV loading and a spinner + progress bar during parallel analysis.
- **Markdown Report Export (`--report true`)**: Generates structured `.md` reports containing summary metrics, column/group tables, and full row-level details.

## Installation

### From source

```bash
git clone https://github.com/parameters-tools/tda.git
cd tda
cargo install --path .
```

Or build without installing:

```bash
cargo build --release
./target/release/tda --help
```

## Usage

### Check for missing values

```bash
tda check --path examples/sample.csv --operation missing
```

Generate a Markdown report (`sample_missing_report.md`):

```bash
tda check --path examples/sample.csv --operation missing --report true
```

### Check for duplicate IDs

```bash
# Auto-detects the 'id' column (or uses the first column)
tda check --path examples/duplicates_sample.csv --operation duplicates

# Specify a custom key column and export a Markdown report
tda check --path examples/dummy_mixed.csv --operation duplicates --key email --report true
```

### Options

| Flag | Short | Description |
| --- | --- | --- |
| `--path <FILE>` | `-p` | Path to the CSV file to analyze |
| `--operation <OP>` | `-o` | Operation to run: `missing`, `duplicates`, `types`, `outliers`, `stats`, or `all` |
| `--key <COLUMN>` | `-k` | Key/ID column for `duplicates` (defaults to `id` or column 1) |
| `--report [BOOL]` | | Generate a Markdown (`.md`) report (`--report` or `--report true`) |
| `--report-path <FILE>` | | Custom output path for the Markdown report |
| `--delimiter <CHAR>` | `-d` | Field delimiter character (default: `,`) |
| `--no-header` | | Treat the first row as data instead of column headers |

## Sample Datasets

Sample CSV files are included in `examples/`:
- `examples/sample.csv` — dataset with missing values across multiple columns
- `examples/duplicates_sample.csv` — dataset with duplicate IDs
- `examples/dummy_mixed.csv` — dataset containing both missing values and duplicate IDs

## Development

```bash
cargo test
```
