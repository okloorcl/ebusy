use std::fmt;
use std::path::PathBuf;

#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[allow(dead_code)]
pub enum DeviceKind {
    Serial,
    Video,
    Usb,
}

impl fmt::Display for DeviceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Serial => write!(f, "serial"),
            Self::Video => write!(f, "video"),
            Self::Usb => write!(f, "usb"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Device {
    pub node: PathBuf,
    pub kind: DeviceKind,
    pub name: String,
    pub vendor_id: Option<String>,
    pub product_id: Option<String>,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub driver: Option<String>,
    pub sysfs_path: Option<PathBuf>,
    pub usb_bus_path: Option<PathBuf>,
}

impl Device {
    pub fn display_name(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.clone();
        }

        match (&self.manufacturer, &self.product) {
            (Some(manufacturer), Some(product)) if !product.contains(manufacturer) => {
                format!("{manufacturer} {product}")
            }
            (_, Some(product)) => product.clone(),
            (Some(manufacturer), _) => manufacturer.clone(),
            _ => self.kind.to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: i32,
    pub executable: String,
    pub command: String,
    pub display: String,
    pub runtime: Option<std::time::Duration>,
}
