//! X11 ffmpeg argv construction: the Rust port of `capture_input_args`
//! and of the command assembly in `FfmpegX11Recorder.build_cmd`
//! (`src/castmane/recorder.py`).
//!
//! Scope note: device/source *resolution* (pactl monitor detection,
//! `/dev/video*` probing, gain clamping, config normalisation) stays on
//! the Python side for now — those helpers (`audio.py`, `camera.py`,
//! `config.py`) are Phase 2 of the migration. The spec handed to this
//! module carries already-resolved values; this module owns the exact
//! argv assembly, including the filter-graph string composition.

/// Fully-resolved inputs for one ffmpeg X11 command line.
#[derive(Debug, Clone, Default)]
pub struct X11CmdSpec {
    pub window_id: i64,
    pub show_cursor: bool,
    pub region_x: i64,
    pub region_y: i64,
    pub region_w: i64,
    pub region_h: i64,
    pub capture_mode: String,
    pub display: String,
    pub fps: i64,
    pub interactive: bool,
    /// Resolved v4l2 device for the camera PiP, "" when not embedded.
    pub camera_device: String,
    pub camera_scale: f64,
    pub camera_pos_x: f64,
    pub camera_pos_y: f64,
    pub audio_enabled: bool,
    /// Normalised audio mode: "mic" | "desktop" | "both".
    pub audio_mode: String,
    pub mic_source: String,
    /// Resolved desktop source; "" means "default" (Python-side rule
    /// reproduced here for the desktop input).
    pub desktop_source: String,
    pub audio_bitrate_kbps: i64,
    pub mic_gain: f64,
    pub desk_gain: f64,
    pub video_codec: String,
    pub movflags: String,
    /// Normalised output format: "mkv" | "mp4".
    pub output_format: String,
    pub tmp_path: String,
}

/// Python `str(float)` for the gain values this app produces (clamped
/// 0.0..=5.0): whole numbers render as "2.0", others shortest-roundtrip.
fn fmt_gain(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{v:.1}")
    } else {
        format!("{v}")
    }
}

/// X11 screen-capture input arguments, shared by the main recording and
/// the replay-buffer encoder. Video only; `interactive` adds
/// `-select_region` (only the main recording asks for it).
pub fn capture_input_args(spec: &X11CmdSpec) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    if spec.window_id > 0 {
        args.push("-window_id".into());
        args.push(spec.window_id.to_string());
    }
    args.push("-f".into());
    args.push("x11grab".into());
    args.push("-draw_mouse".into());
    args.push(if spec.show_cursor { "1" } else { "0" }.into());
    if spec.region_w > 0 && spec.region_h > 0 {
        args.push("-video_size".into());
        args.push(format!("{}x{}", spec.region_w, spec.region_h));
        args.push("-grab_x".into());
        args.push(spec.region_x.to_string());
        args.push("-grab_y".into());
        args.push(spec.region_y.to_string());
        args.push("-show_region".into());
        args.push("1".into());
    } else if spec.interactive && spec.capture_mode == "ask" && spec.window_id <= 0 {
        args.push("-select_region".into());
        args.push("1".into());
        args.push("-show_region".into());
        args.push("1".into());
    }
    args.push("-framerate".into());
    args.push(spec.fps.to_string());
    args.push("-i".into());
    args.push(if spec.display.is_empty() {
        ":0".to_string()
    } else {
        spec.display.clone()
    });
    args
}

fn desktop_or_default(spec: &X11CmdSpec) -> String {
    if spec.desktop_source.is_empty() {
        "default".into()
    } else {
        spec.desktop_source.clone()
    }
}

