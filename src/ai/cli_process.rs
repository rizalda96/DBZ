//! Running an AI command line once, for every CLI backend: start it without a console
//! window, feed stdin and close it, drain both pipes, stop it (and its children) on
//! Stop or after the timeout, and turn a failed exit into an error.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::backend::{snippet, AiError, AI_TIMEOUT};
use super::images::{current_images, image_note};
use crate::domain::{ChatMsg, Role};

const POLL: Duration = Duration::from_millis(100);
const LAST_LINE: &str = "Reply as the assistant to the last message.";
/// Numbers runs, so a Test and a chat reply at the same time get their own files.
static RUNS: AtomicU64 = AtomicU64::new(0);

/// One run of a CLI.
pub(super) struct CliRun<'a> {
    /// For messages, e.g. "OpenCode".
    pub name: &'a str,
    /// What the user set in AI Settings.
    pub path: &'a str,
    /// The executable's own name, for a folder or a bare name on PATH.
    pub exe: &'a str,
    pub args: Vec<String>,
    pub dir: &'a Path,
    /// Written to stdin, which then closes; None gives the CLI no stdin at all.
    pub input: Option<&'a str>,
}

/// Runs `r` to the end; its stdout when it exits successfully.
pub(super) fn run(r: &CliRun, cancel: &AtomicBool) -> Result<String, AiError> {
    let failed = |why: String| AiError::Spawn(format!("{} failed: {}", r.name, why));
    let stdin = if r.input.is_some() { Stdio::piped() } else { Stdio::null() };
    // An empty path means the executable's own name on PATH.
    let path = Some(r.path.trim()).filter(|p| !p.is_empty()).unwrap_or(r.exe);
    let mut child = command(&program(path, r.exe))
        .args(&r.args)
        .current_dir(r.dir)
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| failed(format!("could not start \"{}\": {}", path, e)))?;
    // Both pipes are drained on their own threads so a long reply can't fill one and stall the CLI.
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    if let Err(e) = send_input(&mut child, r.input.unwrap_or_default()) {
        stop(&mut child);
        return Err(failed(e.to_string()));
    }
    let status = wait(&mut child, cancel)?;
    let (out, err) = (joined(stdout), joined(stderr));
    if !status.success() {
        let why = if err.trim().is_empty() { &out } else { &err };
        return Err(failed(snippet(&strip_ansi(why), 500)));
    }
    Ok(out)
}

/// A folder of its own under `base` for one run, removed when dropped. A new folder
/// each time: CLIs that remember a conversation per folder start a fresh one.
pub(super) struct RunDir(pub PathBuf);

