//! Starts the server binary and finds the files Bazel passes to the test.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Child;

pub struct Server {
    child: Child,
    pub addr: SocketAddr,
}

impl Server {
    pub async fn spawn(dict: &Path, extra: &[&str]) -> Self {
        let mut command = tokio::process::Command::new(resolve("ANAGRAMS_SERVER"));
        command
            .arg("--address")
            .arg("127.0.0.1")
            .arg("--port")
            .arg("0")
            .arg("--dict")
            .arg(dict)
            .args(extra)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = command.spawn().expect("spawn anagrams_server");
        let stderr = child.stderr.take().expect("server stderr");
        let mut lines = BufReader::new(stderr).lines();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok(Some(line)) = lines.next_line().await {
                eprintln!("server: {line}");
                let _ = tx.send(line);
            }
        });
        let addr = tokio::time::timeout(Duration::from_secs(180), async {
            while let Some(line) = rx.recv().await {
                if let Some(addr) = line.trim().strip_prefix("listening on http://") {
                    return addr.parse().expect("server address");
                }
            }
            panic!("server exited before listening");
        })
        .await
        .expect("timed out waiting for the server");
        Self { child, addr }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

pub fn resolve(var: &str) -> PathBuf {
    let raw = std::env::var(var).unwrap_or_else(|_| panic!("{var} is not set"));
    // Paths with spaces arrive wrapped in quotes.
    let raw = unquote(raw.trim()).to_owned();
    let path = PathBuf::from(&raw);
    let mut candidates = vec![path.clone()];
    for key in ["RUNFILES_DIR", "TEST_SRCDIR"] {
        let Some(dir) = std::env::var_os(key) else {
            continue;
        };
        let dir = PathBuf::from(dir);
        candidates.push(dir.join(&path));
        // `$(rootpath)` of another repository is `../<repo>/...` relative to the
        // main workspace. The file lives next to that workspace in the runfiles tree.
        if let Ok(rest) = path.strip_prefix("..") {
            candidates.push(dir.join(rest));
        }
        candidates.push(dir.join("_main").join(&path));
        candidates.push(dir.join("anagrams").join(&path));
    }
    let found = candidates
        .into_iter()
        .find(|candidate| candidate.exists())
        .unwrap_or_else(|| panic!("cannot find {raw}"));
    found.canonicalize().unwrap_or(found)
}

fn unquote(raw: &str) -> &str {
    for quote in ['\'', '"'] {
        if let Some(inner) = raw
            .strip_prefix(quote)
            .and_then(|value| value.strip_suffix(quote))
        {
            return inner;
        }
    }
    raw
}
