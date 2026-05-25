use crate::device::{Device, ProcessInfo};
use crate::inspector;
use anyhow::Result;
use comfy_table::{Cell, Color, ContentArrangement, Table, presets::UTF8_FULL};
use owo_colors::OwoColorize;
use serde_json::json;

pub fn print_device_table(rows: &[(Device, Vec<ProcessInfo>)]) {
    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(vec!["PORT", "DEVICE", "KIND", "STATUS", "PROCESS", "PID"]);

    for (device, processes) in rows {
        let busy = !processes.is_empty();
        let status = if busy {
            Cell::new("BUSY").fg(Color::Red)
        } else {
            Cell::new("FREE").fg(Color::Green)
        };
        let pid = if processes.is_empty() {
            "-".to_string()
        } else {
            processes
                .iter()
                .map(|process| process.pid.to_string())
                .collect::<Vec<_>>()
                .join(",")
        };

        table.add_row(vec![
            Cell::new(device.node.display()),
            Cell::new(device.display_name()),
            Cell::new(device.kind.to_string()),
            status,
            Cell::new(inspector::process_label(processes)),
            Cell::new(pid),
        ]);
    }

    println!("{table}");
}

pub fn print_info(device: &Device, processes: &[ProcessInfo]) {
    println!("{}", device.node.display().to_string().bold());
    println!("  device:      {}", device.display_name());
    println!("  kind:        {}", device.kind);
    println!("  status:      {}", inspector::busy_status(processes));
    println!("  vid:pid:     {}", vid_pid(device));
    println!(
        "  maker:       {}",
        optional(device.manufacturer.as_deref())
    );
    println!("  product:     {}", optional(device.product.as_deref()));
    println!("  driver:      {}", optional(device.driver.as_deref()));
    println!(
        "  sysfs:       {}",
        path_optional(device.sysfs_path.as_ref())
    );
    println!(
        "  usb path:    {}",
        path_optional(device.usb_bus_path.as_ref())
    );

    if processes.is_empty() {
        println!("  process:     -");
        return;
    }

    println!("  processes:");
    for process in processes {
        let runtime = process
            .runtime
            .map(humantime::format_duration)
            .map(|value| value.to_string())
            .unwrap_or_else(|| "-".into());
        println!(
            "    - pid={} exe={} runtime={} cmd={}",
            process.pid, process.executable, runtime, process.command
        );
    }
}

pub fn print_device_json(rows: &[(Device, Vec<ProcessInfo>)]) -> Result<()> {
    let value = rows
        .iter()
        .map(|(device, processes)| {
            json!({
                "port": device.node.display().to_string(),
                "device": device.display_name(),
                "kind": device.kind.to_string(),
                "status": inspector::busy_status(processes),
                "vendor_id": device.vendor_id,
                "product_id": device.product_id,
                "manufacturer": device.manufacturer,
                "product": device.product,
                "driver": device.driver,
                "sysfs_path": device.sysfs_path.as_ref().map(|path| path.display().to_string()),
                "usb_bus_path": device.usb_bus_path.as_ref().map(|path| path.display().to_string()),
                "processes": process_json(processes),
            })
        })
        .collect::<Vec<_>>();
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(())
}

pub fn print_info_json(device: &Device, processes: &[ProcessInfo]) -> Result<()> {
    let value = json!({
        "port": device.node.display().to_string(),
        "device": device.display_name(),
        "kind": device.kind.to_string(),
        "status": inspector::busy_status(processes),
        "vendor_id": device.vendor_id,
        "product_id": device.product_id,
        "manufacturer": device.manufacturer,
        "product": device.product,
        "driver": device.driver,
        "sysfs_path": device.sysfs_path.as_ref().map(|path| path.display().to_string()),
        "usb_bus_path": device.usb_bus_path.as_ref().map(|path| path.display().to_string()),
        "processes": process_json(processes),
    });
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(())
}

fn process_json(processes: &[ProcessInfo]) -> Vec<serde_json::Value> {
    processes
        .iter()
        .map(|process| {
            json!({
                "pid": process.pid,
                "executable": process.executable,
                "display": process.display,
                "command": process.command,
                "runtime_seconds": process.runtime.map(|runtime| runtime.as_secs()),
            })
        })
        .collect()
}

fn vid_pid(device: &Device) -> String {
    match (&device.vendor_id, &device.product_id) {
        (Some(vid), Some(pid)) => format!("{vid}:{pid}"),
        _ => "-".into(),
    }
}

fn optional(value: Option<&str>) -> String {
    value.unwrap_or("-").to_string()
}

fn path_optional(path: Option<&std::path::PathBuf>) -> String {
    path.map(|path| path.display().to_string())
        .unwrap_or_else(|| "-".into())
}
