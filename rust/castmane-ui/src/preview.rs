//! Studio preview geometry + live camera preview subprocess.
//!
//! The screen preview itself is a `GtkVideo` playing the growing
//! recording file (the same trick the Python UI uses with
//! QMediaPlayer), and the camera preview is a persistent
//! `gst-launch` subprocess (v4l2src → jpegenc → multifilesink)
//! whose newest frame the UI polls — no GStreamer library link, no
//! shell. Geometry math mirrors `src/castmane/preview.py`.

use castmane_core::camera::{
    self, CAMERA_POS_DEFAULT_X, CAMERA_POS_DEFAULT_Y, CAMERA_SCALE_DEFAULT,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Copy)]
pub struct PreviewState {
    pub pos_x: f64,
    pub pos_y: f64,
    pub scale: f64,
    pub aspect: f64,
}

impl PreviewState {
    pub fn from_settings(settings: &serde_json::Value) -> Self {
        let num = |k: &str, fb: f64| settings[k].as_f64().unwrap_or(fb);
        Self {
            pos_x: camera::clamp_camera_position(num("camera_pos_x", CAMERA_POS_DEFAULT_X)),
            pos_y: camera::clamp_camera_position(num("camera_pos_y", CAMERA_POS_DEFAULT_Y)),
            scale: camera::clamp_camera_scale(num("camera_scale", CAMERA_SCALE_DEFAULT)),
            aspect: {
                let a = num("camera_aspect", 0.0);
                if (0.2..=5.0).contains(&a) {
                    a
                } else {
                    4.0 / 3.0
                }
            },
        }
    }

    pub fn reset(&mut self) {
        self.pos_x = CAMERA_POS_DEFAULT_X;
        self.pos_y = CAMERA_POS_DEFAULT_Y;
        self.scale = CAMERA_SCALE_DEFAULT;
    }
}

/// Camera rect (x, y, w, h) in pixels for a stage of the given size.
pub fn rect_for(state: &PreviewState, content_w: f64, content_h: f64) -> (f64, f64, f64, f64) {
    camera::camera_rect_for(
        content_w,
        content_h,
        state.pos_x,
        state.pos_y,
        state.scale,
        state.aspect,
    )
}

/// Wheel zoom around the current centre (Python wheel behaviour).
pub fn zoom_around_center(state: &mut PreviewState, content_w: f64, content_h: f64, steps: f64) {
    let (x, y, w, h) = rect_for(state, content_w, content_h);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    state.scale = camera::clamp_camera_scale(state.scale + steps * 0.02);
    let (_, _, nw, nh) = rect_for(state, content_w, content_h);
    let (px, py) =
        camera::position_from_rect(content_w, content_h, cx - nw / 2.0, cy - nh / 2.0, nw, nh);
    state.pos_x = px;
    state.pos_y = py;
}

/// Persist PiP geometry to the shared settings file.
pub fn persist(state: &PreviewState) -> bool {
    let Some(path) = castmane_core::config::AppConfig::settings_path() else {
        return false;
    };
    let fields = serde_json::json!({
        "camera_pos_x": camera::clamp_camera_position(state.pos_x),
        "camera_pos_y": camera::clamp_camera_position(state.pos_y),
        "camera_scale": camera::clamp_camera_scale(state.scale),
    })
    .as_object()
    .cloned()
    .unwrap_or_default();
    castmane_core::config::AppConfig::update(&path, fields)
}

/// Width/height from a JPEG's SOF marker (for the learned aspect).
pub fn jpeg_size(data: &[u8]) -> Option<(u32, u32)> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return None;
    }
    let mut i = 2usize;
    while i + 4 <= data.len() {
        if data[i] != 0xFF {
            return None;
        }
        let marker = data[i + 1];
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        if len < 2 || i + 2 + len > data.len() + 2 {
            return None;
        }
        // SOF0 (C0), SOF1 (C1), SOF2 (C2): precision, height, width.
        if [0xC0, 0xC1, 0xC2].contains(&marker) && len >= 7 && i + 9 <= data.len() {
            let h = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
            let w = u16::from_be_bytes([data[i + 7], data[i + 8]]) as u32;
            return Some((w, h));
        }
        if marker == 0xD9 {
            return None;
        }
        i += 2 + len;
    }
    None
}

