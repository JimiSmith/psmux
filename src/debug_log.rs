//! Centralized debug logging for psmux.
//!
//! All logs write to `~/.psmux/` and are gated by environment variables.
//! Nothing is stored in the repo or source tree — only in the user's
//! home directory under `.psmux/`.
//!
//! ## Environment Variables
//!
//! | Variable               | Log file                          | Description                          |
//! |------------------------|-----------------------------------|--------------------------------------|
//! | `PSMUX_CLIENT_DEBUG=1` | `~/.psmux/client_debug.log`       | Client TUI rendering, draw, status   |
//! | `PSMUX_STYLE_DEBUG=1`  | `~/.psmux/style_debug.log`        | Style/theme parsing, inline styles   |/// | `PSMUX_INPUT_DEBUG=1`  | `~/.psmux/input_debug.log`        | Every crossterm event + console mode |//! | `PSMUX_MOUSE_DEBUG=1`  | `~/.psmux/mouse_debug.log`        | Mouse injection (existing)           |
//! | `PSMUX_SSH_DEBUG=1`    | `~/.psmux/ssh_input.log`          | SSH input handling (existing)        |
//! | `PSMUX_LATENCY_LOG=1`  | `~/.psmux/latency.log`            | Keypress-to-render latency (existing)|
//! | `PSMUX_SESSION_DEBUG=1`| `~/.psmux/session_debug.log`      | Session-registry stale-port cleanup  |
//! | `PSMUX_PANE_DEBUG=1`   | `~/.psmux/pane_debug.log`         | Warm-pane (spare shell) lifecycle, ConPTY passthrough, reader-thread EOF (#450) |
//!
//! All loggers are:
//! - **Off by default** — zero overhead when disabled (one atomic load per call)
//! - **Capped** — auto-stop after N entries to prevent disk fill
//! - **Thread-safe** — use `LazyLock<Mutex<Option<File>>>`
//! - **Timestamped** — `[HH:MM:SS.mmm]` prefix on every line
//! - **Truncated on startup** — fresh log each session (no stale data)

use std::io::Write;
use std::sync::{LazyLock, Mutex};
use std::sync::atomic::{AtomicU32, Ordering};

/// Resolve the psmux data directory (`~/.psmux/`).
fn psmux_dir() -> String {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default();
    format!("{}/.psmux", home)
}

/// Open a log file in the psmux data directory, creating the directory if needed.
/// Returns `None` if the file cannot be created.
fn open_log(filename: &str) -> Option<std::fs::File> {
    let dir = psmux_dir();
    let _ = std::fs::create_dir_all(&dir);
    std::fs::OpenOptions::new()
        .create(true)
        .truncate(true) // fresh log each session
        .write(true)
        .open(format!("{}/{}", dir, filename))
        .ok()
}

/// Check if an env var is set to a truthy value ("1" or "true").
fn env_enabled(var: &str) -> bool {
    std::env::var(var).map_or(false, |v| v == "1" || v.eq_ignore_ascii_case("true"))
}

// ─── Client debug log ───────────────────────────────────────────────────────

/// Client debug log file, gated by `PSMUX_CLIENT_DEBUG=1`.
/// Covers: frame receive, JSON parse, draw lifecycle, status bar rendering.
static CLIENT_LOG: LazyLock<Mutex<Option<std::fs::File>>> = LazyLock::new(|| {
    if !env_enabled("PSMUX_CLIENT_DEBUG") { return Mutex::new(None); }
    Mutex::new(open_log("client_debug.log"))
});

static CLIENT_LOG_COUNT: AtomicU32 = AtomicU32::new(0);

/// Maximum log entries per session to prevent disk fill.
const CLIENT_LOG_CAP: u32 = 5000;

/// Log a client debug message. No-op unless `PSMUX_CLIENT_DEBUG=1`.
///
/// # Arguments
/// * `component` — short tag like `"frame"`, `"draw"`, `"status"`, `"parse"`
/// * `msg` — the log message (should not contain newlines)
pub fn client_log(component: &str, msg: &str) {
    let n = CLIENT_LOG_COUNT.fetch_add(1, Ordering::Relaxed);
    if n >= CLIENT_LOG_CAP {
        if n == CLIENT_LOG_CAP {
            // Log one final "cap reached" message
            if let Ok(mut guard) = CLIENT_LOG.lock() {
                if let Some(ref mut f) = *guard {
                    let _ = writeln!(f, "[{}][log] --- log cap reached ({} entries), further logging suppressed ---",
                        chrono::Local::now().format("%H:%M:%S%.3f"), CLIENT_LOG_CAP);
                    let _ = f.flush();
                }
            }
        }
        return;
    }
    if let Ok(mut guard) = CLIENT_LOG.lock() {
        if let Some(ref mut f) = *guard {
            let _ = writeln!(f, "[{}][{}] {}",
                chrono::Local::now().format("%H:%M:%S%.3f"), component, msg);
            let _ = f.flush();
        }
    }
}

