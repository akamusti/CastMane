//! Replay buffer helpers (port of `src/castmane/replay.py` pure parts).
//!
//! Design: a rolling ring of 10s segments next to the recordings
//! (`.replay/`), concatenated losslessly with `ffmpeg -c copy` on
//! save. X11 owns a second segment encoder; the portal pipeline tees
//! into the ring. All subprocess calls use argument lists (no shell).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const SEGMENT_TIME_S: i64 = 10;

pub fn replay_dir(output_dir: &Path) -> PathBuf {
    output_dir.join(".replay")
}

/// Ring size: enough 10s slots to cover the window + 2 spare.
pub fn segment_wrap_count(replay_seconds: i64) -> i64 {
    let need = (replay_seconds.max(1) as f64 / SEGMENT_TIME_S as f64).ceil() as i64;
    (need + 2).max(3)
}

pub fn segment_pattern(output_dir: &Path) -> PathBuf {
    replay_dir(output_dir).join("replay_%03d.mp4")
}

fn fps_of(input_args: &[String]) -> i64 {
    for i in 0..input_args.len().saturating_sub(1) {
        if input_args[i] == "-framerate" {
            if let Ok(f) = input_args[i + 1].parse::<f64>() {
                return (f as i64).max(1);
            }
            break;
        }
    }
    30
}

/// ffmpeg segment command for the rolling window. The capture input
/// args are supplied by the caller (video only); muxing stays
/// fragmented/crash-safe. A keyframe every SEGMENT_TIME_S is forced:
/// the segment muxer can only cut on a keyframe.
pub fn build_replay_cmd(
    video_input_args: &[String],
    output_dir: &Path,
    replay_seconds: i64,
) -> Vec<String> {
    let wrap = segment_wrap_count(replay_seconds);
    let pat = segment_pattern(output_dir);
    let mut cmd: Vec<String> = vec!["ffmpeg".into(), "-y".into()];
    cmd.extend(video_input_args.iter().cloned());
    let gop = fps_of(video_input_args) * SEGMENT_TIME_S;
    cmd.extend([
        "-c:v".into(),
        "libopenh264".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-g".into(),
        gop.to_string(),
        "-movflags".into(),
        "frag_keyframe+empty_moov+default_base_moof".into(),
        "-f".into(),
        "segment".into(),
        "-segment_time".into(),
        SEGMENT_TIME_S.to_string(),
        "-segment_wrap".into(),
        wrap.to_string(),
        "-segment_format".into(),
        "mp4".into(),
        pat.to_string_lossy().into_owned(),
    ]);
    cmd
}

/// Non-empty ring segments (mp4 and mkv), oldest first (by name).
/// Never fails: a missing/unreadable ring dir means empty.
pub fn list_segments(output_dir: &Path) -> Vec<PathBuf> {
    let dir = replay_dir(output_dir);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            name.starts_with("replay_")
                && (name.ends_with(".mp4") || name.ends_with(".mkv"))
                && p.is_file()
                && std::fs::metadata(p).is_ok_and(|m| m.len() > 0)
        })
        .collect();
    found.sort();
    found
}

/// Newest segments covering the requested window (oldest-first).
pub fn select_segments_for_save(segments: &[PathBuf], replay_seconds: i64) -> Vec<PathBuf> {
    let need = ((replay_seconds.max(1) as f64) / SEGMENT_TIME_S as f64).ceil() as usize;
    let need = need.max(1);
    if segments.len() > need {
        segments[segments.len() - need..].to_vec()
    } else {
        segments.to_vec()
    }
}

pub fn build_concat_cmd(list_file: &Path, dest: &Path) -> Vec<String> {
    vec![
        "ffmpeg".into(),
        "-y".into(),
        "-f".into(),
        "concat".into(),
        "-safe".into(),
        "0".into(),
        "-i".into(),
        list_file.to_string_lossy().into_owned(),
        "-c".into(),
        "copy".into(),
        dest.to_string_lossy().into_owned(),
    ]
}

/// Concat demuxer list body, one absolute path per line.
pub fn concat_list_text(segments: &[PathBuf]) -> String {
    let mut out = String::new();
    for p in segments {
        out.push_str(&format!("file '{}'\n", p.to_string_lossy()));
    }
    out
}

/// Concatenate segments to `dest` with `ffmpeg -c copy`. Never
/// fails: any error is reported as `false` (the list file is always
/// cleaned up). The join is time-boxed to 120s like the Python one.
pub fn save_replay(segments: &[PathBuf], dest: &Path) -> bool {
    if segments.is_empty() {
        return false;
    }
    let mut list_name = dest.as_os_str().to_os_string();
    list_name.push(".concat.txt");
    let list_file = PathBuf::from(list_name);
    let result = (|| -> Option<bool> {
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).ok()?;
        }
        std::fs::write(&list_file, concat_list_text(segments)).ok()?;
        let mut child = Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "concat",
                "-safe",
                "0",
                "-i",
                &list_file.to_string_lossy(),
                "-c",
                "copy",
                &dest.to_string_lossy(),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    return Some(
                        status.success() && std::fs::metadata(dest).is_ok_and(|m| m.len() > 0),
                    );
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Some(false);
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(_) => return Some(false),
            }
        }
    })();
    let _ = std::fs::remove_file(&list_file);
    result.unwrap_or(false)
}

