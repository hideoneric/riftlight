//! Finding a running League Client and its credentials.
//!
//! The client (`LeagueClientUx`) passes its REST port and auth token on its
//! command line, and also writes them to a `lockfile` in the install
//! directory while it runs. We read the command line first and fall back to
//! the lockfile.
//!
//! Under Wine on Linux the Windows command line shows up in
//! `/proc/<pid>/cmdline`. Depending on the Wine version it arrives either as
//! separate NUL-delimited arguments or as one string with Windows quoting, so
//! the parser accepts both.

use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::error::{LcuError, Result};

/// Connection details for the League Client API.
#[derive(Clone, PartialEq, Eq)]
pub struct Credentials {
    /// HTTPS and WSS port on `127.0.0.1`.
    pub port: u16,
    /// Password for HTTP basic auth with user `riot`.
    pub token: String,
    /// Process id of the client, when known.
    pub pid: Option<u32>,
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never print the token: it grants full control of the client.
        f.debug_struct("Credentials")
            .field("port", &self.port)
            .field("token", &"<redacted>")
            .field("pid", &self.pid)
            .finish()
    }
}

/// Parses a League Client `lockfile`.
///
/// The format is `name:pid:port:password:protocol`, for example
/// `LeagueClient:12345:54321:AbCdEf:https`.
pub fn parse_lockfile(contents: &str) -> Result<Credentials> {
    let parts: Vec<&str> = contents.trim().split(':').collect();
    let [_name, pid, port, token, _protocol] = parts.as_slice() else {
        return Err(LcuError::Lockfile(format!(
            "expected 5 ':'-separated fields, found {}",
            parts.len()
        )));
    };
    let pid = pid
        .parse::<u32>()
        .map_err(|_| LcuError::Lockfile(format!("invalid pid {pid:?}")))?;
    let port = port
        .parse::<u16>()
        .map_err(|_| LcuError::Lockfile(format!("invalid port {port:?}")))?;
    if port == 0 {
        return Err(LcuError::Lockfile("port is 0".into()));
    }
    if token.is_empty() {
        return Err(LcuError::Lockfile("empty password".into()));
    }
    Ok(Credentials {
        port,
        token: (*token).to_owned(),
        pid: Some(pid),
    })
}

/// Reads `--app-port=` and `--remoting-auth-token=` from the client's
/// command line.
///
/// Values may be quoted (`"--app-port=123"` or `--app-port="123"`), and the
/// whole command line may arrive as a single string (common under Wine).
/// The returned `pid` is `None`; [`discover`] fills it in.
pub fn parse_process_args(args: &[String]) -> Option<Credentials> {
    let port = arg_value(args, "--app-port")?.parse::<u16>().ok()?;
    let token = arg_value(args, "--remoting-auth-token")?;
    if port == 0 || token.is_empty() || token.contains(char::is_whitespace) {
        return None;
    }
    Some(Credentials {
        port,
        token,
        pid: None,
    })
}

/// Reads `--install-directory=` from the client's command line.
///
/// On Windows and macOS this is a native path. Under Wine it is a Windows
/// path such as `C:/Riot Games/League of Legends`; see [`wine_to_unix_path`].
pub fn parse_install_directory(args: &[String]) -> Option<String> {
    arg_value(args, "--install-directory")
}

/// Finds the value of `key` in `args`.
///
/// First every argument is treated as one token, which keeps paths with
/// spaces intact. If that fails, each argument is split like a Windows
/// command line and the search runs again.
fn arg_value(args: &[String], key: &str) -> Option<String> {
    let whole: Vec<&str> = args.iter().map(String::as_str).collect();
    if let Some(v) = find_value(&whole, key, true) {
        return Some(v);
    }
    let tokens: Vec<String> = args.iter().flat_map(|a| split_command_line(a)).collect();
    let tokens: Vec<&str> = tokens.iter().map(String::as_str).collect();
    find_value(&tokens, key, false)
}