impl RunDir {
    pub fn new(base: &Path) -> std::io::Result<RunDir> {
        let ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let dir = base.join(format!("run-{}-{}", ms, RUNS.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir)?;
        Ok(RunDir(dir))
    }
}

impl Drop for RunDir {
    fn drop(&mut self) {
        // Only a leftover folder if this fails; the next run uses its own name.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A file name of its own, for a run's temporary files.
pub(super) fn unique_name(prefix: &str, ext: &str) -> String {
    format!("{}-{}.{}", prefix, RUNS.fetch_add(1, Ordering::Relaxed), ext)
}

/// The whole conversation as one prompt; the CLIs keep no state between replies.
pub(super) fn transcript(msgs: &[ChatMsg]) -> String {
    let mut out = String::from("Conversation so far:\n\n");
    for (i, m) in msgs.iter().enumerate() {
        let who = match m.role {
            Role::User => "User",
            Role::Assistant => "Assistant",
            Role::ToolResult => "Tool result",
        };
        out.push_str(&format!("### {}\n{}\n", who, m.text));
        if let Some(note) = image_note(msgs, i) {
            out.push_str(&note);
            out.push('\n');
        }
        out.push('\n');
    }
    out.push_str(LAST_LINE);
    out.push('\n');
    out
}

/// For CLIs without a system prompt option: DBZ's instructions, then the conversation.
pub(super) fn prompt_with_system(system: &str, msgs: &[ChatMsg]) -> String {
    format!("{}\n\nAnswer in text only. Don't use any of your own tools (files, shell, web): DBZ runs the database tools described above.\n\n{}", system.trim_end(), transcript(msgs))
}

/// For CLIs DBZ can only send text to: an error when the latest message has pictures.
pub(super) fn text_only(name: &str, msgs: &[ChatMsg]) -> Result<(), AiError> {
    if current_images(msgs).is_empty() {
        return Ok(());
    }
    Err(AiError::Spawn(format!("{} can't receive pictures from DBZ. Remove the picture, or switch to Claude CLI or an OpenAI-compatible URL in AI Settings.", name)))
}

/// `s` without terminal colour codes, which some CLIs print even into a pipe.
pub(super) fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        // ESC [ ... final byte (0x40..=0x7e); a lone ESC is dropped.
        if chars.peek() == Some(&'[') {
            chars.next();
            chars.by_ref().find(|n| ('\u{40}'..='\u{7e}').contains(n));
        }
    }
    out
}

fn command(program: &Path) -> Command {
    no_console(Command::new(program))
}

/// Keeps a console window from flashing up for the CLI.
#[cfg(windows)]
fn no_console(mut cmd: Command) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

#[cfg(not(windows))]
fn no_console(cmd: Command) -> Command {
    cmd
}

/// The executable `path` names: a folder means the `exe` inside it, a bare name is
/// looked up on PATH. On Windows the file may be `.exe` (native install) or `.cmd`
/// (npm), and `Command` only tries `.exe` by itself.
pub(super) fn program(path: &str, exe: &str) -> PathBuf {
    let p = Path::new(path);
    if p.is_dir() {
        let inside = p.join(exe);
        return executable(&inside).unwrap_or(inside);
    }
    if p.components().count() > 1 {
        return executable(p).unwrap_or_else(|| p.to_path_buf());
    }
    let dirs = std::env::var_os("PATH").map(|v| std::env::split_paths(&v).collect::<Vec<_>>()).unwrap_or_default();
    dirs.iter().find_map(|d| executable(&d.join(path))).unwrap_or_else(|| p.to_path_buf())
}

/// `base` itself, or on Windows `base.exe` / `base.cmd`, whichever is a file.
fn executable(base: &Path) -> Option<PathBuf> {
    let mut candidates = vec![base.to_path_buf()];
    if cfg!(windows) && base.extension().is_none() {
        candidates.extend(["exe", "cmd"].map(|ext| base.with_extension(ext)));
    }
    candidates.into_iter().find(|f| f.is_file())
}

fn send_input(child: &mut Child, text: &str) -> std::io::Result<()> {
    let Some(mut stdin) = child.stdin.take() else { return Ok(()) };
    stdin.write_all(text.as_bytes())
    // `stdin` drops here, closing the pipe so the CLI starts working.
}

fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> Option<JoinHandle<String>> {
    pipe.map(|mut p| {
        std::thread::spawn(move || {
            let mut s = String::new();
            // A broken pipe only means the CLI was killed; whatever was read is kept.
            let _ = p.read_to_string(&mut s);
            s
        })
    })
}

fn joined(h: Option<JoinHandle<String>>) -> String {
    h.and_then(|h| h.join().ok()).unwrap_or_default()
}

fn wait(child: &mut Child, cancel: &AtomicBool) -> Result<ExitStatus, AiError> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| AiError::Spawn(e.to_string()))? {
            return Ok(status);
        }
        if cancel.load(Ordering::Relaxed) {
            stop(child);
            return Err(AiError::Cancelled);
        }
        if start.elapsed() > AI_TIMEOUT {
            stop(child);
            return Err(AiError::Timeout);
        }
        std::thread::sleep(POLL);
    }
}

fn stop(child: &mut Child) {
    kill_tree(child);
    // Fails only when the process already ended, which is what we want.
    let _ = child.wait();
}

/// An npm install runs a `.cmd`, whose node child outlives a plain kill of cmd.exe
/// and would keep answering (and spending tokens).
#[cfg(windows)]
fn kill_tree(child: &mut Child) {
    let pid = child.id().to_string();
    // Best effort; the plain kill below still ends the direct child.
    let _ = no_console(Command::new("taskkill")).args(["/T", "/F", "/PID", &pid]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let _ = child.kill();
}

#[cfg(not(windows))]
fn kill_tree(child: &mut Child) {
    // Fails only when the process already ended.
    let _ = child.kill();
}
