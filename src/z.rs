//! Page zoom.
//!
//! Every size in the UI is written as `zp(..)` instead of `px(..)`: `zp`
//! multiplies the logical value by the current zoom percentage, so switching
//! 50 % … 200 % re-lays out the entire window exactly like browser zoom without
//! touching each widget. The factor is process-global because the render path
//! has no window-specific override.

use std::sync::atomic::{AtomicU32, Ordering};

use gpui_kit::*;

/// Zoom steps offered in Settings; the value is a percentage.
pub const ZOOM_STEPS: [u32; 7] = [50, 75, 100, 125, 150, 175, 200];

static ZOOM: AtomicU32 = AtomicU32::new(100);

pub fn zoom_percent() -> u32 {
    ZOOM.load(Ordering::Relaxed)
}

pub fn set_zoom_percent(percent: u32) {
    ZOOM.store(percent.clamp(50, 200), Ordering::Relaxed);
}

/// A logical pixel length scaled by the current zoom.
pub fn zp(value: f32) -> Pixels {
    px(value * zoom_percent() as f32 / 100.0)
}
