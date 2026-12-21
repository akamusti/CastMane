//! Wayland portal pipeline construction + ScreenCast signature
//! discovery: the pure (directly testable) parts of
//! `src/castmane/backends/portal.py`, ported to Rust.
//!
//! The D-Bus negotiation itself lives in the PyO3 crate (`zbus`
//! blocking API); this module owns everything deterministic around it:
//! gst-launch argv assembly (each element/property a separate list
//! item), the replay ring mux tail, portal handle tokens, and parsing
//! the broker's ScreenCast introspection XML at runtime — signatures
//! are discovered, never hardcoded (arg order and types differ across
//! portal versions).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Fully-resolved inputs for one gst-launch portal pipeline.
#[derive(Debug, Clone, Default)]
pub struct PortalCmdSpec {
    pub node_id: i64,
    pub fd: i32,
    pub tmp_path: String,
    /// "" when the replay ring is off.
    pub replay_dir: String,
    pub replay_files: i64,
    pub segment_ns: i64,
    pub camera_device: String,
    pub cam_x: i64,
    pub cam_y: i64,
    pub cam_w: i64,
    pub cam_h: i64,
    pub audio_enabled: bool,
    /// Normalised audio mode: "mic" | "desktop" | "both".
    pub audio_mode: String,
    pub mic_source: String,
    pub desktop_source: String,
    pub mic_gain: f64,
    pub desk_gain: f64,
    pub audio_bitrate_bps: i64,
    pub video_bitrate_bps: i64,
}

fn fmt_gain(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{v:.1}")
    } else {
        format!("{v}")
    }
}

/// Handle token for portal requests: `"{prefix}{epoch}_{pid}_{n}"`.
/// The portal rejects repeated tokens on the same connection, hence
/// the monotonic counter.
pub fn format_token(prefix: &str, epoch_secs: u64, pid: u32, counter: u64) -> String {
    format!("{prefix}{epoch_secs}_{pid}_{counter}")
}

static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn new_token(prefix: &str) -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let n = TOKEN_COUNTER.fetch_add(1, Ordering::SeqCst);
    format_token(prefix, secs, std::process::id(), n)
}

/// One `pulsesrc ... ! <sink>` capture branch (port of
/// `_pulsesrc_branch`). `device` "" or "default" adds no device
/// property; `bitrate > 0` puts the AAC encoder in the branch (so any
/// sink — recording mux or replay tee — receives AAC); `link=false`
/// opens a fresh pipeline branch (a sink has no pad to continue from).
pub fn pulsesrc_branch(
    device: &str,
    sink: &[String],
    gain: f64,
    bitrate_bps: i64,
    link: bool,
) -> Vec<String> {
    let mut branch: Vec<String> = Vec::new();
    if link {
        branch.push("!".into());
    }
    branch.push("pulsesrc".into());
    if !device.is_empty() && device != "default" {
        branch.push(format!("device={device}"));
    }
    branch.push("!".into());
    branch.push("audioconvert".into());
    branch.push("!".into());
    branch.push("audioresample".into());
    if gain != 1.0 {
        branch.push("!".into());
        branch.push("volume".into());
        branch.push(format!("volume={}", fmt_gain(gain)));
    }
    branch.push("!".into());
    branch.push("queue".into());
    branch.push("!".into());
    if bitrate_bps > 0 {
        branch.push("avenc_aac".into());
        branch.push(format!("bitrate={bitrate_bps}"));
        branch.push("!".into());
        branch.push("aacparse".into());
        branch.push("!".into());
    }
    branch.extend(sink.iter().cloned());
    branch
}

/// Sink side of the pipeline: recording file, plus the replay ring
/// (`splitmuxsink`) when enabled.
pub fn mux_tail(
    tmp_path: &str,
    replay_dir: &str,
    replay_files: i64,
    segment_ns: i64,
) -> Vec<String> {
    if replay_dir.is_empty() || replay_files <= 0 {
        return vec![
            "matroskamux".into(),
            "name=mux".into(),
            "!".into(),
            "filesink".into(),
            format!("location={tmp_path}"),
        ];
    }
    vec![
        "tee".into(),
        "name=vtee".into(),
        "vtee.".into(),
        "!".into(),
        "queue".into(),
        "!".into(),
        "matroskamux".into(),
        "name=mux".into(),
        "!".into(),
        "filesink".into(),
        format!("location={tmp_path}"),
        "vtee.".into(),
        "!".into(),
        "queue".into(),
        "!".into(),
        "splitmuxsink".into(),
        "name=rmux".into(),
        "muxer=matroskamux".into(),
        format!("max-size-time={segment_ns}"),
        "max-size-bytes=0".into(),
        "send-keyframe-requests=true".into(),
        format!("location={replay_dir}/replay_%05d.mkv"),
    ]
}