fn find_value(tokens: &[&str], key: &str, whole_args: bool) -> Option<String> {
    for (i, raw) in tokens.iter().enumerate() {
        let token = strip_quotes(raw.trim());
        let Some(rest) = token.strip_prefix(key) else {
            continue;
        };
        let value = if let Some(v) = rest.strip_prefix('=') {
            strip_quotes(v)
        } else if rest.is_empty() {
            // `--key value` form.
            match tokens.get(i + 1) {
                Some(next) if !next.starts_with("--") => strip_quotes(next.trim()),
                _ => continue,
            }
        } else {
            // A longer flag that shares the prefix, e.g. `--app-port-foo`.
            continue;
        };
        // When we did not split, an argument that still holds several flags
        // or stray quotes is an unsplit command line, not a value.
        if whole_args && (value.contains(" --") || value.contains('"')) {
            continue;
        }
        if value.is_empty() {
            continue;
        }
        return Some(value.to_owned());
    }
    None
}

/// Removes one pair of surrounding double or single quotes.
fn strip_quotes(s: &str) -> &str {
    for q in ['"', '\''] {
        if let Some(inner) = s.strip_prefix(q).and_then(|r| r.strip_suffix(q)) {
            return inner;
        }
    }
    s
}

/// Splits a command line on whitespace, keeping double-quoted runs together
/// and removing the quotes. Backslashes are literal, so Windows paths stay
/// intact.
fn split_command_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut has_token = false;
    for c in line.chars() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                has_token = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_token {
                    out.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            c => {
                current.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        out.push(current);
    }
    out
}

/// Maps a Windows path from inside a Wine prefix to the host path, e.g.
/// `C:\Riot Games\League of Legends` with prefix `/home/u/.wine` becomes
/// `/home/u/.wine/drive_c/Riot Games/League of Legends`.
///
/// Returns `None` when `windows_path` has no drive letter.
pub fn wine_to_unix_path(prefix: &Path, windows_path: &str) -> Option<PathBuf> {
    let mut chars = windows_path.chars();
    let drive = chars.next().filter(char::is_ascii_alphabetic)?;
    if chars.next() != Some(':') {
        return None;
    }
    let rest = chars.as_str().replace('\\', "/");
    let mut path = prefix.join(format!("drive_{}", drive.to_ascii_lowercase()));
    for part in rest.split('/').filter(|p| !p.is_empty()) {
        path.push(part);
    }
    Some(path)
}

/// Default lockfile locations, most likely first.
///
/// Covers the standard Windows and macOS installs and the common Linux Wine
/// prefixes: `$WINEPREFIX`, the Lutris installer (`~/Games/league-of-legends`),
/// the `leagueoflegends-linux` script (`$XDG_DATA_HOME/leagueoflegends`) and
/// the plain `~/.wine` prefix.
pub fn default_lockfile_paths() -> Vec<PathBuf> {
    const INSTALL: &str = "drive_c/Riot Games/League of Legends/lockfile";
    let mut paths = vec![
        PathBuf::from("C:/Riot Games/League of Legends/lockfile"),
        PathBuf::from("/Applications/League of Legends.app/Contents/LoL/lockfile"),
    ];
    if let Some(prefix) = std::env::var_os("WINEPREFIX") {
        paths.push(PathBuf::from(prefix).join(INSTALL));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if let Some(home) = &home {
        paths.push(home.join("Games/league-of-legends").join(INSTALL));
    }
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".local/share")));
    if let Some(data_home) = data_home {
        paths.push(data_home.join("leagueoflegends").join(INSTALL));
    }
    if let Some(home) = &home {
        paths.push(home.join(".wine").join(INSTALL));
    }
    paths
}

