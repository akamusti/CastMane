//! Camera device discovery/resolution and PiP geometry (port of
//! `src/castmane/camera.py` and the geometry helpers of
//! `src/castmane/preview.py`).
//!
//! Placement is normalised: position is the fraction of the free
//! space (0 = flush left/top, 1 = flush right/bottom), scale is the
//! camera width as a fraction of the frame width — so preview and
//! recorded file agree at any resolution.

pub const CAMERA_SCALE_MIN: f64 = 0.10;
pub const CAMERA_SCALE_MAX: f64 = 0.45;
pub const CAMERA_SCALE_DEFAULT: f64 = 0.22;
pub const CAMERA_POS_DEFAULT_X: f64 = 0.72;
pub const CAMERA_POS_DEFAULT_Y: f64 = 0.66;
pub const CAMERA_AUTO_ALIASES: [&str; 4] = ["", "auto", "default", "cam"];

pub fn clamp_camera_position(value: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

pub fn clamp_camera_scale(value: f64) -> f64 {
    if value.is_nan() {
        CAMERA_SCALE_DEFAULT
    } else {
        value.clamp(CAMERA_SCALE_MIN, CAMERA_SCALE_MAX)
    }
}

/// Python `round()` (banker's rounding) for the overlay pixel math.
fn py_round(v: f64) -> f64 {
    let floored = v.floor();
    let diff = v - floored;
    if diff < 0.5 {
        floored
    } else if diff > 0.5 {
        floored + 1.0
    } else if floored % 2.0 == 0.0 {
        floored
    } else {
        floored + 1.0
    }
}

fn is_video_path(text: &str) -> bool {
    text.starts_with("/dev/video")
        && text.len() > "/dev/video".len()
        && text["/dev/video".len()..]
            .chars()
            .all(|c| c.is_ascii_digit())
}

/// Clamp to "auto" or a `/dev/videoN` path. Never fails.
pub fn normalize_camera_device(value: &str) -> String {
    let text = value.trim();
    if text.is_empty() || CAMERA_AUTO_ALIASES.contains(&text.to_lowercase().as_str()) {
        return "auto".into();
    }
    if is_video_path(text) {
        text.to_string()
    } else {
        "auto".into()
    }
}

/// Sorted `/dev/video*` nodes present on this machine.
pub fn list_devices() -> Vec<String> {
    let Ok(entries) = std::fs::read_dir("/dev") else {
        return Vec::new();
    };
    let mut found: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("video")
                && name["video".len()..].chars().all(|c| c.is_ascii_digit())
                && name.len() > "video".len()
            {
                Some(format!("/dev/{name}"))
            } else {
                None
            }
        })
        .collect();
    found.sort();
    found
}

/// Map "auto" to the first `/dev/video*` node, "" when none exists.
pub fn resolve_camera_device(value: &str) -> String {
    let text = value.trim();
    if text.is_empty() || CAMERA_AUTO_ALIASES.contains(&text.to_lowercase().as_str()) {
        return list_devices().first().cloned().unwrap_or_default();
    }
    if is_video_path(text) {
        text.to_string()
    } else {
        String::new()
    }
}

/// Pixel `(x, y, w, h)` of the camera PiP for a known frame size,
/// clamped inside the frame and rounded to even numbers for the
/// yuv420 encoders (the portal compositor needs absolute pixels).
#[allow(clippy::too_many_arguments)]
pub fn camera_overlay_rect(
    pos_x: f64,
    pos_y: f64,
    scale: f64,
    frame_w: i64,
    frame_h: i64,
    cam_aspect: f64,
) -> (i64, i64, i64, i64) {
    let (width, height) = if frame_w <= 0 || frame_h <= 0 {
        (1920, 1080)
    } else {
        (frame_w.max(2), frame_h.max(2))
    };
    let aspect = if cam_aspect > 0.0 && cam_aspect.is_finite() {
        cam_aspect
    } else {
        4.0 / 3.0
    };
    let px_w = py_round(width as f64 * clamp_camera_scale(scale)) as i64;
    let px_h = py_round(px_w as f64 / aspect) as i64;
    let mut cam_w = px_w.max(2).min(width);
    let mut cam_h = px_h.max(2).min(height);
    cam_w -= cam_w % 2;
    cam_h -= cam_h % 2;
    let slack_x = (width - cam_w).max(0);
    let slack_y = (height - cam_h).max(0);
    let mut x = py_round(slack_x as f64 * clamp_camera_position(pos_x)) as i64;
    let mut y = py_round(slack_y as f64 * clamp_camera_position(pos_y)) as i64;
    x -= x % 2;
    y -= y % 2;
    (x, y, cam_w, cam_h)
}

