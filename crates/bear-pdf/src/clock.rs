//! The computer's own time, as stamps show it and as PDF files write it.

use chrono::{DateTime, Local};

/// `2026-12-31 14:05 UTC-05:00`.
pub fn shown(at: DateTime<Local>) -> String {
    at.format("%Y-%m-%d %H:%M UTC%:z").to_string()
}

/// `D:20261231140500-05'00'`.
pub fn pdf(at: DateTime<Local>) -> String {
    let zone = at.format("%:z").to_string().replace(':', "'");
    format!("D:{}{zone}'", at.format("%Y%m%d%H%M%S"))
}

pub fn day(at: DateTime<Local>) -> String {
    at.format("%Y-%m-%d").to_string()
}

pub fn now() -> DateTime<Local> {
    Local::now()
}