/// Reads and parses the first lockfile that exists in `paths`.
pub fn read_first_lockfile<P: AsRef<Path>>(paths: &[P]) -> Option<Credentials> {
    for path in paths {
        let path = path.as_ref();
        match std::fs::read_to_string(path) {
            Ok(contents) => match parse_lockfile(&contents) {
                Ok(creds) => {
                    tracing::debug!(path = %path.display(), "found League Client lockfile");
                    return Some(creds);
                }
                Err(e) => {
                    tracing::warn!(path = %path.display(), error = %e, "ignoring bad lockfile")
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => tracing::debug!(path = %path.display(), error = %e, "cannot read lockfile"),
        }
    }
    None
}

/// True when `name` is the League Client UX process.
///
/// Linux truncates process names to 15 bytes, so under Wine the name can be
/// `LeagueClientUx.`. `LeagueClientUxRender` (truncated `LeagueClientUxR`)
/// must not match.
fn is_client_name(name: &str) -> bool {
    matches!(
        name,
        "LeagueClientUx" | "LeagueClientUx.exe" | "LeagueClientUx."
    )
}

/// True when the executable in `argv0` is `LeagueClientUx(.exe)`. Handles
/// both `/` and `\` separators.
fn is_client_exe(argv0: &str) -> bool {
    let argv0 = strip_quotes(argv0.trim());
    let base = argv0.rsplit(['/', '\\']).next().unwrap_or(argv0);
    base.eq_ignore_ascii_case("LeagueClientUx.exe") || base == "LeagueClientUx"
}

fn os_to_string(s: &OsStr) -> String {
    s.to_string_lossy().into_owned()
}

/// Finds a running League Client.
///
/// Scans processes named `LeagueClientUx` / `LeagueClientUx.exe` (including
/// Wine processes whose `argv[0]` is the Windows executable) and reads their
/// arguments. If that yields nothing, tries lockfiles in the client's
/// `--install-directory` and working directory, then [`default_lockfile_paths`].
///
/// This is blocking (it reads `/proc` or the OS process table); call it from
/// `spawn_blocking` in async code.
pub fn discover() -> Option<Credentials> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    match System::new() {
        Ok(mut sys) => {
            // Threads are skipped. On Linux sysinfo lists each one like a
            // process, which makes this scan (run every two seconds while
            // no client is found) about four times slower. Threads share
            // their process's command line, so the process still matches.
            sys.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing()
                    .without_tasks()
                    .with_cmd(UpdateKind::Always)
                    .with_cwd(UpdateKind::Always),
            );
            let mut matches: Vec<(Pid, Vec<String>, Option<PathBuf>)> = Vec::new();
            for (pid, process) in sys.processes() {
                let name = os_to_string(process.name());
                let args: Vec<String> = process.cmd().iter().map(|a| os_to_string(a)).collect();
                let argv0_matches = args
                    .first()
                    .map(|a0| {
                        // An unsplit Wine command line puts everything in argv[0].
                        split_command_line(a0)
                            .first()
                            .is_some_and(|exe| is_client_exe(exe))
                    })
                    .unwrap_or(false);
                if is_client_name(&name) || argv0_matches {
                    matches.push((*pid, args, process.cwd().map(Path::to_path_buf)));
                }
            }

            for (pid, args, cwd) in &matches {
                if let Some(mut creds) = parse_process_args(args) {
                    creds.pid = Some(pid.as_u32());
                    tracing::debug!(
                        pid = pid.as_u32(),
                        port = creds.port,
                        "found League Client process"
                    );
                    return Some(creds);
                }
                tracing::debug!(
                    pid = pid.as_u32(),
                    "League Client process without usable args"
                );
                candidates.extend(process_lockfile_paths(&mut sys, *pid, args, cwd.as_deref()));
            }
        }
        Err(e) => tracing::warn!(error = %e, "cannot list processes"),
    }

    candidates.extend(default_lockfile_paths());
    read_first_lockfile(&candidates)
}

/// Scans between two full rebuilds of a [`ProcessScanner`]'s name cache
/// (one minute at the engine's two-second retry interval).
pub const RESCAN_EVERY: u32 = 30;

/// Finds a running League Client again and again, cheaply.
///
/// The engine scans every two seconds while no client is connected, which
/// is most of the time. [`discover`] reads the command line and working
/// directory of every process, which costs about 14 ms of CPU per scan on
/// a Windows desktop with 300 processes.
///
/// On Windows the scanner first lists process ids (about 0.02 ms) and
/// looks up the executable name only of processes it has not seen before.
/// A lookup that fails (the process is still starting, or cannot be
/// opened) is not cached, so it is tried again on the next scan. Only when
/// a name is `LeagueClientUx.exe` does it run [`discover`]. Without
/// one it reads only the [`default_lockfile_paths`], which is all
/// [`discover`] finds when the client's process cannot be opened either.
///
/// Windows can give a dead process's id to a new process between two
/// scans, and the cache would keep the old name. So that this cannot hide
/// a client for long, the cache is rebuilt every [`RESCAN_EVERY`] scans.
///
/// On other systems every scan runs [`discover`].
#[derive(Debug, Default)]
pub struct ProcessScanner {
    #[cfg(windows)]
    names: windows::NameCache,
}

