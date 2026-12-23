//! Local HTTP server that powers the CRONOWEB remote screen.
//!
//! The original listens on port 1914 and answers
//! `/comandos/?comando=crono&token=2414` with a JSON timer payload; the bundled
//! `Public/index.html` polls it once per second. This module reproduces that
//! contract (plus `/comandos/?comando=lista` and `comando=foto`) with a tiny
//! dependency-free server.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::countdown::{AssignmentView, CountdownSnapshot};

#[derive(Clone)]
pub struct RemoteState {
    pub snapshot: Arc<Mutex<CountdownSnapshot>>,
    pub list: Arc<Mutex<Vec<AssignmentView>>>,
    pub photo: Arc<Mutex<String>>,
}

impl RemoteState {
    pub fn new() -> Self {
        Self {
            snapshot: Arc::new(Mutex::new(CountdownSnapshot::idle())),
            list: Arc::new(Mutex::new(Vec::new())),
            photo: Arc::new(Mutex::new(String::new())),
        }
    }
}

impl Default for RemoteState {
    fn default() -> Self {
        Self::new()
    }
}

pub struct RemoteHandle {
    pub port: u16,
    shutdown: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl RemoteHandle {
    pub fn stop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for RemoteHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Start the server. Bind to `0.0.0.0` so phones on the LAN can reach it.
pub fn spawn(state: RemoteState, port: u16, token: String) -> std::io::Result<RemoteHandle> {
    let listener = TcpListener::bind(("0.0.0.0", port))?;
    listener.set_nonblocking(true)?;
    let actual_port = listener.local_addr()?.port();
    let shutdown = Arc::new(AtomicBool::new(false));
    let stop = shutdown.clone();
    let join = thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _addr)) => {
                    let st = state.clone();
                    let tok = token.clone();
                    thread::spawn(move || {
                        let _ = handle(stream, &st, &tok);
                    });
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(50));
                }
                Err(_) => thread::sleep(Duration::from_millis(200)),
            }
        }
    });
    Ok(RemoteHandle {
        port: actual_port,
        shutdown,
        join: Some(join),
    })
}

/// Convenience for UIs: `http://<lan-ip>:1914/`.
pub fn local_url(port: u16) -> String {
    format!("http://localhost:{port}/")
}

fn handle(mut stream: TcpStream, state: &RemoteState, token: &str) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf)?;
    let request = String::from_utf8_lossy(&buf[..n]);
    let first = request.lines().next().unwrap_or_default();
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        return respond(&mut stream, 405, "text/plain", b"Method Not Allowed");
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let param = |name: &str| -> Option<String> {
        query.split('&').find_map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (k == name).then(|| urldecode(v))
        })
    };

    match path {
        "/" | "/index.html" => {
            let html = PAGE.replace("__TOKEN__", token);
            respond(
                &mut stream,
                200,
                "text/html; charset=utf-8",
                html.as_bytes(),
            )
        }
        "/health" => respond(&mut stream, 200, "text/plain", b"ok"),
        "/comandos/" | "/comandos" => {
            if param("token").as_deref() != Some(token) {
                return respond(
                    &mut stream,
                    403,
                    "application/json",
                    br#"{"error":"token"}"#,
                );
            }
            let comando = param("comando").unwrap_or_else(|| "crono".into());
            match comando.as_str() {
                "crono" => {
                    let snap = state.snapshot.lock().unwrap().clone();
                    let body = serde_json::to_vec(&snap).unwrap_or_default();
                    respond(&mut stream, 200, "application/json", &body)
                }
                "lista" => {
                    let list = state.list.lock().unwrap().clone();
                    let body = serde_json::to_vec(&list).unwrap_or_default();
                    respond(&mut stream, 200, "application/json", &body)
                }
                "foto" => {
                    let photo = state.photo.lock().unwrap().clone();
                    let body = serde_json::json!({ "I": photo }).to_string();
                    respond(&mut stream, 200, "application/json", body.as_bytes())
                }
                _ => respond(
                    &mut stream,
                    404,
                    "application/json",
                    br#"{"error":"comando"}"#,
                ),
            }
        }
        _ => respond(&mut stream, 404, "text/plain", b"Not Found"),
    }
}

