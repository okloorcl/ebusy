use std::collections::HashMap;

pub fn translate_usb(
    vendor_id: Option<&str>,
    product_id: Option<&str>,
    manufacturer: Option<&str>,
    product: Option<&str>,
) -> String {
    let vid = vendor_id.map(normalize_hex);
    let pid = product_id.map(normalize_hex);

    if let (Some(vid), Some(pid)) = (vid.as_deref(), pid.as_deref()) {
        if let Some(name) = known_usb_names().get(&(vid.to_string(), pid.to_string())) {
            return name.to_string();
        }
    }

    match (manufacturer, product) {
        (Some(m), Some(p)) if !m.trim().is_empty() && !p.trim().is_empty() && !p.contains(m) => {
            format!("{m} {p}")
        }
        (_, Some(p)) if !p.trim().is_empty() => p.to_string(),
        (Some(m), _) if !m.trim().is_empty() => m.to_string(),
        _ => "Unknown USB Device".to_string(),
    }
}

fn normalize_hex(value: &str) -> String {
    value.trim().trim_start_matches("0x").to_ascii_lowercase()
}

fn known_usb_names() -> HashMap<(String, String), &'static str> {
    HashMap::from([
        (("2341".into(), "0043".into()), "Arduino Uno R3"),
        (("2341".into(), "8054".into()), "Arduino Micro"),
        (("2e8a".into(), "0005".into()), "Raspberry Pi Pico"),
        (("2e8a".into(), "000a".into()), "Raspberry Pi Pico W"),
        (("2886".into(), "802f".into()), "Seeed Studio XIAO RP2040"),
        (("1a86".into(), "7523".into()), "CH340 Serial Converter"),
        (("10c4".into(), "ea60".into()), "CP210x UART Bridge"),
        (("0403".into(), "6001".into()), "FT232 USB UART"),
        (("046d".into(), "082d".into()), "Logitech C920 Webcam"),
        (("046d".into(), "0892".into()), "Logitech C920 Webcam"),
        (("046d".into(), "085c".into()), "Logitech C922 Webcam"),
        (
            ("8086".into(), "0b3a".into()),
            "Intel RealSense Depth Camera",
        ),
    ])
}
