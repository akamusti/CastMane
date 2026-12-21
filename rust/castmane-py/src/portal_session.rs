//! zbus (blocking API) ScreenCast portal negotiation.
//!
//! Flow mirrors the Python implementation in
//! `src/castmane/backends/portal.py` exactly: introspect the broker
//! for ScreenCast signatures at runtime (never hardcode arg order),
//! CreateSession → SelectSources → Start (user dialog) →
//! OpenPipeWireRemote → (node_id, fd). The session stays open for the
//! whole recording; `close()` sends `Session.Close`.
//!
//! Note: full end-to-end verification needs a real interactive
//! Wayland session (the Start dialog) — see the roadmap's two-stage
//! verification note. Everything deterministic around this (pipeline
//! argv, signature parsing) is unit-tested in `castmane-core::portal`.

use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;

use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{Array, OwnedFd, OwnedObjectPath, OwnedValue, Str, Value};

const BUS: &str = "org.freedesktop.portal.Desktop";
const OBJ: &str = "/org/freedesktop/portal/desktop";
const SCREEN_CAST: &str = "org.freedesktop.portal.ScreenCast";
const INTROSPECTABLE: &str = "org.freedesktop.DBus.Introspectable";
const REQUEST_IFACE: &str = "org.freedesktop.portal.Request";
const SESSION_IFACE: &str = "org.freedesktop.portal.Session";

type R<T> = Result<T, String>;

fn err<T>(e: impl std::fmt::Display) -> R<T> {
    Err(e.to_string())
}