impl ProcessScanner {
    /// A scanner that knows no processes yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Finds a running League Client. Blocking; call it from
    /// `spawn_blocking` in async code.
    pub fn scan(&mut self) -> Option<Credentials> {
        #[cfg(windows)]
        if !self.names.client_running() {
            return read_first_lockfile(&default_lockfile_paths());
        }
        discover()
    }
}

/// A cache of which process ids belong to the League Client, kept up to
/// date with `EnumProcesses`.
#[cfg(windows)]
mod windows {
    use std::collections::HashMap;

    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER, GetLastError};
    use windows_sys::Win32::System::ProcessStatus::K32EnumProcesses;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    use super::{RESCAN_EVERY, is_client_exe};

    #[derive(Debug, Default)]
    pub(super) struct NameCache {
        /// Process id to "is the League Client".
        known: HashMap<u32, bool>,
        pids: Vec<u32>,
        scans: u32,
    }

    impl NameCache {
        /// True when a running process is `LeagueClientUx.exe`.
        pub(super) fn client_running(&mut self) -> bool {
            if self.scans >= RESCAN_EVERY {
                self.known.clear();
                self.scans = 0;
            }
            self.scans += 1;
            if !list_pids(&mut self.pids) {
                // Cannot list processes: let the full scan decide.
                return true;
            }
            self.pids.sort_unstable();
            let pids = &self.pids;
            self.known.retain(|pid, _| pids.binary_search(pid).is_ok());
            for &pid in pids {
                if !self.known.contains_key(&pid)
                    && let Some(path) = image_path(pid)
                {
                    self.known.insert(pid, is_client_exe(&path));
                }
            }
            self.known.values().any(|&client| client)
        }
    }

    /// Fills `pids` with the ids of all running processes. False on failure.
    fn list_pids(pids: &mut Vec<u32>) -> bool {
        let mut len = 1024;
        loop {
            pids.resize(len, 0);
            let size = u32::try_from(len * 4).unwrap_or(u32::MAX);
            let mut written = 0u32;
            // SAFETY: `pids` holds `size` bytes, and `written` is a valid
            // out pointer.
            let ok = unsafe { K32EnumProcesses(pids.as_mut_ptr(), size, &mut written) };
            if ok == 0 {
                return false;
            }
            let count = written as usize / 4;
            // A full buffer may mean the list was cut off.
            if count < len {
                pids.truncate(count);
                return true;
            }
            len *= 2;
        }
    }

    /// The executable path of `pid`, or `None` when the process cannot be
    /// opened (system processes, other users' processes).
    fn image_path(pid: u32) -> Option<String> {
        // SAFETY: plain Win32 calls. The handle is closed before return,
        // and `len` tells the call how long `buf` is.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut buf = vec![0u16; 1024];
            let path = loop {
                let mut len = u32::try_from(buf.len()).unwrap_or(u32::MAX);
                if QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) != 0 {
                    break Some(String::from_utf16_lossy(&buf[..len as usize]));
                }
                // Long-path installs can exceed 1024 characters; Windows
                // paths stop at 32,767.
                if GetLastError() != ERROR_INSUFFICIENT_BUFFER || buf.len() >= 32_768 {
                    break None;
                }
                buf.resize(buf.len() * 2, 0);
            };
            CloseHandle(handle);
            path
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn lists_own_process() {
            let mut pids = Vec::new();
            assert!(list_pids(&mut pids));
            assert!(pids.contains(&std::process::id()));
        }

        #[test]
        fn reads_own_image_path() {
            let path = image_path(std::process::id()).unwrap();
            assert!(path.to_ascii_lowercase().ends_with(".exe"));
        }

        #[test]
        fn cache_is_rebuilt() {
            let mut cache = NameCache::default();
            for _ in 0..=RESCAN_EVERY {
                cache.client_running();
            }
            assert_eq!(cache.scans, 1);
            assert!(cache.known.contains_key(&std::process::id()));
        }
    }
}

