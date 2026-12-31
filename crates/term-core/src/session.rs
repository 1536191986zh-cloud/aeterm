use anyhow::{anyhow, Context, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use tracing::{debug, error, warn};
use uuid::Uuid;
use windows_sys::Win32::Foundation::{CloseHandle, FALSE, HANDLE, STILL_ACTIVE};
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Console::{
    ClosePseudoConsole, CreatePseudoConsole, ResizePseudoConsole, COORD, HPCON,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, GetExitCodeProcess,
    InitializeProcThreadAttributeList, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject, CREATE_UNICODE_ENVIRONMENT, EXTENDED_STARTUPINFO_PRESENT, INFINITE,
    PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, STARTF_USESTDHANDLES,
    STARTUPINFOEXW,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionId(pub Uuid);

impl SessionId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for SessionId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for SessionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub shell: String,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
}

impl SessionConfig {
    pub fn new(shell: impl Into<String>, cols: u16, rows: u16) -> Self {
        Self {
            shell: shell.into(),
            args: Vec::new(),
            cwd: None,
            env: Vec::new(),
            cols: cols.max(2),
            rows: rows.max(2),
        }
    }
}

#[derive(Debug, Clone)]
pub enum SessionEvent {
    Output(Vec<u8>),
    Exited(Option<i32>),
    Error(String),
}

pub type SessionEventCallback = Arc<dyn Fn(SessionId, SessionEvent) + Send + Sync + 'static>;

/// Abstract PTY session provider so V0.1 local ConPTY can later evolve into a
/// persistent background daemon without changing UI or terminal state layers.
pub trait SessionProvider: Send + Sync {
    fn spawn(&self, id: SessionId, config: SessionConfig, on_event: SessionEventCallback) -> Result<()>;
    fn write(&self, id: SessionId, data: &[u8]) -> Result<()>;
    fn resize(&self, id: SessionId, cols: u16, rows: u16) -> Result<()>;
    fn kill(&self, id: SessionId) -> Result<()>;
    fn is_alive(&self, id: SessionId) -> bool;
}

/// Owned wrapper around Win32 `HANDLE` stored as `isize` for `Send + Sync`.
#[derive(Debug)]
struct SendHandle(isize);

impl SendHandle {
    fn raw(&self) -> HANDLE {
        self.0 as HANDLE
    }

    fn is_valid(&self) -> bool {
        self.0 != 0 && self.0 != -1
    }
}

/// Owned wrapper around Win32 `HPCON`. Closing it must happen only once.
#[derive(Debug)]
struct SendHpcon(isize);

impl SendHpcon {
    fn raw(&self) -> HPCON {
        self.0 as HPCON
    }
}

struct ConPtyHandle {
    hpcon: Mutex<Option<SendHpcon>>,
    input_write: Mutex<Option<SendHandle>>,
    process: SendHandle,
    alive: Arc<AtomicBool>,
    closed: AtomicBool,
}

impl ConPtyHandle {
    fn close_pseudo_console(&self) {
        if let Some(hpcon) = self.hpcon.lock().take() {
            // SAFETY: hpcon is taken once under mutex and never used afterwards.
            unsafe {
                ClosePseudoConsole(hpcon.raw());
            }
        }
    }

    fn close_input_pipe(&self) {
        if let Some(handle) = self.input_write.lock().take() {
            if handle.is_valid() {
                unsafe {
                    CloseHandle(handle.raw());
                }
            }
        }
    }

    fn kill(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        self.alive.store(false, Ordering::SeqCst);
        // Terminate child process first, then close input pipe and HPCON so reader hits EOF.
        if self.process.is_valid() {
            unsafe {
                let mut code: u32 = 0;
                if GetExitCodeProcess(self.process.raw(), &mut code) != 0
                    && code == STILL_ACTIVE as u32
                {
                    let _ = TerminateProcess(self.process.raw(), 1);
                }
            }
        }
        self.close_input_pipe();
        self.close_pseudo_console();
    }
}

impl Drop for ConPtyHandle {
    fn drop(&mut self) {
        self.kill();
        if self.process.is_valid() {
            unsafe {
                CloseHandle(self.process.raw());
            }
        }
    }
}

#[derive(Default)]
pub struct LocalConPtyProvider {
    sessions: Mutex<HashMap<SessionId, Arc<ConPtyHandle>>>,
}

impl LocalConPtyProvider {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Drop for LocalConPtyProvider {
    fn drop(&mut self) {
        let handles: Vec<Arc<ConPtyHandle>> = self.sessions.lock().drain().map(|(_, h)| h).collect();
        for handle in handles {
            handle.kill();
        }
    }
}

impl SessionProvider for LocalConPtyProvider {
    fn spawn(
        &self,
        id: SessionId,
        config: SessionConfig,
        on_event: SessionEventCallback,
    ) -> Result<()> {
        let cols = config.cols.max(2) as i16;
        let rows = config.rows.max(2) as i16;

        let mut pty_in_read: HANDLE = std::ptr::null_mut();
        let mut pty_in_write: HANDLE = std::ptr::null_mut();
        let mut pty_out_read: HANDLE = std::ptr::null_mut();
        let mut pty_out_write: HANDLE = std::ptr::null_mut();

        // SAFETY: Output pointers are valid stack locals.
        unsafe {
            if CreatePipe(&mut pty_in_read, &mut pty_in_write, std::ptr::null(), 0) == FALSE {
                return Err(anyhow!(
                    "CreatePipe (input) failed: {}",
                    std::io::Error::last_os_error()
                ));
            }
            if CreatePipe(&mut pty_out_read, &mut pty_out_write, std::ptr::null(), 0) == FALSE {
                CloseHandle(pty_in_read);
                CloseHandle(pty_in_write);
                return Err(anyhow!(
                    "CreatePipe (output) failed: {}",
                    std::io::Error::last_os_error()
                ));
            }
        }

        let mut hpcon: HPCON = 0;
        let size = COORD { X: cols, Y: rows };
        let hr = unsafe { CreatePseudoConsole(size, pty_in_read, pty_out_write, 0, &mut hpcon) };

        // CRITICAL: Close slave ends immediately so host ReadFile observes EOF when child exits.
        unsafe {
            CloseHandle(pty_in_read);
            CloseHandle(pty_out_write);
        }

        if hr != 0 {
            unsafe {
                CloseHandle(pty_in_write);
                CloseHandle(pty_out_read);
            }
            return Err(anyhow!("CreatePseudoConsole failed with HRESULT 0x{hr:08X}"));
        }

        let mut attr_size: usize = 0;
        unsafe {
            InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut attr_size);
        }
        let mut attr_buf = vec![0u8; attr_size.max(8)];
        let attr_list = attr_buf.as_mut_ptr() as *mut std::ffi::c_void;

        let init_ok = unsafe { InitializeProcThreadAttributeList(attr_list, 1, 0, &mut attr_size) };
        if init_ok == FALSE {
            unsafe {
                ClosePseudoConsole(hpcon);
                CloseHandle(pty_in_write);
                CloseHandle(pty_out_read);
            }
            return Err(anyhow!(
                "InitializeProcThreadAttributeList failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        let update_ok = unsafe {
            UpdateProcThreadAttribute(
                attr_list,
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                hpcon as *const std::ffi::c_void,
                std::mem::size_of::<HPCON>(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        if update_ok == FALSE {
            unsafe {
                DeleteProcThreadAttributeList(attr_list);
                ClosePseudoConsole(hpcon);
                CloseHandle(pty_in_write);
                CloseHandle(pty_out_read);
            }
            return Err(anyhow!(
                "UpdateProcThreadAttribute failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        let mut cmdline = build_command_line(&config.shell, &config.args);
        let env_block = build_environment_block(&config.env);
        let cwd_wide = config
            .cwd
            .as_ref()
            .filter(|p| p.exists())
            .map(|p| to_wide_null(p.as_os_str()));

        let mut startup_info: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
        startup_info.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        // Setting STARTF_USESTDHANDLES with null handles ensures the child attaches
        // cleanly to ConPTY instead of inheriting redirected parent stdio pipes.
        startup_info.StartupInfo.dwFlags |= STARTF_USESTDHANDLES;
        startup_info.lpAttributeList = attr_list;

        let mut proc_info: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };

        let created = unsafe {
            CreateProcessW(
                std::ptr::null(),
                cmdline.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                FALSE,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
                env_block.as_ptr() as *const std::ffi::c_void,
                cwd_wide
                    .as_ref()
                    .map(|w| w.as_ptr())
                    .unwrap_or(std::ptr::null()),
                &startup_info.StartupInfo,
                &mut proc_info,
            )
        };

        unsafe {
            DeleteProcThreadAttributeList(attr_list);
        }

        if created == FALSE {
            let err = std::io::Error::last_os_error();
            unsafe {
                ClosePseudoConsole(hpcon);
                CloseHandle(pty_in_write);
                CloseHandle(pty_out_read);
            }
            return Err(anyhow!("CreateProcessW failed for '{}': {err}", config.shell))
                .with_context(|| format!("args={:?}", config.args));
        }

        // We don't need the primary thread handle.
        unsafe {
            CloseHandle(proc_info.hThread);
        }

        let alive = Arc::new(AtomicBool::new(true));
        let handle = Arc::new(ConPtyHandle {
            hpcon: Mutex::new(Some(SendHpcon(hpcon))),
            input_write: Mutex::new(Some(SendHandle(pty_in_write as isize))),
            process: SendHandle(proc_info.hProcess as isize),
            alive: Arc::clone(&alive),
            closed: AtomicBool::new(false),
        });

        self.sessions.lock().insert(id, Arc::clone(&handle));
        debug!(session = %id, shell = %config.shell, cols, rows, "Spawned ConPTY session");

        // Reader thread drains PTY output until EOF or handle close.
        let out_read_handle = SendHandle(pty_out_read as isize);
        let reader_cb = Arc::clone(&on_event);
        thread::Builder::new()
            .name(format!("aeterm-pty-read-{id}"))
            .spawn(move || {
                let mut buf = vec![0u8; 65536];
                loop {
                    let mut bytes_read: u32 = 0;
                    let ok = unsafe {
                        ReadFile(
                            out_read_handle.raw(),
                            buf.as_mut_ptr(),
                            buf.len() as u32,
                            &mut bytes_read,
                            std::ptr::null_mut(),
                        )
                    };
                    if ok == FALSE || bytes_read == 0 {
                        break;
                    }
                    reader_cb(id, SessionEvent::Output(buf[..bytes_read as usize].to_vec()));
                }
                unsafe {
                    CloseHandle(out_read_handle.raw());
                }
            })
            .ok();

        // Waiter thread waits for child exit, closes HPCON to unblock reader, emits Exited.
        let proc_handle = SendHandle(proc_info.hProcess as isize);
        let handle_weak = Arc::downgrade(&handle);
        let waiter_alive = Arc::clone(&alive);
        thread::Builder::new()
            .name(format!("aeterm-pty-wait-{id}"))
            .spawn(move || {
                unsafe {
                    WaitForSingleObject(proc_handle.raw(), INFINITE);
                }
                let mut exit_code: u32 = 0;
                let code = unsafe {
                    if GetExitCodeProcess(proc_handle.raw(), &mut exit_code) != FALSE {
                        Some(exit_code as i32)
                    } else {
                        None
                    }
                };
                waiter_alive.store(false, Ordering::SeqCst);
                if let Some(h) = handle_weak.upgrade() {
                    h.close_input_pipe();
                    h.close_pseudo_console();
                }
                on_event(id, SessionEvent::Exited(code));
            })
            .ok();

        Ok(())
    }

    fn write(&self, id: SessionId, data: &[u8]) -> Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        let handle = {
            let guard = self.sessions.lock();
            guard.get(&id).cloned()
        };
        let Some(handle) = handle else {
            return Err(anyhow!("Session {id} not found"));
        };
        let pipe_guard = handle.input_write.lock();
        let Some(pipe) = pipe_guard.as_ref() else {
            return Ok(());
        };
        let mut written_total = 0usize;
        while written_total < data.len() {
            let remaining = &data[written_total..];
            let chunk_len = remaining.len().min(u32::MAX as usize) as u32;
            let mut written: u32 = 0;
            let ok = unsafe {
                WriteFile(
                    pipe.raw(),
                    remaining.as_ptr(),
                    chunk_len,
                    &mut written,
                    std::ptr::null_mut(),
                )
            };
            if ok == FALSE {
                let err = std::io::Error::last_os_error();
                warn!(session = %id, %err, "WriteFile to ConPTY failed");
                return Err(anyhow!("WriteFile failed: {err}"));
            }
            if written == 0 {
                break;
            }
            written_total += written as usize;
        }
        Ok(())
    }

    fn resize(&self, id: SessionId, cols: u16, rows: u16) -> Result<()> {
        let handle = {
            let guard = self.sessions.lock();
            guard.get(&id).cloned()
        };
        let Some(handle) = handle else {
            return Ok(());
        };
        let guard = handle.hpcon.lock();
        let Some(hpcon) = guard.as_ref() else {
            return Ok(());
        };
        let size = COORD {
            X: cols.max(2) as i16,
            Y: rows.max(2) as i16,
        };
        let hr = unsafe { ResizePseudoConsole(hpcon.raw(), size) };
        if hr != 0 {
            error!(session = %id, hr, cols, rows, "ResizePseudoConsole failed");
            return Err(anyhow!("ResizePseudoConsole failed with HRESULT 0x{hr:08X}"));
        }
        Ok(())
    }

    fn kill(&self, id: SessionId) -> Result<()> {
        let handle = self.sessions.lock().remove(&id);
        if let Some(handle) = handle {
            handle.kill();
        }
        Ok(())
    }

    fn is_alive(&self, id: SessionId) -> bool {
        self.sessions
            .lock()
            .get(&id)
            .map(|h| h.alive.load(Ordering::SeqCst))
            .unwrap_or(false)
    }
}

fn to_wide_null(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

fn quote_windows_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                for _ in 0..(backslashes * 2 + 1) {
                    out.push('\\');
                }
                out.push('"');
                backslashes = 0;
            }
            _ => {
                for _ in 0..backslashes {
                    out.push('\\');
                }
                backslashes = 0;
                out.push(ch);
            }
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

fn build_command_line(program: &str, args: &[String]) -> Vec<u16> {
    let mut parts = Vec::with_capacity(1 + args.len());
    parts.push(quote_windows_arg(program));
    for arg in args {
        parts.push(quote_windows_arg(arg));
    }
    let joined = parts.join(" ");
    to_wide_null(OsStr::new(&joined))
}

fn build_environment_block(overrides: &[(String, String)]) -> Vec<u16> {
    let mut env_map: std::collections::BTreeMap<String, (String, String)> =
        std::collections::BTreeMap::new();

    for (k, v) in std::env::vars() {
        if !k.is_empty() {
            env_map.insert(k.to_ascii_uppercase(), (k, v));
        }
    }

    let defaults = [
        ("TERM", "xterm-256color"),
        ("COLORTERM", "truecolor"),
        ("TERM_PROGRAM", "aeterm"),
        ("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION")),
    ];
    for (k, v) in defaults {
        env_map.insert(k.to_ascii_uppercase(), (k.to_string(), v.to_string()));
    }
    for (k, v) in overrides {
        env_map.insert(k.to_ascii_uppercase(), (k.clone(), v.clone()));
    }

    let mut block = Vec::new();
    for (_, (k, v)) in env_map {
        let entry = format!("{k}={v}");
        block.extend(OsStr::new(&entry).encode_wide());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    block
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn quote_windows_arg_handles_spaces_and_quotes() {
        assert_eq!(quote_windows_arg("cmd.exe"), "cmd.exe");
        assert_eq!(
            quote_windows_arg(r"C:\Program Files\Git\bin\bash.exe"),
            r#""C:\Program Files\Git\bin\bash.exe""#
        );
        assert_eq!(quote_windows_arg(r#"a"b"#), r#""a\"b""#);
    }

    #[test]
    fn live_conpty_echo_and_exit() {
        let provider = LocalConPtyProvider::new();
        let id = SessionId::new();
        let (tx, rx) = mpsc::channel();

        let cb: SessionEventCallback = Arc::new(move |_sid, ev| {
            let _ = tx.send(ev);
        });

        let mut cfg = SessionConfig::new("cmd.exe", 80, 24);
        cfg.args = vec!["/c".into(), "echo AETERM_CONPTY_OK".into()];

        provider.spawn(id, cfg, cb).expect("spawn ConPTY cmd.exe");

        let mut output = Vec::new();
        let mut exited = false;
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(SessionEvent::Output(chunk)) => output.extend_from_slice(&chunk),
                Ok(SessionEvent::Exited(_)) => {
                    exited = true;
                    // Drain any trailing output already queued.
                    while let Ok(SessionEvent::Output(chunk)) =
                        rx.recv_timeout(Duration::from_millis(100))
                    {
                        output.extend_from_slice(&chunk);
                    }
                    break;
                }
                Ok(SessionEvent::Error(e)) => panic!("ConPTY error: {e}"),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }

        let text = String::from_utf8_lossy(&output);
        assert!(
            text.contains("AETERM_CONPTY_OK"),
            "Expected marker in ConPTY output, got: {text:?}"
        );
        assert!(exited, "Expected Exited event from ConPTY");
        let _ = provider.kill(id);
    }
}