/// The full ffmpeg argv for the X11 backend (list form, no shell),
/// including the explicit `-f` muxer the `.part` staging name requires.
pub fn build_cmd(spec: &X11CmdSpec) -> Vec<String> {
    let mut cmd: Vec<String> = vec!["ffmpeg".into(), "-y".into()];
    cmd.extend(capture_input_args(spec));

    let cam_dev = &spec.camera_device;
    let has_cam = !cam_dev.is_empty();
    let ai: usize = 1 + usize::from(has_cam); // first audio input index

    if has_cam {
        cmd.push("-f".into());
        cmd.push("v4l2".into());
        cmd.push("-video_size".into());
        cmd.push("320x240".into());
        cmd.push("-i".into());
        cmd.push(cam_dev.clone());
    }
    if spec.audio_enabled {
        match spec.audio_mode.as_str() {
            "desktop" => {
                cmd.push("-f".into());
                cmd.push("pulse".into());
                cmd.push("-i".into());
                cmd.push(desktop_or_default(spec));
            }
            "both" => {
                cmd.push("-f".into());
                cmd.push("pulse".into());
                cmd.push("-i".into());
                cmd.push(spec.mic_source.clone());
                cmd.push("-f".into());
                cmd.push("pulse".into());
                cmd.push("-i".into());
                cmd.push(desktop_or_default(spec));
            }
            _ => {
                cmd.push("-f".into());
                cmd.push("pulse".into());
                cmd.push("-i".into());
                cmd.push(spec.mic_source.clone());
            }
        }
    }

    cmd.push("-c:v".into());
    cmd.push(spec.video_codec.clone());
    cmd.push("-pix_fmt".into());
    cmd.push("yuv420p".into());

    if !has_cam {
        build_audio_no_camera(spec, &mut cmd);
    } else {
        build_camera_branch(spec, ai, &mut cmd);
    }

    if spec.output_format == "mkv" {
        // Matroska needs no movflags: streamable by design.
        cmd.push("-f".into());
        cmd.push("matroska".into());
        cmd.push(spec.tmp_path.clone());
    } else {
        cmd.push("-movflags".into());
        cmd.push(spec.movflags.clone());
        cmd.push("-f".into());
        cmd.push("mp4".into());
        cmd.push(spec.tmp_path.clone());
    }
    cmd
}

/// No-camera layout: historic single-source gain via `-filter:a`, or
/// `-filter_complex` for the "both" mix. Appends codec/filter args to
/// `cmd`; returns nothing (kept symmetric with the camera branch).
fn build_audio_no_camera(spec: &X11CmdSpec, cmd: &mut Vec<String>) {
    if spec.audio_enabled {
        cmd.push("-c:a".into());
        cmd.push("aac".into());
        cmd.push("-b:a".into());
        cmd.push(format!("{}k", spec.audio_bitrate_kbps));
        match spec.audio_mode.as_str() {
            "both" => {
                let mic_part = if spec.mic_gain != 1.0 {
                    format!("[1:a]volume={}[a0]", fmt_gain(spec.mic_gain))
                } else {
                    "[1:a]anull[a0]".into()
                };
                let desk_part = if spec.desk_gain != 1.0 {
                    format!("[2:a]volume={}[a1]", fmt_gain(spec.desk_gain))
                } else {
                    "[2:a]anull[a1]".into()
                };
                let filt = format!(
                    "{mic_part};{desk_part};[a0][a1]amix=inputs=2:duration=longest:dropout_transition=0[aout]"
                );
                cmd.push("-filter_complex".into());
                cmd.push(filt);
                cmd.push("-map".into());
                cmd.push("0:v".into());
                cmd.push("-map".into());
                cmd.push("[aout]".into());
            }
            "desktop" => {
                if spec.desk_gain != 1.0 {
                    cmd.push("-filter:a".into());
                    cmd.push(format!("volume={}", fmt_gain(spec.desk_gain)));
                }
            }
            _ => {
                if spec.mic_gain != 1.0 {
                    cmd.push("-filter:a".into());
                    cmd.push(format!("volume={}", fmt_gain(spec.mic_gain)));
                }
            }
        }
    }
}

