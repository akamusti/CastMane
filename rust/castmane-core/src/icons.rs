//! Icon geometry data (port of `src/castmane/icons.py` `_geometry`).
//!
//! Drawing stays in Qt (`QPainterPath`): this module owns the vector
//! data — which icons are stroked vs filled, and the 0..1-box drawing
//! commands for each outline. Python replays the commands onto a
//! `QPainterPath` with the exact same Qt calls the hand-written
//! version made, so the rendered result is identical.

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cmd {
    MoveTo(f64, f64),
    LineTo(f64, f64),
    Close,
    RoundedRect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        rx: f64,
        ry: f64,
    },
    Ellipse {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    },
    ArcMove {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        start: f64,
    },
    ArcTo {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        start: f64,
        sweep: f64,
    },
    QuadTo {
        cx: f64,
        cy: f64,
        x: f64,
        y: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IconKind {
    Stroked,
    Filled,
}

pub const STROKED: [&str; 11] = [
    "monitor", "studio", "camera", "audio", "region", "power", "folder", "gear", "refresh", "mic",
    "speaker",
];
pub const FILLED: [&str; 5] = ["dot", "stop", "pause", "play", "sparkle"];

pub fn kind(name: &str) -> Option<IconKind> {
    if STROKED.contains(&name) {
        Some(IconKind::Stroked)
    } else if FILLED.contains(&name) {
        Some(IconKind::Filled)
    } else {
        None
    }
}

fn rr(p: &mut Vec<Cmd>, x: f64, y: f64, w: f64, h: f64, r: f64) {
    p.push(Cmd::RoundedRect {
        x,
        y,
        w,
        h,
        rx: r,
        ry: r,
    });
}

pub fn geometry(name: &str) -> Option<Vec<Cmd>> {
    let mut p: Vec<Cmd> = Vec::new();
    match name {
        "monitor" => {
            rr(&mut p, 0.07, 0.14, 0.86, 0.56, 0.11);
            p.push(Cmd::MoveTo(0.5, 0.7));
            p.push(Cmd::LineTo(0.5, 0.85));
            p.push(Cmd::MoveTo(0.31, 0.86));
            p.push(Cmd::LineTo(0.69, 0.86));
        }
        "studio" => {
            rr(&mut p, 0.07, 0.14, 0.86, 0.56, 0.11);
            p.push(Cmd::MoveTo(0.5, 0.7));
            p.push(Cmd::LineTo(0.5, 0.85));
            p.push(Cmd::MoveTo(0.31, 0.86));
            p.push(Cmd::LineTo(0.69, 0.86));
            p.push(Cmd::MoveTo(0.44, 0.30));
            p.push(Cmd::LineTo(0.62, 0.42));
            p.push(Cmd::LineTo(0.44, 0.54));
            p.push(Cmd::Close);
        }
        "camera" => {
            rr(&mut p, 0.12, 0.30, 0.76, 0.48, 0.10);
            p.push(Cmd::MoveTo(0.32, 0.30));
            p.push(Cmd::LineTo(0.40, 0.20));
            p.push(Cmd::LineTo(0.60, 0.20));
            p.push(Cmd::LineTo(0.68, 0.30));
            p.push(Cmd::Ellipse {
                x: 0.38,
                y: 0.42,
                w: 0.24,
                h: 0.24,
            });
        }
        "audio" => {
            for (x, height) in [
                (0.16, 0.32),
                (0.32, 0.58),
                (0.5, 0.84),
                (0.68, 0.48),
                (0.84, 0.24),
            ] {
                rr(&mut p, x - 0.055, 0.5 - height / 2.0, 0.11, height, 0.055);
            }
        }
        "region" => {
            let (inset, arm) = (0.14, 0.2);
            p.push(Cmd::MoveTo(inset, inset + arm));
            p.push(Cmd::LineTo(inset, inset));
            p.push(Cmd::LineTo(inset + arm, inset));
            p.push(Cmd::MoveTo(1.0 - inset - arm, inset));
            p.push(Cmd::LineTo(1.0 - inset, inset));
            p.push(Cmd::LineTo(1.0 - inset, inset + arm));
            p.push(Cmd::MoveTo(1.0 - inset, 1.0 - inset - arm));
            p.push(Cmd::LineTo(1.0 - inset, 1.0 - inset));
            p.push(Cmd::LineTo(1.0 - inset - arm, 1.0 - inset));
            p.push(Cmd::MoveTo(inset + arm, 1.0 - inset));
            p.push(Cmd::LineTo(inset, 1.0 - inset));
            p.push(Cmd::LineTo(inset, 1.0 - inset - arm));
        }
        "power" => {
            p.push(Cmd::ArcMove {
                x: 0.22,
                y: 0.22,
                w: 0.56,
                h: 0.56,
                start: 56.0,
            });
            p.push(Cmd::ArcTo {
                x: 0.22,
                y: 0.22,
                w: 0.56,
                h: 0.56,
                start: 56.0,
                sweep: 248.0,
            });
            p.push(Cmd::MoveTo(0.5, 0.08));
            p.push(Cmd::LineTo(0.5, 0.36));
        }
        "folder" => {
            rr(&mut p, 0.08, 0.31, 0.84, 0.49, 0.08);
            p.push(Cmd::MoveTo(0.33, 0.31));
            p.push(Cmd::LineTo(0.33, 0.23));
            p.push(Cmd::LineTo(0.63, 0.23));
            p.push(Cmd::LineTo(0.63, 0.31));
        }
        "gear" => {
            p.push(Cmd::Ellipse {
                x: 0.30,
                y: 0.30,
                w: 0.40,
                h: 0.40,
            });
            for i in 0..8 {
                let angle = std::f64::consts::PI / 8.0 + i as f64 * std::f64::consts::PI / 4.0;
                p.push(Cmd::MoveTo(
                    0.5 + 0.21 * angle.cos(),
                    0.5 + 0.21 * angle.sin(),
                ));
                p.push(Cmd::LineTo(
                    0.5 + 0.30 * angle.cos(),
                    0.5 + 0.30 * angle.sin(),
                ));
            }
        }
        "dot" => {
            p.push(Cmd::Ellipse {
                x: 0.22,
                y: 0.22,
                w: 0.56,
                h: 0.56,
            });
        }
        "stop" => {
            rr(&mut p, 0.22, 0.22, 0.56, 0.56, 0.13);
        }
        "pause" => {
            for x in [0.29, 0.59] {
                rr(&mut p, x, 0.25, 0.12, 0.5, 0.06);
            }
        }
        "play" => {
            p.push(Cmd::MoveTo(0.32, 0.22));
            p.push(Cmd::LineTo(0.78, 0.50));
            p.push(Cmd::LineTo(0.32, 0.78));
            p.push(Cmd::Close);
        }
        "refresh" => {
            p.push(Cmd::ArcMove {
                x: 0.20,
                y: 0.20,
                w: 0.60,
                h: 0.60,
                start: 45.0,
            });
            p.push(Cmd::ArcTo {
                x: 0.20,
                y: 0.20,
                w: 0.60,
                h: 0.60,
                start: 45.0,
                sweep: 270.0,
            });
            p.push(Cmd::MoveTo(0.50, 0.10));
            p.push(Cmd::LineTo(0.65, 0.22));
            p.push(Cmd::LineTo(0.50, 0.34));
        }
        "mic" => {
            rr(&mut p, 0.38, 0.15, 0.24, 0.44, 0.12);
            p.push(Cmd::ArcMove {
                x: 0.26,
                y: 0.28,
                w: 0.48,
                h: 0.42,
                start: 0.0,
            });
            p.push(Cmd::ArcTo {
                x: 0.26,
                y: 0.28,
                w: 0.48,
                h: 0.42,
                start: 0.0,
                sweep: -180.0,
            });
            p.push(Cmd::MoveTo(0.50, 0.70));
            p.push(Cmd::LineTo(0.50, 0.85));
            p.push(Cmd::MoveTo(0.34, 0.85));
            p.push(Cmd::LineTo(0.66, 0.85));
        }
        "speaker" => {
            p.push(Cmd::MoveTo(0.18, 0.38));
            p.push(Cmd::LineTo(0.32, 0.38));
            p.push(Cmd::LineTo(0.52, 0.22));
            p.push(Cmd::LineTo(0.52, 0.78));
            p.push(Cmd::LineTo(0.32, 0.62));
            p.push(Cmd::LineTo(0.18, 0.62));
            p.push(Cmd::Close);
            p.push(Cmd::ArcMove {
                x: 0.42,
                y: 0.35,
                w: 0.30,
                h: 0.30,
                start: -45.0,
            });
            p.push(Cmd::ArcTo {
                x: 0.42,
                y: 0.35,
                w: 0.30,
                h: 0.30,
                start: -45.0,
                sweep: 90.0,
            });
            p.push(Cmd::ArcMove {
                x: 0.35,
                y: 0.24,
                w: 0.48,
                h: 0.52,
                start: -45.0,
            });
            p.push(Cmd::ArcTo {
                x: 0.35,
                y: 0.24,
                w: 0.48,
                h: 0.52,
                start: -45.0,
                sweep: 90.0,
            });
        }
        "sparkle" => {
            p.push(Cmd::MoveTo(0.50, 0.16));
            p.push(Cmd::QuadTo {
                cx: 0.50,
                cy: 0.50,
                x: 0.84,
                y: 0.50,
            });
            p.push(Cmd::QuadTo {
                cx: 0.50,
                cy: 0.50,
                x: 0.50,
                y: 0.84,
            });
            p.push(Cmd::QuadTo {
                cx: 0.50,
                cy: 0.50,
                x: 0.16,
                y: 0.50,
            });
            p.push(Cmd::QuadTo {
                cx: 0.50,
                cy: 0.50,
                x: 0.50,
                y: 0.16,
            });
            p.push(Cmd::Close);
        }
        _ => return None,
    }
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_partition_all_names() {
        for name in STROKED {
            assert_eq!(kind(name), Some(IconKind::Stroked), "{name}");
            assert!(geometry(name).is_some(), "{name}");
        }
        for name in FILLED {
            assert_eq!(kind(name), Some(IconKind::Filled), "{name}");
            assert!(geometry(name).is_some(), "{name}");
        }
        assert_eq!(kind("nope"), None);
        assert!(geometry("nope").is_none());
    }

    #[test]
    fn monitor_geometry_commands() {
        let g = geometry("monitor").unwrap();
        assert_eq!(g.len(), 5);
        assert_eq!(g[1], Cmd::MoveTo(0.5, 0.7));
    }

    #[test]
    fn gear_has_ring_plus_eight_teeth() {
        // 1 ellipse + 8 x (move+line)
        assert_eq!(geometry("gear").unwrap().len(), 17);
    }
}
