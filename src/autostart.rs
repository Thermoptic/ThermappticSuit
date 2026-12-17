//! Per-user "run at Windows startup" via HKCU\...\Run (no admin needed).

use std::path::Path;
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn value_name(app: &str) -> String {
    format!("ThermappticSuit.{app}")
}

pub fn is_on(app: &str) -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN, KEY_READ)
        .and_then(|k| k.get_value::<String, _>(value_name(app)))
        .is_ok()
}

/// `Some(exe)` turns autostart on for the app, `None` turns it off.
pub fn set(app: &str, exe: Option<&Path>) -> Result<(), String> {
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN, KEY_SET_VALUE)
        .map_err(|e| e.to_string())?;
    match exe {
        Some(p) => key
            .set_value(value_name(app), &format!("\"{}\"", p.display()))
            .map_err(|e| e.to_string()),
        None => match key.delete_value(value_name(app)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        },
    }
}
