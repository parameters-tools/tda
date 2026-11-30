mod cli;
mod engine;
mod output;
mod progress;

use anyhow::Result;
use clap::Parser;
use colored::Colorize;

use crate::cli::{Cli, Commands, Operation};
use crate::engine::Dataset;
use crate::engine::duplicates::analyze_duplicates;
use crate::engine::missing::analyze_missing;
use crate::output::markdown::{write_duplicates_markdown_report, write_missing_markdown_report};
use crate::output::table::{render_duplicate_report, render_missing_report};

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Check(args) => {
            let dataset = Dataset::from_csv(&args.path, args.no_header, args.delimiter)?;

            match args.operation {
                Operation::Missing => {
                    let report = analyze_missing(&dataset, args.path, true);
                    render_missing_report(&report);

                    if args.report {
                        let out_path =
                            write_missing_markdown_report(&report, args.report_path.as_deref())?;
                        print_saved_report(&out_path);
                    }
                }
                Operation::Duplicates => {
                    let report =
                        analyze_duplicates(&dataset, args.path, args.key.as_deref(), true)?;
                    render_duplicate_report(&report);

                    if args.report {
                        let out_path =
                            write_duplicates_markdown_report(&report, args.report_path.as_deref())?;
                        print_saved_report(&out_path);
                    }
                }
            }
        }
    }

    Ok(())
}

fn print_saved_report(path: &std::path::Path) {
    println!(
        "  {} Markdown report saved to {}",
        "✔".bright_green().bold(),
        path.display().to_string().bright_cyan().underline()
    );
    println!();
}