/// Returns `true` if client debug logging is active.
pub fn client_log_enabled() -> bool {
    CLIENT_LOG.lock().ok().map_or(false, |g| g.is_some())
}

// ─── Style debug log ────────────────────────────────────────────────────────

/// Style/theme parsing debug log, gated by `PSMUX_STYLE_DEBUG=1`.
/// Covers: inline style parsing, unclosed directives, color mapping.
static STYLE_LOG: LazyLock<Mutex<Option<std::fs::File>>> = LazyLock::new(|| {
    if !env_enabled("PSMUX_STYLE_DEBUG") { return Mutex::new(None); }
    Mutex::new(open_log("style_debug.log"))
});

static STYLE_LOG_COUNT: AtomicU32 = AtomicU32::new(0);
const STYLE_LOG_CAP: u32 = 2000;

/// Log a style debug message. No-op unless `PSMUX_STYLE_DEBUG=1`.
pub fn style_log(component: &str, msg: &str) {
    let n = STYLE_LOG_COUNT.fetch_add(1, Ordering::Relaxed);
    if n >= STYLE_LOG_CAP {
        if n == STYLE_LOG_CAP {
            if let Ok(mut guard) = STYLE_LOG.lock() {
                if let Some(ref mut f) = *guard {
                    let _ = writeln!(f, "[{}][log] --- log cap reached ---",
                        chrono::Local::now().format("%H:%M:%S%.3f"));
                    let _ = f.flush();
                }
            }
        }
        return;
    }
    if let Ok(mut guard) = STYLE_LOG.lock() {
        if let Some(ref mut f) = *guard {
            let _ = writeln!(f, "[{}][{}] {}",
                chrono::Local::now().format("%H:%M:%S%.3f"), component, msg);
            let _ = f.flush();
        }
    }
}

/// Returns `true` if style debug logging is active.
pub fn style_log_enabled() -> bool {
    STYLE_LOG.lock().ok().map_or(false, |g| g.is_some())
}

// ─── Input debug log ────────────────────────────────────────────────────────

/// Input event debug log, gated by `PSMUX_INPUT_DEBUG=1`.
/// Traces every crossterm event + console input mode at startup.
static INPUT_LOG: LazyLock<Mutex<Option<std::fs::File>>> = LazyLock::new(|| {
    if !env_enabled("PSMUX_INPUT_DEBUG") { return Mutex::new(None); }
    Mutex::new(open_log("input_debug.log"))
});

static INPUT_LOG_COUNT: AtomicU32 = AtomicU32::new(0);
const INPUT_LOG_CAP: u32 = 10000;

/// Log an input debug message. No-op unless `PSMUX_INPUT_DEBUG=1`.
pub fn input_log(component: &str, msg: &str) {
    let n = INPUT_LOG_COUNT.fetch_add(1, Ordering::Relaxed);
    if n >= INPUT_LOG_CAP {
        if n == INPUT_LOG_CAP {
            if let Ok(mut guard) = INPUT_LOG.lock() {
                if let Some(ref mut f) = *guard {
                    let _ = writeln!(f, "[{}][log] --- log cap reached ---",
                        chrono::Local::now().format("%H:%M:%S%.3f"));
                    let _ = f.flush();
                }
            }
        }
        return;
    }
    if let Ok(mut guard) = INPUT_LOG.lock() {
        if let Some(ref mut f) = *guard {
            let _ = writeln!(f, "[{}][{}] {}",
                chrono::Local::now().format("%H:%M:%S%.3f"), component, msg);
            let _ = f.flush();
        }
    }
}

/// Returns `true` if input debug logging is active.
pub fn input_log_enabled() -> bool {
    INPUT_LOG.lock().ok().map_or(false, |g| g.is_some())
}

// ─── Server debug log ───────────────────────────────────────────────────────

/// Server debug log, gated by `PSMUX_SERVER_DEBUG=1`.
/// Traces active_idx changes, command dispatch, etc.
static SERVER_LOG: LazyLock<Mutex<Option<std::fs::File>>> = LazyLock::new(|| {
    if !env_enabled("PSMUX_SERVER_DEBUG") { return Mutex::new(None); }
    Mutex::new(open_log("server_debug.log"))
});

static SERVER_LOG_COUNT: AtomicU32 = AtomicU32::new(0);
const SERVER_LOG_CAP: u32 = 10000;