/// Persistent `gst-launch` camera preview writing numbered JPEGs.
pub struct CameraPreview {
    stop: Arc<AtomicBool>,
    dir: PathBuf,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl CameraPreview {
    pub fn start(device: &str) -> Option<Self> {
        let dir = std::env::temp_dir().join(format!(
            "castmane-camera-preview-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).ok()?;
        let pattern = dir.join("frame_%05d.jpg");
        let mut command = std::process::Command::new("gst-launch-1.0");
        command
            .args([
                "-q",
                "v4l2src",
                &format!("device={device}"),
                "!",
                "videoconvert",
                "!",
                "videoscale",
                "!",
                "video/x-raw,width=640,height=480",
                "!",
                "jpegenc",
                "!",
                "multifilesink",
                &format!("location={}", pattern.display()),
                "sync=false",
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        let mut child = command.spawn().ok()?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let worker = std::thread::spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                    Err(_) => break,
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        });
        Some(Self {
            stop,
            dir,
            worker: Some(worker),
        })
    }

    pub fn latest_frame(&self) -> Option<PathBuf> {
        let entries = std::fs::read_dir(&self.dir).ok()?;
        let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "jpg") {
                if let Ok(modified) = entry.metadata().and_then(|m| m.modified()) {
                    if best.as_ref().is_none_or(|(t, _)| modified > *t) {
                        best = Some((modified, path));
                    }
                }
            }
        }
        best.map(|(_, p)| p)
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Drop for CameraPreview {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_keeps_center_and_clamps() {
        let mut st = PreviewState {
            pos_x: 0.72,
            pos_y: 0.66,
            scale: 0.22,
            aspect: 4.0 / 3.0,
        };
        let (x, y, w, h) = rect_for(&st, 800.0, 450.0);
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        zoom_around_center(&mut st, 800.0, 450.0, 1.0);
        assert!((st.scale - 0.24).abs() < 1e-9);
        let (nx, ny, nw, nh) = rect_for(&st, 800.0, 450.0);
        assert!((nx + nw / 2.0 - cx).abs() < 1.0);
        assert!((ny + nh / 2.0 - cy).abs() < 1.0);
        for _ in 0..50 {
            zoom_around_center(&mut st, 800.0, 450.0, 1.0);
        }
        assert_eq!(st.scale, camera::CAMERA_SCALE_MAX);
    }

    #[test]
    fn jpeg_size_parses_sof0() {
        // SOI, APP0 (len 4: just the length bytes here), SOF0 640x480.
        let mut data = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00];
        data.extend([
            0xFF, 0xC0, 0x00, 0x0B, 8, 0x01, 0xE0, 0x02, 0x80, 1, 1, 0x11, 0,
        ]);
        assert_eq!(jpeg_size(&data), Some((640, 480)));
        assert_eq!(jpeg_size(b"not a jpeg"), None);
        assert_eq!(jpeg_size(&[0xFF, 0xD8]), None);
    }

    #[test]
    fn latest_frame_picks_newest_jpeg() {
        let dir = std::env::temp_dir().join(format!("castmane-frame-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("frame_00001.jpg").parent().unwrap()).unwrap();
        std::fs::write(dir.join("frame_00001.jpg"), b"a").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(dir.join("frame_00002.jpg"), b"b").unwrap();
        std::fs::write(dir.join("note.txt"), b"x").unwrap();
        let preview = CameraPreview {
            stop: Arc::new(AtomicBool::new(false)),
            dir: dir.clone(),
            worker: None,
        };
        let latest = preview.latest_frame().unwrap();
        assert!(latest.ends_with("frame_00002.jpg"), "{latest:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_roundtrip_defaults() {
        let st = PreviewState::from_settings(&serde_json::json!({}));
        assert_eq!(st.pos_x, CAMERA_POS_DEFAULT_X);
        assert_eq!(st.scale, CAMERA_SCALE_DEFAULT);
        assert_eq!(st.aspect, 4.0 / 3.0);
    }
}