fn options_dict(pairs: Vec<(&str, Value<'static>)>) -> HashMap<String, Value<'static>> {
    pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

/// Wait for the portal Request `Response` signal on `req_path`.
/// The signal iterator blocks, so it runs on a helper thread and the
/// wait itself is bounded by `timeout` on a channel.
fn await_response(
    conn: &Connection,
    req_path: &str,
    timeout: Duration,
) -> R<(u32, HashMap<String, OwnedValue>)> {
    let proxy = Proxy::new(conn, BUS, req_path, REQUEST_IFACE).map_err(|e| e.to_string())?;
    let mut iter = proxy
        .receive_signal("Response")
        .map_err(|e| e.to_string())?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let send = (|| -> R<(u32, HashMap<String, OwnedValue>)> {
            let msg = iter.next().ok_or("portal response stream ended")?;
            let body = msg.body();
            let (code, results): (u32, HashMap<String, OwnedValue>) =
                body.deserialize().map_err(|e| e.to_string())?;
            Ok((code, results))
        })();
        let _ = tx.send(send);
    });
    match rx.recv_timeout(timeout) {
        Ok(r) => r,
        Err(_) => Err("portal response timed out".into()),
    }
}

fn stream_node_id(results: &HashMap<String, OwnedValue>) -> R<i64> {
    let streams = results.get("streams").ok_or("portal returned no streams")?;
    if let Ok(arr) = Array::try_from(streams.clone()) {
        let first = arr.get::<Value<'_>>(0).ok().flatten();
        if let Some(first) = first {
            let parsed: Result<(u32, HashMap<String, OwnedValue>), _> = first.try_into();
            if let Ok((node, _props)) = parsed {
                return Ok(i64::from(node));
            }
        }
    }
    err("could not parse portal stream node id")
}

fn result_object_path(results: &HashMap<String, OwnedValue>, key: &str) -> R<String> {
    match results.get(key) {
        Some(v) => match OwnedObjectPath::try_from(v.clone()) {
            Ok(p) => Ok(p.to_string()),
            Err(_) => err(format!("portal result {key} is not an object path")),
        },
        _ => err(format!("portal result missing {key}")),
    }
}

#[pyclass]
pub struct PortalSession {
    conn: Option<Connection>,
    sig: HashMap<String, Vec<(String, String)>>,
    session_path: Option<String>,
}

#[pymethods]
impl PortalSession {
    #[new]
    fn new() -> PyResult<Self> {
        let conn = Connection::session()
            .map_err(|e| PyRuntimeError::new_err(format!("portal session bus unavailable: {e}")))?;
        let intro = Proxy::new(&conn, BUS, OBJ, INTROSPECTABLE).map_err(|e| {
            PyRuntimeError::new_err(format!("portal introspection proxy failed: {e}"))
        })?;
        let reply = intro
            .call_method("Introspect", &())
            .map_err(|e| PyRuntimeError::new_err(format!("portal Introspect failed: {e}")))?;
        let xml: String = reply.body().deserialize().map_err(|e| {
            PyRuntimeError::new_err(format!("portal Introspect reply unreadable: {e}"))
        })?;
        let sig = castmane_core::portal::parse_screencast_signatures(&xml).map_err(|e| {
            PyRuntimeError::new_err(format!("portal signature discovery failed: {e}"))
        })?;
        Ok(Self {
            conn: Some(conn),
            sig,
            session_path: None,
        })
    }

    /// Run CreateSession → SelectSources → Start → OpenPipeWireRemote.
    /// Blocks until the user answers the share dialog (or timeout).
    /// Returns (node_id, raw fd); the fd ownership passes to Python.
    fn start(
        &mut self,
        source_types: u32,
        cursor_mode: u32,
        timeout_secs: u64,
    ) -> PyResult<(i64, i32)> {
        self.start_inner(source_types, cursor_mode, timeout_secs)
            .map_err(PyRuntimeError::new_err)
    }

    /// Close the portal session (best effort) and drop the connection.
    fn close(&mut self) {
        if let (Some(conn), Some(path)) = (&self.conn, &self.session_path) {
            if let Ok(proxy) = Proxy::new(conn, BUS, path.as_str(), SESSION_IFACE) {
                let _ = proxy.call_method("Close", &());
            }
        }
        self.session_path = None;
        self.conn = None;
    }
}

impl PortalSession {
    fn start_inner(
        &mut self,
        source_types: u32,
        cursor_mode: u32,
        timeout_secs: u64,
    ) -> R<(i64, i32)> {
        let conn = self
            .conn
            .as_ref()
            .ok_or("portal session already closed")?
            .clone();
        let sc = Proxy::new(&conn, BUS, OBJ, SCREEN_CAST).map_err(|e| e.to_string())?;

        // -- CreateSession --
        let opts = options_dict(vec![(
            "session_handle_token",
            Value::Str(Str::from(castmane_core::portal::new_token("castmane"))),
        )]);
        let req: String = {
            let msg = sc
                .call_method("CreateSession", &opts)
                .map_err(|e| e.to_string())?;
            let body = msg.body();
            let path: OwnedObjectPath = body.deserialize().map_err(|e| e.to_string())?;
            path.to_string()
        };
        let (code, results) = await_response(&conn, &req, Duration::from_secs(30))?;
        if code != 0 {
            return Err("portal session was rejected".into());
        }
        let session = result_object_path(&results, "session_handle")?;
        let session_path_owned =
            OwnedObjectPath::try_from(session.as_str()).map_err(|e| e.to_string())?;
        let session_val = Value::ObjectPath(session_path_owned.into());

        // -- SelectSources --
        let opts = options_dict(vec![
            ("types", Value::U32(source_types)),
            ("multiple", Value::Bool(false)),
            ("cursor_mode", Value::U32(cursor_mode)),
            (
                "handle_token",
                Value::Str(Str::from(castmane_core::portal::new_token("castmane"))),
            ),
        ]);
        let req: String = {
            let msg = match self.sig.get("SelectSources").map(|v| v.len()) {
                Some(2) => sc
                    .call_method("SelectSources", &(session_val.clone(), opts.clone()))
                    .map_err(|e| e.to_string())?,
                _ => sc
                    .call_method("SelectSources", &(session_val.clone(), opts))
                    .map_err(|e| e.to_string())?,
            };
            let body = msg.body();
            let path: OwnedObjectPath = body.deserialize().map_err(|e| e.to_string())?;
            path.to_string()
        };
        let (code, _) = await_response(&conn, &req, Duration::from_secs(30))?;
        if code != 0 {
            return Err("source selection was rejected".into());
        }

        // -- Start (user dialog) with broker-discovered arg order --
        let opts = options_dict(vec![(
            "handle_token",
            Value::Str(Str::from(castmane_core::portal::new_token("castmane"))),
        )]);
        let start_opts = Value::Dict(opts.into());
        let sig_names: Vec<String> = self
            .sig
            .get("Start")
            .map(|v| v.iter().map(|(n, _)| n.clone()).collect())
            .unwrap_or_default();
        let value_for = |name: &str, start_opts: &Value<'static>| -> R<Value<'static>> {
            match name {
                "session_handle" => Ok(session_val.clone()),
                "parent_window" => Ok(Value::Str(Str::from(""))),
                "options" => Ok(start_opts.clone()),
                other => err(format!("unsupported Start arg {other}")),
            }
        };
        let mut start_values: Vec<Value<'static>> = Vec::new();
        for name in &sig_names {
            start_values.push(value_for(name, &start_opts)?);
        }
        let msg = match start_values.len() {
            3 => sc.call_method(
                "Start",
                &(
                    start_values[0].clone(),
                    start_values[1].clone(),
                    start_values[2].clone(),
                ),
            ),
            2 => sc.call_method("Start", &(start_values[0].clone(), start_values[1].clone())),
            _ => {
                return err(format!(
                    "unsupported Start signature arity {}",
                    start_values.len()
                ))
            }
        }
        .map_err(|e| e.to_string())?;
        let req: String = {
            let body = msg.body();
            let path: OwnedObjectPath = body.deserialize().map_err(|e| e.to_string())?;
            path.to_string()
        };
        let (code, results) =
            await_response(&conn, &req, Duration::from_secs(timeout_secs.max(1)))?;
        if code == 1 {
            return Err("user cancelled screen sharing".into());
        }
        if code != 0 {
            return Err(format!("portal Start failed (code={code})"));
        }
        let node = stream_node_id(&results)?;
        self.session_path = Some(session.clone());

        // -- OpenPipeWireRemote -> fd --
        let empty: HashMap<String, Value<'_>> = HashMap::new();
        let msg = match self.sig.get("OpenPipeWireRemote").map(|v| v.len()) {
            Some(2) => sc
                .call_method("OpenPipeWireRemote", &(session_val, empty))
                .map_err(|e| e.to_string())?,
            _ => sc
                .call_method("OpenPipeWireRemote", &(session_val, empty))
                .map_err(|e| e.to_string())?,
        };
        let fd: OwnedFd = msg.body().deserialize().map_err(|e| e.to_string())?;
        use std::os::fd::AsRawFd;
        let raw = fd.as_raw_fd();
        std::mem::forget(fd); // ownership of the raw fd passes to Python
        Ok((node, raw))
    }
}