/// Lockfile candidates derived from one client process.
fn process_lockfile_paths(
    sys: &mut System,
    pid: Pid,
    args: &[String],
    cwd: Option<&Path>,
) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = parse_install_directory(args) {
        out.push(Path::new(&dir).join("lockfile"));
        // Under Wine the directory is a Windows path; map it through the
        // process's prefix (from its environment) or the default prefix.
        sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            false,
            ProcessRefreshKind::nothing().with_environ(UpdateKind::Always),
        );
        let env_prefix = sys.process(pid).and_then(|p| {
            p.environ().iter().find_map(|kv| {
                let kv = kv.to_string_lossy();
                kv.strip_prefix("WINEPREFIX=").map(PathBuf::from)
            })
        });
        let home_wine = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".wine"));
        for prefix in env_prefix.iter().chain(home_wine.iter()) {
            if let Some(path) = wine_to_unix_path(prefix, &dir) {
                out.push(path.join("lockfile"));
            }
        }
    }
    // Wine keeps the Unix working directory in sync with the Windows one,
    // and the client runs from its install directory.
    if let Some(cwd) = cwd {
        out.push(cwd.join("lockfile"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    #[test]
    fn lockfile_ok() {
        let c = parse_lockfile("LeagueClient:21360:51234:q8Zk-Tok_en:https\r\n").unwrap();
        assert_eq!(c.port, 51234);
        assert_eq!(c.token, "q8Zk-Tok_en");
        assert_eq!(c.pid, Some(21360));
    }

    #[test]
    fn lockfile_errors() {
        assert!(parse_lockfile("").is_err());
        assert!(parse_lockfile("LeagueClient:1:2:3").is_err());
        assert!(parse_lockfile("LeagueClient:x:51234:tok:https").is_err());
        assert!(parse_lockfile("LeagueClient:1:99999:tok:https").is_err());
        assert!(parse_lockfile("LeagueClient:1:51234::https").is_err());
        assert!(parse_lockfile("LeagueClient:1:0:tok:https").is_err());
    }

    #[test]
    fn credentials_debug_hides_token() {
        let c = parse_lockfile("LeagueClient:1:51234:secret:https").unwrap();
        assert!(!format!("{c:?}").contains("secret"));
    }

    #[test]
    fn args_separate() {
        let args = s(&[
            "/Applications/League of Legends.app/Contents/LoL/LeagueClient.app/Contents/MacOS/LeagueClientUx",
            "--riotclient-auth-token=other",
            "--riotclient-app-port=1111",
            "--remoting-auth-token=abcDEF123",
            "--app-port=54321",
            "--install-directory=/Applications/League of Legends.app/Contents/LoL",
        ]);
        let c = parse_process_args(&args).unwrap();
        assert_eq!(c.port, 54321);
        assert_eq!(c.token, "abcDEF123");
        assert_eq!(c.pid, None);
        assert_eq!(
            parse_install_directory(&args).as_deref(),
            Some("/Applications/League of Legends.app/Contents/LoL")
        );
    }

    #[test]
    fn args_quoted_separate() {
        let args = s(&[
            r"C:\Riot Games\League of Legends\LeagueClientUx.exe",
            r#""--remoting-auth-token=tok_1""#,
            r#"--app-port="60001""#,
            r#""--install-directory=C:/Riot Games/League of Legends""#,
        ]);
        let c = parse_process_args(&args).unwrap();
        assert_eq!((c.port, c.token.as_str()), (60001, "tok_1"));
        assert_eq!(
            parse_install_directory(&args).as_deref(),
            Some("C:/Riot Games/League of Legends")
        );
    }

    #[test]
    fn args_wine_single_string() {
        // Some Wine versions expose the whole Windows command line as one arg.
        let args = s(&[
            r#"C:\Riot Games\League of Legends\LeagueClientUx.exe "--riotclient-auth-token=zz" "--riotclient-app-port=40000" "--remoting-auth-token=wineTok-9" "--app-port=45678" "--install-directory=C:\Riot Games\League of Legends" "--locale=en_US""#,
        ]);
        let c = parse_process_args(&args).unwrap();
        assert_eq!((c.port, c.token.as_str()), (45678, "wineTok-9"));
        assert_eq!(
            parse_install_directory(&args).as_deref(),
            Some(r"C:\Riot Games\League of Legends")
        );
    }

    #[test]
    fn args_unquoted_single_string() {
        let args = s(&["LeagueClientUx.exe --app-port=1234 --remoting-auth-token=t0k"]);
        let c = parse_process_args(&args).unwrap();
        assert_eq!((c.port, c.token.as_str()), (1234, "t0k"));
    }

    #[test]
    fn args_space_separated_value() {
        let args = s(&["--app-port", "2345", "--remoting-auth-token", "abc"]);
        let c = parse_process_args(&args).unwrap();
        assert_eq!((c.port, c.token.as_str()), (2345, "abc"));
    }

    #[test]
    fn args_missing_or_bad() {
        assert!(parse_process_args(&s(&["--app-port=1"])).is_none());
        assert!(parse_process_args(&s(&["--remoting-auth-token=x"])).is_none());
        assert!(parse_process_args(&s(&["--app-port=abc", "--remoting-auth-token=x"])).is_none());
        // Must not match the Riot Client's own port flag.
        assert!(
            parse_process_args(&s(&["--riotclient-app-port=1", "--remoting-auth-token=x"]))
                .is_none()
        );
        assert!(parse_process_args(&s(&["--app-port-x=1", "--remoting-auth-token=x"])).is_none());
    }

    #[test]
    fn process_name_matching() {
        assert!(is_client_name("LeagueClientUx"));
        assert!(is_client_name("LeagueClientUx.exe"));
        assert!(is_client_name("LeagueClientUx."));
        assert!(!is_client_name("LeagueClientUxR"));
        assert!(!is_client_name("LeagueClient"));
        assert!(is_client_exe(
            r"C:\Riot Games\League of Legends\LeagueClientUx.exe"
        ));
        assert!(is_client_exe("/opt/x/LeagueClientUx"));
        assert!(!is_client_exe(
            r"C:\Riot Games\League of Legends\LeagueClientUxRender.exe"
        ));
    }

    #[test]
    fn wine_paths() {
        let p = wine_to_unix_path(
            Path::new("/home/u/.wine"),
            r"C:\Riot Games\League of Legends",
        );
        assert_eq!(
            p,
            Some(PathBuf::from(
                "/home/u/.wine/drive_c/Riot Games/League of Legends"
            ))
        );
        let p = wine_to_unix_path(Path::new("/p"), "D:/Games/LoL/");
        assert_eq!(p, Some(PathBuf::from("/p/drive_d/Games/LoL")));
        assert_eq!(wine_to_unix_path(Path::new("/p"), "/native/path"), None);
    }

    #[test]
    fn default_paths_cover_platforms() {
        let paths = default_lockfile_paths();
        assert!(paths.contains(&PathBuf::from("C:/Riot Games/League of Legends/lockfile")));
        assert!(paths.contains(&PathBuf::from(
            "/Applications/League of Legends.app/Contents/LoL/lockfile"
        )));
        if let Some(home) = std::env::var_os("HOME") {
            let wine =
                PathBuf::from(home).join(".wine/drive_c/Riot Games/League of Legends/lockfile");
            assert!(paths.contains(&wine));
        }
    }

    #[test]
    fn discover_runs_without_client() {
        // Scans real processes and paths; with no client it returns None.
        let _ = discover();
    }

    #[test]
    fn scanner_runs_without_client() {
        let mut scanner = ProcessScanner::new();
        for _ in 0..3 {
            let _ = scanner.scan();
        }
    }

    #[test]
    fn read_first_existing_lockfile() {
        let dir = std::env::temp_dir().join(format!("rl-lcu-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("lockfile");
        std::fs::write(&good, "LeagueClient:7:50000:tok:https").unwrap();
        let missing = dir.join("missing");
        let c = read_first_lockfile(&[missing, good]).unwrap();
        assert_eq!((c.port, c.pid), (50000, Some(7)));
        std::fs::remove_dir_all(&dir).ok();
    }
}