/// Log a server debug message. No-op unless `PSMUX_SERVER_DEBUG=1`.
pub fn server_log(component: &str, msg: &str) {
    let n = SERVER_LOG_COUNT.fetch_add(1, Ordering::Relaxed);
    if n >= SERVER_LOG_CAP {
        if n == SERVER_LOG_CAP {
            if let Ok(mut guard) = SERVER_LOG.lock() {
                if let Some(ref mut f) = *guard {
                    let _ = writeln!(f, "[{}][log] --- log cap reached ---",
                        chrono::Local::now().format("%H:%M:%S%.3f"));
                    let _ = f.flush();
                }
            }
        }
        return;
    }
    if let Ok(mut guard) = SERVER_LOG.lock() {
        if let Some(ref mut f) = *guard {
            let _ = writeln!(f, "[{}][{}] {}",
                chrono::Local::now().format("%H:%M:%S%.3f"), component, msg);
            let _ = f.flush();
        }
    }
}

/// Returns `true` if server debug logging is active.
pub fn server_log_enabled() -> bool {
    SERVER_LOG.lock().ok().map_or(false, |g| g.is_some())
}

// ─── Session-registry debug log ─────────────────────────────────────────────

/// Session-registry lifecycle log, gated by `PSMUX_SESSION_DEBUG=1`.
/// Covers stale-port cleanup decisions: boot-time reaps, auth-rejected
/// (reused-port) reaps, unparseable port files, and live/inconclusive
/// probe verdicts — exactly the path that decided whether a session shows
/// up as a `(not responding)` zombie.
///
/// Unlike the other loggers this **appends** rather than truncates, because
/// registry cleanup runs in many short-lived CLI processes (every `psmux`
/// invocation calls it at startup); truncating on open would clobber the
/// log before it could be read.
static SESSION_LOG: LazyLock<Mutex<Option<std::fs::File>>> = LazyLock::new(|| {
    if !env_enabled("PSMUX_SESSION_DEBUG") { return Mutex::new(None); }
    let dir = psmux_dir();
    let _ = std::fs::create_dir_all(&dir);
    let f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(format!("{}/session_debug.log", dir))
        .ok();
    Mutex::new(f)
});

static SESSION_LOG_COUNT: AtomicU32 = AtomicU32::new(0);
const SESSION_LOG_CAP: u32 = 5000;

/// Log a session-registry message. No-op unless `PSMUX_SESSION_DEBUG=1`.
pub fn session_log(component: &str, msg: &str) {
    let n = SESSION_LOG_COUNT.fetch_add(1, Ordering::Relaxed);
    if n >= SESSION_LOG_CAP {
        if n == SESSION_LOG_CAP {
            if let Ok(mut guard) = SESSION_LOG.lock() {
                if let Some(ref mut f) = *guard {
                    let _ = writeln!(f, "[{}][log] --- log cap reached ---",
                        chrono::Local::now().format("%H:%M:%S%.3f"));
                    let _ = f.flush();
                }
            }
        }
        return;
    }
    if let Ok(mut guard) = SESSION_LOG.lock() {
        if let Some(ref mut f) = *guard {
            let _ = writeln!(f, "[{}][{}] {}",
                chrono::Local::now().format("%H:%M:%S%.3f"), component, msg);
            let _ = f.flush();
        }
    }
}

/// Returns `true` if session-registry debug logging is active.
pub fn session_log_enabled() -> bool {
    SESSION_LOG.lock().ok().map_or(false, |g| g.is_some())
}

// ─── Pane / warm-pane lifecycle debug log (#450) ───────────────────────────

/// Warm-pane (spare shell) lifecycle log, gated by `PSMUX_PANE_DEBUG=1`.
/// Covers: spare spawn/transplant/death (exit code + dying output), the
/// ConPTY resize probe, reader-thread EOF/read errors, and — via the
/// `log`-crate bridge below — the portable-pty crate's ConPTY passthrough
/// decisions and CreateProcessW fallbacks.
///
/// Appends rather than truncates: the spare dies sporadically across server
/// restarts while reproducing #450, and a truncate-on-open would clobber the
/// evidence from the previous run.
static PANE_LOG: LazyLock<Mutex<Option<std::fs::File>>> = LazyLock::new(|| {
    if !env_enabled("PSMUX_PANE_DEBUG") { return Mutex::new(None); }
    let dir = psmux_dir();
    let _ = std::fs::create_dir_all(&dir);
    let f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(format!("{}/pane_debug.log", dir))
        .ok();
    Mutex::new(f)
});

