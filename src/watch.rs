use crate::device::Device;
use crate::{inspector, resolver};
use anyhow::Result;
use owo_colors::OwoColorize;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Eq, PartialEq)]
struct Snapshot {
    name: String,
    busy: bool,
    process: String,
}

pub fn run(interval: Duration) -> Result<()> {
    let running = Arc::new(AtomicBool::new(true));
    let signal = running.clone();
    ctrlc::set_handler(move || {
        signal.store(false, Ordering::SeqCst);
    })?;

    let mut previous = snapshot()?;
    println!("{}", "watching devices; press Ctrl-C to stop".dimmed());
    for (node, item) in &previous {
        let status = if item.busy {
            "BUSY".red().to_string()
        } else {
            "FREE".green().to_string()
        };
        println!("{} {} {} {}", "+".green(), node, item.name, status);
    }

    while running.load(Ordering::SeqCst) {
        thread::sleep(interval);
        let current = snapshot()?;
        report_changes(&previous, &current);
        previous = current;
    }

    Ok(())
}

fn snapshot() -> Result<BTreeMap<String, Snapshot>> {
    let mut map = BTreeMap::new();
    for device in resolver::list_devices(false)? {
        let processes = inspector::inspect_path(&device.node)?;
        map.insert(
            device.node.display().to_string(),
            snapshot_item(&device, &processes),
        );
    }
    Ok(map)
}

fn snapshot_item(device: &Device, processes: &[crate::device::ProcessInfo]) -> Snapshot {
    Snapshot {
        name: device.display_name(),
        busy: !processes.is_empty(),
        process: inspector::process_label(processes),
    }
}

fn report_changes(previous: &BTreeMap<String, Snapshot>, current: &BTreeMap<String, Snapshot>) {
    for (node, item) in current {
        match previous.get(node) {
            None => println!("{} {} {}", "+".green(), node, item.name),
            Some(old) if old.busy != item.busy || old.process != item.process => {
                let status = if item.busy {
                    "BUSY".red().to_string()
                } else {
                    "FREE".green().to_string()
                };
                println!("{} {} {} {}", "*".yellow(), node, status, item.process);
            }
            _ => {}
        }
    }

    for (node, item) in previous {
        if !current.contains_key(node) {
            let suffix = if item.busy {
                format!(" interrupted {}", item.process)
                    .yellow()
                    .to_string()
            } else {
                String::new()
            };
            println!("{} {} {}{}", "-".red(), node, item.name, suffix);
        }
    }
}