/// Delete all but the newest `keep` segments. Never fails.
pub fn prune_segments(output_dir: &Path, keep: i64) {
    if keep <= 0 {
        return;
    }
    let segments = list_segments(output_dir);
    let drop_count = segments.len().saturating_sub(keep as usize);
    for old in &segments[..drop_count] {
        let _ = std::fs::remove_file(old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("castmane-replay-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn wrap_count_covers_window_plus_spare() {
        assert_eq!(segment_wrap_count(60), 8);
        assert_eq!(segment_wrap_count(10), 3);
        assert_eq!(segment_wrap_count(0), 3);
        assert_eq!(segment_wrap_count(600), 62);
    }

    #[test]
    fn build_cmd_has_gop_and_fragmented_segment_muxer() {
        let input = vec![
            "-f".into(),
            "x11grab".into(),
            "-framerate".into(),
            "60".into(),
            "-i".into(),
            ":0".into(),
        ];
        let cmd = build_replay_cmd(&input, Path::new("/vids"), 60);
        let joined = cmd.join(" ");
        assert!(joined.contains("-g 600"), "{joined}");
        assert!(joined.contains("-f segment -segment_time 10 -segment_wrap 8"));
        assert!(joined.contains("replay_%03d.mp4"));
    }

    #[test]
    fn list_and_select_segments() {
        let dir = temp_dir("select");
        let ring = replay_dir(&dir);
        std::fs::create_dir_all(&ring).unwrap();
        for i in 0..5 {
            std::fs::write(ring.join(format!("replay_{i:03}.mp4")), b"x").unwrap();
        }
        std::fs::write(ring.join("replay_005.mkv"), b"").unwrap(); // empty: excluded
        std::fs::write(ring.join("other.mp4"), b"x").unwrap(); // not a ring member
        let segs = list_segments(&dir);
        assert_eq!(segs.len(), 5);
        let picked = select_segments_for_save(&segs, 20);
        assert_eq!(picked.len(), 2);
        assert!(picked[0].ends_with("replay_003.mp4"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_keeps_newest() {
        let dir = temp_dir("prune");
        let ring = replay_dir(&dir);
        std::fs::create_dir_all(&ring).unwrap();
        for i in 0..5 {
            std::fs::write(ring.join(format!("replay_{i:03}.mp4")), b"x").unwrap();
        }
        prune_segments(&dir, 2);
        let left = list_segments(&dir);
        assert_eq!(left.len(), 2);
        assert!(left[0].ends_with("replay_003.mp4"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "requires ffmpeg with lavfi and ffprobe"]
    fn synthetic_save_replay_concats_segments() {
        let dir = temp_dir("save-e2e");
        let ring = replay_dir(&dir);
        std::fs::create_dir_all(&ring).unwrap();
        for i in 0..2 {
            let seg = ring.join(format!("replay_{i:03}.mp4"));
            let status = std::process::Command::new("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc=size=160x120:rate=10:duration=1",
                    "-c:v",
                    "mpeg4",
                    "-pix_fmt",
                    "yuv420p",
                    "-movflags",
                    "frag_keyframe+empty_moov+default_base_moof",
                    "-f",
                    "mp4",
                ])
                .arg(&seg)
                .status()
                .unwrap();
            assert!(status.success());
        }
        let segs = list_segments(&dir);
        assert_eq!(segs.len(), 2);
        let dest = dir.join("clip.mp4");
        assert!(save_replay(&segs, &dest));
        let probe = std::process::Command::new("ffprobe")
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
            .arg(&dest)
            .output()
            .unwrap();
        assert!(probe.status.success());
        let info: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
        assert_eq!(info["streams"][0]["codec_name"], "mpeg4");
        assert_eq!(info["streams"][0]["width"], 160);
        assert!(!dest.with_extension("mp4.concat.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn concat_cmd_and_list_text() {
        let segs = vec![PathBuf::from("/vids/.replay/replay_000.mp4")];
        let cmd = build_concat_cmd(
            Path::new("/vids/out.mp4.concat.txt"),
            Path::new("/vids/out.mp4"),
        );
        assert_eq!(cmd[2], "-f");
        assert!(cmd.contains(&"concat".to_string()));
        assert_eq!(
            concat_list_text(&segs),
            "file '/vids/.replay/replay_000.mp4'\n"
        );
    }
}
