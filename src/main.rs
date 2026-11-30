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
use crate::engine::outliers::analyze_outliers;
use crate::engine::stats::analyze_stats;
use crate::engine::types::analyze_types;
use crate::output::markdown::{
    write_all_markdown_report, write_duplicates_markdown_report, write_missing_markdown_report,
    write_outliers_markdown_report, write_stats_markdown_report, write_types_markdown_report,
};
use crate::output::table::{
    render_all_health_banner, render_duplicate_report, render_missing_report,
    render_outlier_report, render_stats_report, render_type_report,
};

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
                Operation::Types => {
                    let report = analyze_types(&dataset, args.path, true);
                    render_type_report(&report);

                    if args.report {
                        let out_path =
                            write_types_markdown_report(&report, args.report_path.as_deref())?;
                        print_saved_report(&out_path);
                    }
                }
                Operation::Outliers => {
                    let report = analyze_outliers(&dataset, args.path, true);
                    render_outlier_report(&report);

                    if args.report {
                        let out_path =
                            write_outliers_markdown_report(&report, args.report_path.as_deref())?;
                        print_saved_report(&out_path);
                    }
                }
                Operation::Stats => {
                    let report = analyze_stats(&dataset, args.path, true);
                    render_stats_report(&report);

                    if args.report {
                        let out_path =
                            write_stats_markdown_report(&report, args.report_path.as_deref())?;
                        print_saved_report(&out_path);
                    }
                }
                Operation::All => {
                    let missing = analyze_missing(&dataset, args.path.clone(), true);
                    let duplicates =
                        analyze_duplicates(&dataset, args.path.clone(), args.key.as_deref(), true)?;
                    let types = analyze_types(&dataset, args.path.clone(), true);
                    let outliers = analyze_outliers(&dataset, args.path.clone(), true);
                    let stats = analyze_stats(&dataset, args.path, true);

                    render_all_health_banner(&missing, &duplicates, &types, &outliers);
                    render_missing_report(&missing);
                    render_duplicate_report(&duplicates);
                    render_type_report(&types);
                    render_outlier_report(&outliers);
                    render_stats_report(&stats);

                    if args.report {
                        let out_path = write_all_markdown_report(
                            &missing,
                            &duplicates,
                            &types,
                            &outliers,
                            &stats,
                            args.report_path.as_deref(),
                        )?;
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
