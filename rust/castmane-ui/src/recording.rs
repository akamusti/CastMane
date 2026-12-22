//! Background recording lifecycle. The GTK thread only sends commands and
//! receives events, including while the portal dialog or encoder is stopping.
use castmane_core::{audio, camera, config::AppConfig, finalize_part, portal, proc, replay, x11};
use castmane_portal::PortalSession;
use serde_json::Value;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

pub enum CommandMessage {
    Pause,
    Resume,
    Stop,
}

pub enum Event {
    Started(PathBuf),
    Paused,
    Resumed,
    Finished(Result<PathBuf, String>),
}

pub struct Recording {
    pub commands: Sender<CommandMessage>,
    pub events: Receiver<Event>,
}

pub fn timestamp() -> io::Result<String> {
    // localtime_r matches Python's datetime.now() without shared time state.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return Err(io::Error::other("Cannot determine local time"));
        }
        let mut buf = [0u8; 32];
        let len = libc::strftime(
            buf.as_mut_ptr().cast(),
            buf.len(),
            c"%Y-%m-%d_%H-%M-%S".as_ptr().cast(),
            &tm,
        );
        if len == 0 {
            return Err(io::Error::other("Cannot format local time"));
        }
        Ok(String::from_utf8_lossy(&buf[..len]).into_owned())
    }
}

fn string(settings: &Value, key: &str, fallback: &str) -> String {
    settings[key].as_str().unwrap_or(fallback).to_owned()
}
fn integer(settings: &Value, key: &str, fallback: i64) -> i64 {
    settings[key].as_i64().unwrap_or(fallback)
}
fn number(settings: &Value, key: &str, fallback: f64) -> f64 {
    settings[key].as_f64().unwrap_or(fallback)
}
fn boolean(settings: &Value, key: &str, fallback: bool) -> bool {
    settings[key].as_bool().unwrap_or(fallback)
}

pub(crate) fn wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        || std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland")
}

fn part_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".part");
    PathBuf::from(name)
}

fn desktop_source(settings: &Value) -> String {
    let source = string(settings, "audio_desktop_source", "auto");
    if !audio::DESKTOP_ALIASES.contains(&source.trim().to_lowercase().as_str()) {
        return audio::resolve_desktop_source(&source, "");
    }
    let output = Command::new("pactl")
        .args(["list", "short", "sources"])
        .output()
        .ok();
    output
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|text| {
            let sources: Vec<String> = text
                .lines()
                .filter_map(|line| line.split_whitespace().nth(1).map(str::to_owned))
                .collect();
            audio::detect_monitor_source(&sources)
        })
        .unwrap_or_default()
}

fn mic_source(settings: &Value) -> String {
    audio::resolve_mic_source(&string(settings, "audio_source", "auto"))
}

fn portal_source_types(mode: &str) -> u32 {
    match mode {
        "window" => 2,
        "ask" => 3,
        _ => 1,
    }
}

fn x11_capture_geometry(settings: &Value, mode: &str) -> Result<(i64, i64, i64, i64, i64), String> {
    let window = integer(settings, "window_id", 0);
    match mode {
        "window" if window > 0 && window <= u32::MAX as i64 => Ok((window, 0, 0, 0, 0)),
        "window" => Err("Choose an X11 window in Capture settings.".into()),
        "ask" => Ok((0, 0, 0, 0, 0)),
        _ => Ok((
            0,
            integer(settings, "region_x", 0),
            integer(settings, "region_y", 0),
            integer(settings, "region_w", 0),
            integer(settings, "region_h", 0),
        )),
    }
}