/// The full gst-launch argv for the portal backend. Elements and
/// properties are separate list items (gst-launch tokenises argv).
pub fn build_cmd(spec: &PortalCmdSpec) -> Vec<String> {
    let mut cmd: Vec<String> = vec![
        "gst-launch-1.0".into(),
        "pipewiresrc".into(),
        format!("fd={}", spec.fd),
        format!("path={}", spec.node_id),
        "do-timestamp=true".into(),
        "!".into(),
        "videoconvert".into(),
        "!".into(),
        "queue".into(),
    ];
    let has_cam = !spec.camera_device.is_empty();
    if has_cam {
        cmd.push("!".into());
        cmd.push("comp.".into());
        cmd.push("v4l2src".into());
        cmd.push(format!("device={}", spec.camera_device));
        cmd.push("!".into());
        cmd.push("videoconvert".into());
        cmd.push("!".into());
        cmd.push("videoscale".into());
        cmd.push("!".into());
        cmd.push(format!(
            "video/x-raw,width={},height={}",
            spec.cam_w, spec.cam_h
        ));
        cmd.push("!".into());
        cmd.push("queue".into());
        cmd.push("!".into());
        cmd.push("comp.".into());
        cmd.push("compositor".into());
        cmd.push("name=comp".into());
        cmd.push(format!("comp.sink_1::xpos={}", spec.cam_x));
        cmd.push(format!("comp.sink_1::ypos={}", spec.cam_y));
        cmd.push("comp.sink_1::zorder=10".into());
        cmd.push("!".into());
        cmd.push("videoconvert".into());
        cmd.push("!".into());
        cmd.push("queue".into());
        cmd.push("!".into());
        cmd.push("openh264enc".into());
        cmd.push(format!("bitrate={}", spec.video_bitrate_bps));
    } else {
        cmd.push("!".into());
        cmd.push("openh264enc".into());
        cmd.push(format!("bitrate={}", spec.video_bitrate_bps));
    }
    cmd.push("!".into());
    cmd.push("h264parse".into());
    cmd.push("!".into());
    cmd.push("queue".into());
    cmd.push("!".into());
    cmd.extend(mux_tail(
        &spec.tmp_path,
        &spec.replay_dir,
        spec.replay_files,
        spec.segment_ns,
    ));

    let has_replay = !spec.replay_dir.is_empty() && spec.replay_files > 0;
    let audio_sink: Vec<String> = if has_replay {
        // `atee`/`rmux.audio_0`: every tee branch needs its own queue.
        [
            "tee",
            "name=atee",
            "atee.",
            "!",
            "queue",
            "!",
            "mux.",
            "atee.",
            "!",
            "queue",
            "!",
            "rmux.audio_0",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect()
    } else {
        vec!["mux.".into()]
    };

    if spec.audio_enabled {
        match spec.audio_mode.as_str() {
            "both" => {
                cmd.push("audiomixer".into());
                cmd.push("name=mix".into());
                cmd.push("!".into());
                cmd.push("audioconvert".into());
                cmd.push("!".into());
                cmd.push("audioresample".into());
                cmd.push("!".into());
                cmd.push("queue".into());
                cmd.push("!".into());
                cmd.push("avenc_aac".into());
                cmd.push(format!("bitrate={}", spec.audio_bitrate_bps));
                cmd.push("!".into());
                cmd.push("aacparse".into());
                cmd.push("!".into());
                cmd.extend(audio_sink.iter().cloned());
                cmd.extend(pulsesrc_branch(
                    &spec.mic_source,
                    &["mix.".into()],
                    spec.mic_gain,
                    0,
                    false,
                ));
                cmd.extend(pulsesrc_branch(
                    &spec.desktop_source,
                    &["mix.".into()],
                    spec.desk_gain,
                    0,
                    false,
                ));
            }
            "desktop" => {
                cmd.extend(pulsesrc_branch(
                    &spec.desktop_source,
                    &audio_sink,
                    spec.desk_gain,
                    spec.audio_bitrate_bps,
                    false,
                ));
            }
            _ => {
                cmd.extend(pulsesrc_branch(
                    &spec.mic_source,
                    &audio_sink,
                    spec.mic_gain,
                    spec.audio_bitrate_bps,
                    false,
                ));
            }
        }
    }
    cmd
}

/// Replay encoder argv: a second gst-launch on the same PipeWire
/// stream, writing one Matroska segment (no audio — the ring segment
/// is video-only by design of the Python implementation).
pub fn build_replay_cmd(
    fd: i32,
    node_id: i64,
    video_bitrate_bps: i64,
    segment: &str,
) -> Vec<String> {
    vec![
        "gst-launch-1.0".into(),
        "pipewiresrc".into(),
        format!("fd={fd}"),
        format!("path={node_id}"),
        "do-timestamp=true".into(),
        "!".into(),
        "videoconvert".into(),
        "!".into(),
        "queue".into(),
        "!".into(),
        "openh264enc".into(),
        format!("bitrate={video_bitrate_bps}"),
        "!".into(),
        "h264parse".into(),
        "!".into(),
        "queue".into(),
        "!".into(),
        "matroskamux".into(),
        "!".into(),
        "filesink".into(),
        format!("location={segment}"),
    ]
}

fn xml_attr<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("{key}=\"");
    let start = tag.find(&needle)? + needle.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

/// Parse the ScreenCast method signatures from the broker's
/// introspection XML. Returns method name -> ordered in-args
/// (arg name, D-Bus type). This is the runtime discovery the Python
/// `_discover_proxy` does — arg order/types are never hardcoded.
pub fn parse_screencast_signatures(
    xml: &str,
) -> Result<HashMap<String, Vec<(String, String)>>, String> {
    let iface_marker = "<interface name=\"org.freedesktop.portal.ScreenCast\"";
    let start = xml
        .find(iface_marker)
        .ok_or("ScreenCast interface not found")?;
    let block_end = xml[start..]
        .find("</interface>")
        .map(|i| start + i)
        .unwrap_or(xml.len());
    let block = &xml[start..block_end];

    let mut sig: HashMap<String, Vec<(String, String)>> = HashMap::new();
    let mut rest = block;
    while let Some(mpos) = rest.find("<method name=\"") {
        let after = &rest[mpos + "<method name=\"".len()..];
        let Some(name_end) = after.find('"') else {
            break;
        };
        let name = &after[..name_end];
        let body_start = mpos + "<method name=\"".len() + name_end + 1;
        let Some(body_rel_end) = rest[body_start..].find("</method>") else {
            break;
        };
        let body = &rest[body_start..body_start + body_rel_end];
        if [
            "CreateSession",
            "SelectSources",
            "Start",
            "OpenPipeWireRemote",
        ]
        .contains(&name)
        {
            let mut in_order: Vec<(String, String)> = Vec::new();
            let mut brest = body;
            while let Some(apos) = brest.find("<arg") {
                let atag = &brest[apos..];
                let Some(gt) = atag.find("/>") else { break };
                let tag = &atag[..gt];
                if let (Some(t), Some(n), Some(d)) = (
                    xml_attr(tag, "type"),
                    xml_attr(tag, "name"),
                    xml_attr(tag, "direction"),
                ) {
                    if d == "in" {
                        in_order.push((n.to_string(), t.to_string()));
                    }
                }
                brest = &atag[gt + 2..];
            }
            sig.insert(name.to_string(), in_order);
        }
        rest = &rest[body_start + body_rel_end..];
    }
    if !sig.contains_key("SelectSources") || !sig.contains_key("Start") {
        return Err("could not read ScreenCast signatures".into());
    }
    Ok(sig)
}

/// Order `values` (arg name -> value) according to a discovered
/// signature, for building a dynamic `Start` call. Missing names are
/// an error — silently dropping an arg would corrupt the call.
pub fn order_args(
    sig: &[(String, String)],
    values: &HashMap<&str, String>,
) -> Result<Vec<String>, String> {
    sig.iter()
        .map(|(name, _t)| {
            values
                .get(name.as_str())
                .cloned()
                .ok_or_else(|| format!("missing portal arg {name}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_XML: &str = r#"<node><interface name="org.freedesktop.portal.ScreenCast">
      <method name="CreateSession">
        <arg name="options" type="a{sv}" direction="in"/>
        <arg name="handle" type="o" direction="out"/>
      </method>
      <method name="SelectSources">
        <arg name="session_handle" type="o" direction="in"/>
        <arg name="options" type="a{sv}" direction="in"/>
      </method>
      <method name="Start">
        <arg name="parent_window" type="s" direction="in"/>
        <arg name="session_handle" type="o" direction="in"/>
        <arg name="options" type="a{sv}" direction="in"/>
        <arg name="response" type="u" direction="out"/>
      </method>
      <method name="OpenPipeWireRemote">
        <arg name="session_handle" type="o" direction="in"/>
        <arg name="options" type="a{sv}" direction="in"/>
        <arg name="fd" type="h" direction="out"/>
      </method>
    </interface><interface name="org.freedesktop.portal.Other"></interface></node>"#;

    #[test]
    fn parses_signatures_in_broker_order() {
        let sig = parse_screencast_signatures(SAMPLE_XML).unwrap();
        assert_eq!(
            sig["Start"],
            vec![
                ("parent_window".into(), "s".into()),
                ("session_handle".into(), "o".into()),
                ("options".into(), "a{sv}".into()),
            ]
        );
        assert_eq!(
            sig["SelectSources"][0],
            ("session_handle".into(), "o".into())
        );
        assert_eq!(
            sig["CreateSession"],
            vec![("options".into(), "a{sv}".into())]
        );
    }

    #[test]
    fn order_args_follows_discovered_order() {
        let sig = parse_screencast_signatures(SAMPLE_XML).unwrap();
        let values: HashMap<&str, String> = HashMap::from([
            ("session_handle", "/sess/1".to_string()),
            ("parent_window", String::new()),
            ("options", "{token}".to_string()),
        ]);
        assert_eq!(
            order_args(&sig["Start"], &values).unwrap(),
            vec!["", "/sess/1", "{token}"]
        );
    }

    #[test]
    fn pulsesrc_branch_shapes() {
        // default device: no property; gain + encoder before sink
        let b = pulsesrc_branch("default", &["mux.".into()], 2.0, 128_000, false);
        assert_eq!(
            b,
            vec![
                "pulsesrc",
                "!",
                "audioconvert",
                "!",
                "audioresample",
                "!",
                "volume",
                "volume=2.0",
                "!",
                "queue",
                "!",
                "avenc_aac",
                "bitrate=128000",
                "!",
                "aacparse",
                "!",
                "mux.",
            ]
        );
        // explicit device, link prefix, no encoder (both-mode downstream)
        let b = pulsesrc_branch("mic0", &["mix.".into()], 1.0, 0, true);
        assert_eq!(b[0], "!");
        assert!(b.contains(&"device=mic0".to_string()));
        assert!(!b.iter().any(|x| x == "avenc_aac"));
    }

    #[test]
    fn token_shape_and_uniqueness() {
        assert_eq!(
            format_token("castmane", 1700000000, 42, 3),
            "castmane1700000000_42_3"
        );
        assert_ne!(new_token("castmane"), new_token("castmane"));
    }

    #[test]
    fn build_cmd_no_audio_plain_mux() {
        let spec = PortalCmdSpec {
            node_id: 42,
            fd: 9,
            tmp_path: "/tmp/t.mkv.part".into(),
            video_bitrate_bps: 8_000_000,
            ..Default::default()
        };
        let cmd = build_cmd(&spec);
        assert_eq!(cmd[0], "gst-launch-1.0");
        assert!(cmd.windows(2).any(|w| w == ["fd=9", "path=42"]));
        assert!(cmd.windows(2).any(|w| w == ["name=mux", "!"]));
        assert_eq!(cmd.last().unwrap(), "location=/tmp/t.mkv.part");
        assert!(!cmd.iter().any(|x| x == "splitmuxsink"));
    }

    #[test]
    fn build_replay_cmd_shape() {
        let cmd = build_replay_cmd(9, 42, 8_000_000, "/tmp/seg.mkv");
        assert_eq!(cmd[1], "pipewiresrc");
        assert_eq!(cmd.last().unwrap(), "location=/tmp/seg.mkv");
        assert!(cmd.iter().any(|x| x == "matroskamux"));
    }
}
