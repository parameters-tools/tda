pub mod duplicates;
pub mod missing;
pub mod outliers;
pub mod stats;
pub mod types;

use std::path::Path;

use anyhow::{Context, Result, bail};
use csv::{ReaderBuilder, StringRecord};

use crate::progress::create_spinner;

/// Loaded tabular dataset ready for parallel analysis.
#[derive(Debug, Clone)]
pub struct Dataset {
    pub headers: Vec<String>,
    pub records: Vec<StringRecord>,
}

impl Dataset {
    /// Reads a CSV file from disk into memory, displaying a spinner while parsing.
    pub fn from_csv(path: &Path, no_header: bool, delimiter: char) -> Result<Self> {
        if !path.exists() {
            bail!("File not found: {}", path.display());
        }

        let delim_byte = u8::try_from(delimiter)
            .with_context(|| format!("Delimiter '{delimiter}' must be a single ASCII byte"))?;

        let spinner = create_spinner(&format!("Loading CSV from {}...", path.display()));

        let mut reader = ReaderBuilder::new()
            .has_headers(!no_header)
            .delimiter(delim_byte)
            .flexible(true)
            .from_path(path)
            .with_context(|| format!("Failed to open CSV file: {}", path.display()))?;

        let mut records = Vec::new();
        for result in reader.records() {
            let record = result.with_context(|| {
                format!("Failed to parse CSV record in {}", path.display())
            })?;
            records.push(record);
        }

        let headers: Vec<String> = if no_header {
            let col_count = records.first().map_or(0, StringRecord::len);
            (0..col_count).map(|i| format!("col_{}", i + 1)).collect()
        } else {
            let hdr = reader
                .headers()
                .with_context(|| format!("Failed to read CSV headers from {}", path.display()))?;
            hdr.iter().map(ToString::to_string).collect()
        };

        spinner.finish_with_message(format!(
            "Loaded {} rows × {} columns",
            records.len(),
            headers.len()
        ));

        Ok(Self { headers, records })
    }
}