fn run(
    config: AppConfig,
    screen: (i64, i64),
    commands: Receiver<CommandMessage>,
    events: &Sender<Event>,
) -> Result<PathBuf, String> {
    let settings = config.settings();
    std::fs::create_dir_all(&config.output_dir).map_err(|e| e.to_string())?;
    let stem = format!(
        "{}_{}",
        castmane_core::config::sanitize_prefix(&config.filename_prefix),
        timestamp().map_err(|e| e.to_string())?
    );
    let final_path = config
        .output_dir
        .join(format!("{stem}.{}", config.output_format));
    let mkv_path = config.output_dir.join(format!("{stem}.mkv"));
    let wayland = wayland_session();
    let tmp = part_path(if wayland { &mkv_path } else { &final_path });
    if final_path.exists() || tmp.exists() || (wayland && mkv_path.exists()) {
        return Err("A recording with this name already exists. Try again.".into());
    }
    let audio_enabled = boolean(&settings, "audio_enabled", false);
    let (mic_gain, desk_gain) = audio::effective_gains(
        number(&settings, "audio_gain", 1.0),
        number(&settings, "mic_gain", 1.0),
        number(&settings, "desktop_gain", 1.0),
    );
    let audio_mode = string(&settings, "audio_mode", "mic");
    let replay_enabled = boolean(&settings, "replay_enabled", false);
    let replay_seconds = integer(&settings, "replay_seconds", 60);
    let camera_enabled = boolean(&settings, "camera_enabled", false);
    let camera_embed = boolean(&settings, "camera_embed", true);
    let cam_device = if camera_enabled && camera_embed {
        camera::resolve_camera_device(&string(&settings, "camera_device", "auto"))
    } else {
        String::new()
    };
    let cam_pos_x = number(&settings, "camera_pos_x", 0.72);
    let cam_pos_y = number(&settings, "camera_pos_y", 0.66);
    let cam_scale = number(&settings, "camera_scale", 0.22);
    let cam_aspect = number(&settings, "camera_aspect", 0.0);
    let mic = mic_source(&settings);
    let desktop = if audio_enabled && (audio_mode == "desktop" || audio_mode == "both") {
        desktop_source(&settings)
    } else {
        String::new()
    };
    let mut session = None;
    let mut fd: Option<OwnedFd> = None;
    let mut replay_child: Option<ManagedChild> = None;
    let mut replay_argv: Option<Vec<String>> = None;
    let argv = if wayland {
        let mut portal_session = PortalSession::new()?;
        let source_types =
            portal_source_types(settings["capture_mode"].as_str().unwrap_or("fullscreen"));
        let cursor = if boolean(&settings, "show_cursor", true) {
            2
        } else {
            1
        };
        let (node, raw_fd) = portal_session.start(source_types, cursor, 120)?;
        // The portal transfers ownership of this descriptor to the caller.
        let owned = unsafe { OwnedFd::from_raw_fd(raw_fd) };
        let mut spec = portal::PortalCmdSpec {
            node_id: node,
            fd: owned.as_raw_fd(),
            tmp_path: tmp.to_string_lossy().into_owned(),
            audio_enabled,
            audio_mode,
            mic_source: mic,
            desktop_source: desktop,
            mic_gain,
            desk_gain,
            audio_bitrate_bps: 128_000,
            video_bitrate_bps: integer(&settings, "video_bitrate_kbps", 8000) * 1000,
            ..Default::default()
        };
        if !cam_device.is_empty() {
            let (cx, cy, cw, ch) = camera::camera_overlay_rect(
                cam_pos_x, cam_pos_y, cam_scale, screen.0, screen.1, cam_aspect,
            );
            spec.camera_device = cam_device.clone();
            spec.cam_x = cx;
            spec.cam_y = cy;
            spec.cam_w = cw;
            spec.cam_h = ch;
        }
        if replay_enabled {
            let _ = std::fs::create_dir_all(replay::replay_dir(&config.output_dir));
            spec.replay_dir = replay::replay_dir(&config.output_dir)
                .to_string_lossy()
                .into_owned();
            spec.replay_files = replay::segment_wrap_count(replay_seconds);
            spec.segment_ns = replay::SEGMENT_TIME_S * 1_000_000_000;
        }
        fd = Some(owned);
        session = Some(portal_session);
        let mut argv = portal::build_cmd(&spec);
        argv.insert(1, "-e".into()); // Send EOS on SIGINT so the muxer finishes.
        argv
    } else {
        let mode = string(&settings, "capture_mode", "fullscreen");
        let (window_id, region_x, region_y, region_w, region_h) =
            x11_capture_geometry(&settings, &mode)?;
        let spec = x11::X11CmdSpec {
            show_cursor: boolean(&settings, "show_cursor", true),
            window_id,
            region_x,
            region_y,
            region_w,
            region_h,
            capture_mode: mode,
            display: std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into()),
            fps: integer(&settings, "fps", 30),
            interactive: true,
            audio_enabled,
            audio_mode,
            mic_source: mic,
            desktop_source: desktop,
            audio_bitrate_kbps: 128,
            mic_gain,
            desk_gain,
            camera_device: cam_device,
            camera_pos_x: cam_pos_x,
            camera_pos_y: cam_pos_y,
            camera_scale: cam_scale,
            video_codec: "libopenh264".into(),
            movflags: "frag_keyframe+empty_moov+default_base_moof".into(),
            output_format: config.output_format.clone(),
            tmp_path: tmp.to_string_lossy().into_owned(),
        };
        if replay_enabled {
            replay_argv = Some(replay::build_replay_cmd(
                &x11::capture_input_args(&spec),
                &config.output_dir,
                replay_seconds,
            ));
        }
        let mut argv = x11::build_cmd(&spec);
        if let Some(index) = argv.iter().position(|arg| arg == "-pix_fmt") {
            argv.splice(
                index..index,
                [
                    "-b:v".into(),
                    format!("{}k", integer(&settings, "video_bitrate_kbps", 8000)),
                ],
            );
        }
        argv
    };

    // A stop requested while the share dialog was open cancels the start.
    if commands.try_recv().is_ok() {
        return Err("Recording cancelled.".into());
    }
    let mut command = Command::new(&argv[0]);
    command
        .args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    if let Some(ref owned) = fd {
        let raw = owned.as_raw_fd();
        // Clear CLOEXEC only in the child, keeping the parent descriptor private.
        unsafe {
            command.pre_exec(move || {
                let flags = libc::fcntl(raw, libc::F_GETFD);
                if flags < 0 || libc::fcntl(raw, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    let mut child = ManagedChild(
        command
            .spawn()
            .map_err(|e| format!("Cannot start encoder: {e}"))?,
    );
    if let Some(replay_argv) = &replay_argv {
        let _ = std::fs::create_dir_all(replay::replay_dir(&config.output_dir));
        if let Ok(child) = Command::new(&replay_argv[0])
            .args(&replay_argv[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            replay_child = Some(ManagedChild(child));
        }
    }
    let _ = events.send(Event::Started(tmp.clone()));
    let mut paused = false;
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Err(format!(
                "Encoder exited unexpectedly ({status}). Partial recording retained."
            ));
        }
        match commands.recv_timeout(Duration::from_millis(100)) {
            Ok(CommandMessage::Pause) if !paused => {
                proc::pause_process(child.id() as i32).map_err(|e| e.to_string())?;
                paused = true;
                let _ = events.send(Event::Paused);
            }
            Ok(CommandMessage::Resume) if paused => {
                proc::resume_process(child.id() as i32).map_err(|e| e.to_string())?;
                paused = false;
                let _ = events.send(Event::Resumed);
            }
            Ok(CommandMessage::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            _ => {}
        }
    }
    stop_child(&mut child, paused)?;
    if let Some(mut replay) = replay_child.take() {
        let _ = stop_child(&mut replay, false);
    }
    if replay_enabled {
        replay::prune_segments(
            &config.output_dir,
            replay::segment_wrap_count(replay_seconds),
        );
    }
    drop(fd);
    drop(session);
    let promoted = finalize_part(&tmp, if wayland { &mkv_path } else { &final_path })
        .map_err(|e| e.to_string())?
        .ok_or("Encoder produced no recording. Partial file retained.")?;
    if !wayland || config.output_format == "mkv" {
        return Ok(promoted);
    }

    // Keep the valid MKV if remuxing fails or is interrupted.
    let mp4_part = part_path(&final_path);
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-n", "-i"])
        .arg(&mkv_path)
        .args(["-c", "copy", "-f", "mp4"])
        .arg(&mp4_part)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status();
    if status.is_ok_and(|s| s.success()) {
        if let Ok(Some(path)) = finalize_part(&mp4_part, &final_path) {
            let _ = std::fs::remove_file(&mkv_path);
            return Ok(path);
        }
    }
    Ok(mkv_path)
}

fn stop_child(child: &mut Child, paused: bool) -> Result<(), String> {
    let pid = child.id() as i32;
    if paused {
        proc::resume_process(pid).map_err(|e| e.to_string())?;
    }
    proc::stop_process(pid).map_err(|e| e.to_string())?;
    child.wait().map_err(|e| e.to_string())?;
    Ok(())
}

/// Ensure an encoder cannot outlive its worker on an unexpected error.
struct ManagedChild(Child);

impl std::ops::Deref for ManagedChild {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.0
    }
}

impl std::ops::DerefMut for ManagedChild {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.0
    }
}

impl Drop for ManagedChild {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            // It may have been paused when an error occurred.
            let pid = self.0.id() as i32;
            let _ = proc::resume_process(pid);
            let _ = proc::stop_process(pid);
            let _ = self.0.wait();
        }
    }
}

