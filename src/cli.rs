use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "ebusy")]
#[command(about = "Because life is too short for \"EBUSY: resource busy or locked\".")]
#[command(version)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Scan known peripherals and show which ones are busy.
    List {
        /// Include devices that are not high-priority development peripherals.
        #[arg(long)]
        all: bool,
        /// Emit machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Show detailed physical and process context for a device.
    Info {
        /// Device path or short name, for example /dev/ttyACM0 or ttyACM0.
        device: String,
        /// Emit machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Gracefully terminate processes holding a device, then force kill on timeout.
    Free {
        /// Device path or short name, for example /dev/ttyUSB0 or ttyUSB0.
        device: String,
        /// Seconds to wait after SIGTERM before SIGKILL.
        #[arg(long, default_value_t = 2)]
        timeout: u64,
        /// Only print what would be killed.
        #[arg(long)]
        dry_run: bool,
    },
    /// Alias for free.
    Kill {
        /// Device path or short name.
        device: String,
        /// Seconds to wait after SIGTERM before SIGKILL.
        #[arg(long, default_value_t = 2)]
        timeout: u64,
        /// Only print what would be killed.
        #[arg(long)]
        dry_run: bool,
    },
    /// Alias for free.
    Release {
        /// Device path or short name.
        device: String,
        /// Seconds to wait after SIGTERM before SIGKILL.
        #[arg(long, default_value_t = 2)]
        timeout: u64,
        /// Only print what would be killed.
        #[arg(long)]
        dry_run: bool,
    },
    /// Ask the OS to re-enumerate the USB device behind this node.
    Reset {
        /// Device path or short name.
        device: String,
    },
    /// Watch device add/remove and busy/free changes.
    Watch {
        /// Polling interval, for example 500ms, 1s, 2s.
        #[arg(long, default_value = "1s")]
        interval: humantime::Duration,
    },
}
