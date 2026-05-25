mod action;
mod cli;
mod device;
mod inspector;
mod output;
mod platform;
mod resolver;
mod translator;
mod watch;

use anyhow::{Result, anyhow};
use clap::Parser;
use cli::{Cli, Command};
use owo_colors::OwoColorize;
use std::time::Duration;

fn main() {
    if let Err(error) = run() {
        eprintln!("{} {error:#}", "[ERR]".red());
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::List { all, json } => list(all, json),
        Command::Info { device, json } => info(&device, json),
        Command::Free {
            device,
            timeout,
            dry_run,
        }
        | Command::Kill {
            device,
            timeout,
            dry_run,
        }
        | Command::Release {
            device,
            timeout,
            dry_run,
        } => free(&device, timeout, dry_run),
        Command::Reset { device } => reset(&device),
        Command::Watch { interval } => watch::run(interval.into()),
    }
}

fn list(all: bool, json: bool) -> Result<()> {
    let rows = resolver::list_devices(all)?
        .into_iter()
        .map(|device| {
            let processes = inspector::inspect_path(&device.node)?;
            Ok((device, processes))
        })
        .collect::<Result<Vec<_>>>()?;

    if json {
        output::print_device_json(&rows)?;
    } else {
        output::print_device_table(&rows);
    }
    Ok(())
}

fn info(input: &str, json: bool) -> Result<()> {
    let device = resolver::find_device(input)?.ok_or_else(|| {
        anyhow!(
            "device not found: {}",
            resolver::normalize_device_path(input).display()
        )
    })?;
    let processes = inspector::inspect_path(&device.node)?;
    if json {
        output::print_info_json(&device, &processes)?;
    } else {
        output::print_info(&device, &processes);
    }
    Ok(())
}

fn free(input: &str, timeout_secs: u64, dry_run: bool) -> Result<()> {
    let device = resolver::find_device(input)?.ok_or_else(|| {
        anyhow!(
            "device not found: {}",
            resolver::normalize_device_path(input).display()
        )
    })?;
    let processes = action::free_device(&device, Duration::from_secs(timeout_secs), dry_run)?;

    if dry_run {
        if processes.is_empty() {
            println!(
                "{} {} is already free.",
                "[OK]".green(),
                device.node.display()
            );
        } else {
            for process in processes {
                println!(
                    "{} would terminate pid={} {}",
                    "[DRY]".yellow(),
                    process.pid,
                    process.display
                );
            }
        }
        return Ok(());
    }

    println!("{} {} is now free.", "[OK]".green(), device.node.display());
    Ok(())
}

fn reset(input: &str) -> Result<()> {
    let device = resolver::find_device(input)?.ok_or_else(|| {
        anyhow!(
            "device not found: {}",
            resolver::normalize_device_path(input).display()
        )
    })?;
    resolver::reset_usb(&device)?;
    println!(
        "{} {} has been reset.",
        "[OK]".green(),
        device.node.display()
    );
    Ok(())
}