impl Recording {
    pub fn start(config: AppConfig, screen_width: i64, screen_height: i64) -> Self {
        let (command_tx, command_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = run(config, (screen_width, screen_height), command_rx, &event_tx);
            let _ = event_tx.send(Event::Finished(result));
        });
        Self {
            commands: command_tx,
            events: event_rx,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_modes_select_portal_and_x11_inputs() {
        let settings = serde_json::json!({"window_id": 123, "region_x": 10, "region_y": 20,
            "region_w": 640, "region_h": 480});
        assert_eq!(portal_source_types("fullscreen"), 1);
        assert_eq!(portal_source_types("window"), 2);
        assert_eq!(portal_source_types("ask"), 3);
        assert_eq!(
            x11_capture_geometry(&settings, "fullscreen").unwrap(),
            (0, 10, 20, 640, 480)
        );
        assert_eq!(
            x11_capture_geometry(&settings, "window").unwrap(),
            (123, 0, 0, 0, 0)
        );
        assert_eq!(
            x11_capture_geometry(&settings, "ask").unwrap(),
            (0, 0, 0, 0, 0)
        );
        assert!(x11_capture_geometry(&Value::Null, "window").is_err());
    }

    #[test]
    fn part_is_in_same_directory_and_timestamp_is_formatted() {
        assert_eq!(
            part_path(Path::new("/tmp/a.mp4")),
            Path::new("/tmp/a.mp4.part")
        );
        let stamp = timestamp().unwrap();
        assert_eq!(stamp.len(), 19);
        assert_eq!(&stamp[10..11], "_");
    }

    #[test]
    fn stopping_paused_child_resumes_before_interrupt() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        proc::pause_process(child.id() as i32).unwrap();
        stop_child(&mut child, true).unwrap();
        assert!(child.try_wait().unwrap().is_some());
    }