static PANE_LOG_COUNT: AtomicU32 = AtomicU32::new(0);
// Generous cap: the console-borrow dance lines fire per mouse event
// (60fps-throttled) and would exhaust a smaller budget mid-repro.
const PANE_LOG_CAP: u32 = 100000;

/// Log a pane-lifecycle message. No-op unless `PSMUX_PANE_DEBUG=1`.
/// The pid is included because both the server and short-lived CLI
/// processes append to the same file.
pub fn pane_log(component: &str, msg: &str) {
    let n = PANE_LOG_COUNT.fetch_add(1, Ordering::Relaxed);
    if n >= PANE_LOG_CAP {
        if n == PANE_LOG_CAP {
            if let Ok(mut guard) = PANE_LOG.lock() {
                if let Some(ref mut f) = *guard {
                    let _ = writeln!(f, "[{}][log] --- log cap reached ---",
                        chrono::Local::now().format("%H:%M:%S%.3f"));
                    let _ = f.flush();
                }
            }
        }
        return;
    }
    if let Ok(mut guard) = PANE_LOG.lock() {
        if let Some(ref mut f) = *guard {
            let _ = writeln!(f, "[{}][pid {}][{}] {}",
                chrono::Local::now().format("%H:%M:%S%.3f"), std::process::id(), component, msg);
            let _ = f.flush();
        }
    }
}

/// Returns `true` if pane-lifecycle debug logging is active.
pub fn pane_log_enabled() -> bool {
    PANE_LOG.lock().ok().map_or(false, |g| g.is_some())
}

/// Render the tail of a pane's raw-output ring buffer as an escaped,
/// single-line string for logging. This is the shell's dying words when a
/// spare dies in the pool — e.g. the pwsh FailFast dump from #450 that is
/// otherwise visible for only a fraction of a second.
pub fn ring_tail(ring: &Mutex<std::collections::VecDeque<u8>>, max_bytes: usize) -> String {
    let bytes: Vec<u8> = match ring.lock() {
        Ok(r) => {
            let skip = r.len().saturating_sub(max_bytes);
            r.iter().skip(skip).copied().collect()
        }
        Err(_) => return "<output ring lock poisoned>".into(),
    };
    if bytes.is_empty() {
        return "<no output>".into();
    }
    String::from_utf8_lossy(&bytes).escape_debug().to_string()
}

/// #450: pane_id -> conhost pid, captured at spawn while the shell is alive
/// (the query fails once the shell exits, so it cannot be made at death).
/// Consulted when a pane dies or its reader hits EOF, to record whether the
/// conhost serving that ConPTY is still alive.  Only populated while
/// PSMUX_PANE_DEBUG=1; entries for panes that close without dying are left
/// behind, bounded by pane churn (a few bytes each) — acceptable for a
/// diagnostic session.
static CONHOST_PIDS: LazyLock<Mutex<std::collections::HashMap<usize, u32>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));

/// Record the conhost pid serving a pane's ConPTY.
pub fn note_conhost(pane_id: usize, conhost_pid: u32) {
    if let Ok(mut m) = CONHOST_PIDS.lock() { m.insert(pane_id, conhost_pid); }
}

/// Look up (without removing) the conhost pid for a pane.
pub fn peek_conhost(pane_id: usize) -> Option<u32> {
    CONHOST_PIDS.lock().ok().and_then(|m| m.get(&pane_id).copied())
}

/// Remove and return the conhost pid for a pane (terminal use at reap).
pub fn take_conhost(pane_id: usize) -> Option<u32> {
    CONHOST_PIDS.lock().ok().and_then(|mut m| m.remove(&pane_id))
}

/// Bridge `log`-crate records (emitted by the portable-pty crate around
/// ConPTY creation: passthrough mode selection, CreateProcessW fallback)
/// into `pane_debug.log`. Without this, those records are discarded — no
/// other logger is ever installed.
struct PaneLogBridge;

impl log::Log for PaneLogBridge {
    fn enabled(&self, _metadata: &log::Metadata) -> bool { true }
    fn log(&self, record: &log::Record) {
        pane_log(record.target(), &format!("[{}] {}", record.level(), record.args()));
    }
    fn flush(&self) {}
}

static PANE_LOG_BRIDGE: PaneLogBridge = PaneLogBridge;

/// Install the `log`-crate bridge when `PSMUX_PANE_DEBUG=1`. Call once at
/// process start; a no-op otherwise.
pub fn init_rust_log_bridge() {
    if env_enabled("PSMUX_PANE_DEBUG") && log::set_logger(&PANE_LOG_BRIDGE).is_ok() {
        log::set_max_level(log::LevelFilter::Debug);
    }
}