fn respond(
    stream: &mut TcpStream,
    code: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let reason = match code {
        200 => "OK",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "OK",
    };
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn urldecode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = &input[i + 1..i + 3];
                match u8::from_str_radix(hex, 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

const PAGE: &str = r##"<!DOCTYPE html>
<html lang="es">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>CRONOWEB</title>
<style>
  :root { color-scheme: dark; }
  * { box-sizing: border-box; }
  body { margin:0; min-height:100vh; background:#0b0b0f; color:#f5f5f7;
         font-family: ui-sans-serif, system-ui, "Segoe UI", sans-serif;
         display:flex; flex-direction:column; align-items:center; justify-content:center; gap:1.5rem; }
  .clock { font-size: clamp(4rem, 22vw, 16rem); font-weight:800; letter-spacing:-.04em;
           font-variant-numeric: tabular-nums; line-height:1; }
  .meta { display:flex; gap:2rem; align-items:center; font-size:1.25rem; opacity:.8; }
  .offset { padding:.35rem .9rem; border-radius:999px; background:#1c1c24; font-variant-numeric:tabular-nums; }
  .name { max-width: 90vw; text-align:center; font-size:1.5rem; opacity:.9; }
  .dot { width:.6rem; height:.6rem; border-radius:50%; background:#7c5cff; }
</style>
</head>
<body>
  <div class="name" id="name">CRONOWEB</div>
  <div class="clock" id="clock">--:--</div>
  <div class="meta">
    <span class="offset" id="offset">-00:00</span>
    <span class="dot"></span>
    <span id="hora">--:--</span>
  </div>
<script>
const TOKEN = "__TOKEN__";
const base = `http://${location.hostname}:${location.port}/comandos/?token=${TOKEN}`;
const isCounsel = new Set([2]);
async function tick() {
  try {
    const r = await fetch(`${base}&comando=crono`, { cache: "no-store" });
    const d = await r.json();
    const clock = document.getElementById("clock");
    clock.textContent = d.C;
    clock.style.color = d.C1;
    clock.style.background = d.C2;
    document.getElementById("offset").textContent = d.D;
    document.getElementById("offset").style.background = d.D.startsWith("-") ? "#14532d" : "#7f1d1d";
    document.getElementById("hora").textContent = d.H;
    document.getElementById("name").textContent = d.currentName || (isCounsel.has(d.P) ? "Consejo" : "CRONOWEB");
  } catch (e) { /* keep last frame */ }
}
tick();
setInterval(tick, 1000);
</script>
</body>
</html>"##;

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;

    #[test]
    fn serves_crono_json() {
        let state = RemoteState::new();
        {
            let mut snap = state.snapshot.lock().unwrap();
            snap.c = "04:59".into();
            snap.cs = 0;
        }
        let server = spawn(state, 0, "test-token".into()).unwrap();
        let addr: SocketAddr = ([127, 0, 0, 1], server.port).into();
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .write_all(b"GET /comandos/?comando=crono&token=test-token HTTP/1.1\r\nHost: x\r\n\r\n")
            .unwrap();
        let mut out = String::new();
        stream.read_to_string(&mut out).unwrap();
        assert!(out.contains("200 OK"));
        assert!(out.contains("\"C\":\"04:59\""));
    }

    #[test]
    fn rejects_bad_token() {
        let server = spawn(RemoteState::new(), 0, "right".into()).unwrap();
        let addr: SocketAddr = ([127, 0, 0, 1], server.port).into();
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .write_all(b"GET /comandos/?comando=crono&token=wrong HTTP/1.1\r\n\r\n")
            .unwrap();
        let mut out = String::new();
        stream.read_to_string(&mut out).unwrap();
        assert!(out.contains("403"));
    }
}