/// Largest `aspect` (w/h) rectangle centred in a `w`×`h` box,
/// returned as (x, y, width, height).
pub fn fit_aspect(w: f64, h: f64, aspect: f64) -> (f64, f64, f64, f64) {
    if w <= 0.0 || h <= 0.0 {
        return (0.0, 0.0, w.max(0.0), h.max(0.0));
    }
    let aspect = if aspect <= 0.0 { 16.0 / 9.0 } else { aspect };
    let mut width = w;
    let mut height = width / aspect;
    if height > h {
        height = h;
        width = height * aspect;
    }
    ((w - width) / 2.0, (h - height) / 2.0, width, height)
}

/// Camera rectangle inside a `content_w`×`content_h` stage for
/// normalised position/scale, returned as (x, y, width, height).
pub fn camera_rect_for(
    content_w: f64,
    content_h: f64,
    pos_x: f64,
    pos_y: f64,
    scale: f64,
    aspect: f64,
) -> (f64, f64, f64, f64) {
    if content_w <= 0.0 || content_h <= 0.0 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let aspect = if aspect <= 0.0 { 4.0 / 3.0 } else { aspect };
    let mut width = content_w * clamp_camera_scale(scale);
    let mut height = width / aspect;
    let max_height = content_h * 0.92;
    if height > max_height {
        height = max_height;
        width = height * aspect;
    }
    let slack_x = (content_w - width).max(0.0);
    let slack_y = (content_h - height).max(0.0);
    (
        slack_x * clamp_camera_position(pos_x),
        slack_y * clamp_camera_position(pos_y),
        width,
        height,
    )
}

/// Inverse of `camera_rect_for`: rect -> normalised position.
pub fn position_from_rect(
    content_w: f64,
    content_h: f64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> (f64, f64) {
    let slack_x = (content_w - w).max(0.0);
    let slack_y = (content_h - h).max(0.0);
    let px = if slack_x > 0.0 { x / slack_x } else { 0.0 };
    let py = if slack_y > 0.0 { y / slack_y } else { 0.0 };
    (clamp_camera_position(px), clamp_camera_position(py))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_rect_matches_python() {
        // Ties-to-even rounding matters: 422/(4:3) = 316.5 -> 316.
        assert_eq!(
            camera_overlay_rect(0.72, 0.66, 0.22, 1920, 1080, 0.0),
            (1078, 504, 422, 316)
        );
        assert_eq!(
            camera_overlay_rect(0.0, 0.0, 0.45, 1920, 1080, 16.0 / 9.0),
            (0, 0, 864, 486)
        );
        // extreme scale/aspect never overflows the frame, stays even
        let (x, y, w, h) = camera_overlay_rect(1.0, 1.0, 0.45, 320, 240, 0.05);
        assert!(x + w <= 320 && y + h <= 240 && w % 2 == 0 && h % 2 == 0);
    }

    #[test]
    fn device_normalize_and_resolve_shape() {
        assert_eq!(normalize_camera_device(" AUTO "), "auto");
        assert_eq!(normalize_camera_device("/dev/video2"), "/dev/video2");
        assert_eq!(normalize_camera_device("bogus"), "auto");
        assert_eq!(normalize_camera_device(""), "auto");
        // resolve never invents a device that is not there
        let resolved = resolve_camera_device("auto");
        assert!(resolved.is_empty() || list_devices().contains(&resolved));
        assert_eq!(resolve_camera_device("/dev/video9"), "/dev/video9");
        assert_eq!(resolve_camera_device("bogus"), "");
    }

    #[test]
    fn preview_rect_roundtrip() {
        let (x, y, w, h) = camera_rect_for(800.0, 450.0, 0.72, 0.66, 0.22, 4.0 / 3.0);
        let (px, py) = position_from_rect(800.0, 450.0, x, y, w, h);
        assert!((px - 0.72).abs() < 1e-9 && (py - 0.66).abs() < 1e-9);
        let (fx, fy, fw, fh) = fit_aspect(800.0, 600.0, 16.0 / 9.0);
        assert!((fw / fh - 16.0 / 9.0).abs() < 1e-9);
        assert!((fx - 0.0).abs() < 1e-9 && fy > 0.0);
    }
}