    #[test]
    #[ignore = "requires ffmpeg with lavfi and ffprobe"]
    fn synthetic_recording_survives_pause_and_stop() {
        let dir = std::env::temp_dir().join(format!(
            "castmane-studio-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let part = dir.join("test.mkv.part");
        let final_path = dir.join("test.mkv");
        let mut child = ManagedChild(
            Command::new("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-y",
                    "-re",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc=size=160x120:rate=10",
                    "-flush_packets",
                    "1",
                    "-c:v",
                    "mpeg4",
                    "-f",
                    "matroska",
                ])
                .arg(&part)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !std::fs::metadata(&part).is_ok_and(|m| m.len() > 0) {
            assert!(
                std::time::Instant::now() < deadline,
                "encoder did not write output"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        proc::pause_process(child.id() as i32).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        proc::resume_process(child.id() as i32).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        stop_child(&mut child, false).unwrap();
        finalize_part(&part, &final_path).unwrap().unwrap();
        let probe = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=codec_name,width,height",
                "-of",
                "json",
            ])
            .arg(&final_path)
            .output()
            .unwrap();
        assert!(probe.status.success());
        let info: Value = serde_json::from_slice(&probe.stdout).unwrap();
        assert_eq!(info["streams"][0]["codec_name"], "mpeg4");
        assert_eq!(info["streams"][0]["width"], 160);
        assert_eq!(info["streams"][0]["height"], 120);
        println!("ffprobe: {info}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