/// Camera PiP layout: one `-filter_complex` composing scale2ref +
/// overlay (+ optional audio mix/gain) with explicit maps.
fn build_camera_branch(spec: &X11CmdSpec, ai: usize, cmd: &mut Vec<String>) {
    let mut filters: Vec<String> = vec![format!(
        "[1:v][0:v]scale2ref=w=main_w*{:.4}:h=-2[cam][base];[base][cam]overlay=x=(W-w)*{:.4}:y=(H-h)*{:.4},format=yuv420p[vout]",
        spec.camera_scale, spec.camera_pos_x, spec.camera_pos_y
    )];
    let mut a_out: Option<String> = None;
    if spec.audio_enabled {
        cmd.push("-c:a".into());
        cmd.push("aac".into());
        cmd.push("-b:a".into());
        cmd.push(format!("{}k", spec.audio_bitrate_kbps));
        match spec.audio_mode.as_str() {
            "both" => {
                let mic_part = if spec.mic_gain != 1.0 {
                    format!("[{ai}:a]volume={}[a0]", fmt_gain(spec.mic_gain))
                } else {
                    format!("[{ai}:a]anull[a0]")
                };
                let desk_part = if spec.desk_gain != 1.0 {
                    format!("[{}:a]volume={}[a1]", ai + 1, fmt_gain(spec.desk_gain))
                } else {
                    format!("[{}:a]anull[a1]", ai + 1)
                };
                filters.push(format!(
                    "{mic_part};{desk_part};[a0][a1]amix=inputs=2:duration=longest:dropout_transition=0[aout]"
                ));
                a_out = Some("[aout]".into());
            }
            "desktop" => {
                if spec.desk_gain != 1.0 {
                    filters.push(format!("[{ai}:a]volume={}[aout]", fmt_gain(spec.desk_gain)));
                    a_out = Some("[aout]".into());
                }
            }
            _ => {
                if spec.mic_gain != 1.0 {
                    filters.push(format!("[{ai}:a]volume={}[aout]", fmt_gain(spec.mic_gain)));
                    a_out = Some("[aout]".into());
                }
            }
        }
    }
    cmd.push("-filter_complex".into());
    cmd.push(filters.join(";"));
    cmd.push("-map".into());
    cmd.push("[vout]".into());
    if spec.audio_enabled {
        cmd.push("-map".into());
        cmd.push(a_out.unwrap_or_else(|| format!("{ai}:a")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> X11CmdSpec {
        X11CmdSpec {
            display: ":0".into(),
            fps: 30,
            interactive: true,
            capture_mode: "ask".into(),
            video_codec: "libx264".into(),
            movflags: "frag_keyframe+empty_moov".into(),
            output_format: "mp4".into(),
            tmp_path: "/tmp/take.mp4.part".into(),
            mic_gain: 1.0,
            desk_gain: 1.0,
            ..Default::default()
        }
    }

    #[test]
    fn capture_args_region_and_window() {
        let mut s = base();
        s.region_w = 800;
        s.region_h = 600;
        s.region_x = 10;
        s.region_y = 20;
        let args = capture_input_args(&s);
        assert_eq!(
            args,
            vec![
                "-f",
                "x11grab",
                "-draw_mouse",
                "0",
                "-video_size",
                "800x600",
                "-grab_x",
                "10",
                "-grab_y",
                "20",
                "-show_region",
                "1",
                "-framerate",
                "30",
                "-i",
                ":0",
            ]
        );
        s.window_id = 42;
        let args = capture_input_args(&s);
        assert_eq!(&args[0..2], ["-window_id", "42"]);
    }

    #[test]
    fn build_cmd_mp4_declares_muxer_and_movflags() {
        let cmd = build_cmd(&base());
        assert_eq!(cmd[0], "ffmpeg");
        assert_eq!(cmd[cmd.len() - 1], "/tmp/take.mp4.part");
        let fpos: Vec<usize> = cmd
            .iter()
            .enumerate()
            .filter(|(_, a)| *a == "-f")
            .map(|(i, _)| i)
            .collect();
        assert_eq!(cmd[*fpos.last().unwrap() + 1], "mp4");
        assert!(cmd
            .windows(2)
            .any(|w| w == ["-movflags", "frag_keyframe+empty_moov"]));
    }

    #[test]
    fn build_cmd_mkv_has_no_movflags() {
        let mut s = base();
        s.output_format = "mkv".into();
        s.tmp_path = "/tmp/take.mkv.part".into();
        let cmd = build_cmd(&s);
        assert!(!cmd.iter().any(|a| a == "-movflags"));
        assert_eq!(cmd[cmd.len() - 2], "matroska");
    }

    #[test]
    fn build_cmd_both_audio_mix_no_camera() {
        let mut s = base();
        s.audio_enabled = true;
        s.audio_mode = "both".into();
        s.mic_source = "default".into();
        s.desk_gain = 2.0;
        s.audio_bitrate_kbps = 128;
        let cmd = build_cmd(&s);
        let joined = cmd.join(" ");
        assert!(joined.contains("[1:a]anull[a0]"));
        assert!(joined.contains("[2:a]volume=2.0[a1]"));
        assert!(joined.contains("amix=inputs=2"));
        assert!(cmd.windows(2).any(|w| w == ["-b:a", "128k"]));
    }

    #[test]
    fn build_cmd_camera_branch_indices_shift() {
        let mut s = base();
        s.camera_device = "/dev/video0".into();
        s.camera_scale = 0.22;
        s.camera_pos_x = 0.72;
        s.camera_pos_y = 0.66;
        s.audio_enabled = true;
        s.audio_mode = "mic".into();
        s.mic_source = "default".into();
        s.mic_gain = 1.5;
        let cmd = build_cmd(&s);
        let joined = cmd.join(" ");
        assert!(joined.contains("scale2ref=w=main_w*0.2200:h=-2"));
        assert!(joined.contains("[2:a]volume=1.5[aout]"));
        assert!(cmd.windows(2).any(|w| w == ["-map", "[aout]"]));
    }
}
