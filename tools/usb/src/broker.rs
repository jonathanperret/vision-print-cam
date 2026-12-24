//! The broker: a small server that runs as root and passes SCSI commands to the camera for whoever connects to its socket
//! (run/camusb.sock, readable and writable by the user who ran sudo, nobody else). One JSON object a line:
//! {"op": ..., "args": {...}} one way, {"result": ...} or {"error": kind, "message": ...} the other.
use crate::error::{Error, Kind, Result};
use crate::scsi::Backend;
use crate::signal;
use crate::time::stamp;
use serde_json::{Map, Value, json};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::Duration;

/// The longest request: 64 KB of data in hex and its wrapping. A longer line is not a client of ours.
const LONGEST: usize = 0x40000;

/// Gives a file made under sudo to the user who ran it.
pub fn give_back(path: &Path) {
    let id = |name| std::env::var(name).ok()?.parse::<u32>().ok();
    if let (Some(uid), Some(gid)) = (id("SUDO_UID"), id("SUDO_GID")) {
        let _ = std::os::unix::fs::chown(path, Some(uid), Some(gid));
    }
}
pub fn is_root() -> bool {
    // SAFETY: no arguments, cannot fail.
    unsafe { libc::geteuid() == 0 }
}

struct Lines {
    stream: UnixStream,
    pending: Vec<u8>,
}
impl Lines {
    /// The next line, or None when the client is gone or `stop` says so.
    fn next(&mut self, stop: &dyn Fn() -> bool) -> Option<Vec<u8>> {
        let mut searched = 0;
        loop {
            if let Some(end) = self.pending[searched..].iter().position(|&b| b == b'\n') {
                return Some(self.pending.drain(..=searched + end).collect());
            }
            searched = self.pending.len();
            if searched > LONGEST {
                return None;
            }
            let mut part = [0; 0x4000];
            match self.stream.read(&mut part) {
                Ok(0) => return None,
                Ok(n) => self.pending.extend(&part[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
                Err(_) => return None,
            }
            if stop() {
                return None;
            }
        }
    }
}

fn answer(backend: &mut dyn Backend, line: &[u8], counts: &mut Map<String, Value>) -> Value {
    let bad = |why: String| json!({"error": "Error", "message": format!("bad request: {why}")});
    let request: Value = match serde_json::from_slice(line) {
        Ok(request) => request,
        Err(why) => return bad(why.to_string()),
    };
    let Some(op) = request["op"].as_str() else { return bad("no op".into()) };
    let args = request.get("args").cloned().unwrap_or(json!({}));
    let kind = args["kind"].as_str().unwrap_or("").to_string();
    match backend.call(op, args) {
        Ok(result) => {
            let count = counts.get(op).and_then(Value::as_u64).unwrap_or(0) + 1;
            counts.insert(op.into(), json!(count));
            if op == "select" || op == "claim" {
                println!("{} {op} {kind}: {result}", stamp());
            }
            json!({"result": result})
        }
        Err(why) => json!({"error": format!("{:?}", why.kind), "message": why.message}),
    }
}

/// Serves one client at a time until `stop`; releases the camera when a client goes away.
pub fn serve(backend: &mut dyn Backend, path: &Path, stop: &dyn Fn() -> bool) -> std::result::Result<(), String> {
    let failed = |what: &str, why: std::io::Error| format!("{what} {}: {why}", path.display());
    let folder = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(folder).map_err(|e| failed("cannot make the folder of", e))?;
    if path.exists() {
        if UnixStream::connect(path).is_ok() {
            return Err(format!("a broker is already running on {}", path.display()));
        }
        std::fs::remove_file(path).map_err(|e| failed("cannot replace", e))?;
    }
    // SAFETY: umask has no memory effects; this process has no other thread making files.
    let mask = unsafe { libc::umask(0o177) };
    let server = UnixListener::bind(path);
    unsafe { libc::umask(mask) };
    let server = server.map_err(|e| failed("cannot listen on", e))?;
    give_back(path);
    give_back(folder);
    server.set_nonblocking(true).map_err(|e| failed("cannot listen on", e))?;
    if !is_root() {
        println!("warning: not running as root; macOS will refuse to hand over the camera");
    }
    println!("{} camera USB broker listening on {}; Ctrl-C to stop", stamp(), path.display());
    let mine = inode(path);
    while !stop() {
        let stream = match server.accept() {
            Ok((stream, _)) => stream,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
        };
        // macOS passes the listener's non-blocking mode on
        if stream.set_nonblocking(false).is_err() || stream.set_read_timeout(Some(Duration::from_millis(200))).is_err() {
            continue;
        }
        println!("{} client connected", stamp());
        let (mut lines, mut counts) = (Lines { stream, pending: Vec::new() }, Map::new());
        while let Some(line) = lines.next(stop) {
            let reply = format!("{}\n", answer(backend, &line, &mut counts));
            if lines.stream.write_all(reply.as_bytes()).is_err() {
                break;
            }
        }
        let _ = backend.call("release", json!({}));
        println!("{} client gone, camera released; operations: {}", stamp(), Value::Object(counts));
    }
    let _ = backend.call("release", json!({}));
    if inode(path) == mine {
        let _ = std::fs::remove_file(path);
    }
    println!("{} broker stopped", stamp());
    Ok(())
}
fn inode(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path).ok().map(|m| m.ino())
}
pub fn main(host: &crate::Host, args: &[String]) -> crate::Outcome {
    if !args.is_empty() {
        return Err("broker takes no arguments; run it as root and leave it running, Ctrl-C to stop".into());
    }
    signal::catch();
    let mut backend = crate::scsi::Direct::new((host.bus)().map_err(|e| e.to_string())?);
    serve(&mut backend, &host.run.join("camusb.sock"), &signal::stopped)?;
    Ok(0)
}

/// The same operations through the broker's socket.
pub struct Client(Lines);
impl Client {
    pub fn connect(path: &Path) -> std::io::Result<Client> {
        Ok(Client(Lines { stream: UnixStream::connect(path)?, pending: Vec::new() }))
    }
}
impl Backend for Client {
    fn call(&mut self, op: &str, args: Value) -> Result<Value> {
        let gone = || Error::usb("the broker closed the connection");
        self.0.stream.write_all(format!("{}\n", json!({"op": op, "args": args})).as_bytes()).map_err(|_| gone())?;
        let line = self.0.next(&|| false).ok_or_else(gone)?;
        let mut reply: Value = serde_json::from_slice(&line).map_err(|e| Error::new(format!("the broker's reply: {e}")))?;
        if let Some(kind) = reply["error"].as_str() {
            return Err(Error { kind: Kind::from_name(kind), message: reply["message"].as_str().unwrap_or("").into() });
        }
        Ok(reply["result"].take())
    }
}
