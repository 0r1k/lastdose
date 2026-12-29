//! The connection to a LastDose sync server.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lastdose_core::{History, Reply};

use crate::store::write_private;

/// Connects a device to a server. Written as `address#token`.
#[derive(Clone, PartialEq, Debug)]
pub struct Code {
    url: String,
    token: String,
}

/// The sync code that belongs to a state file: `state.json` has `state.sync`.
pub fn code_path(state: &Path) -> PathBuf {
    state.with_extension("sync")
}

impl Code {
    pub fn parse(s: &str) -> Result<Self, String> {
        let (url, token) = s.trim().split_once('#').ok_or("a sync code looks like https://host/path#token")?;
        // The token gives full access, so it must not travel unencrypted.
        let local = ["http://127.0.0.1", "http://localhost"].iter().any(|p| {
            url.strip_prefix(p).is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '/']))
        });
        if !url.starts_with("https://") && !local {
            return Err("the address must start with https://".into());
        }
        if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("the token after # is missing or damaged".into());
        }
        Ok(Self { url: url.trim_end_matches('/').into(), token: token.into() })
    }

    pub fn load(path: &Path) -> Result<Option<Self>, String> {
        match fs::read_to_string(path) {
            Ok(s) => Self::parse(&s).map(Some).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        write_private(path, format!("{}#{}\n", self.url, self.token).as_bytes())
    }
}

pub enum Request {
    /// Ask for changes made since this revision of this server.
    Poll { server_id: String, revision: u64 },
    /// Send the local history and get the merged one.
    Send(History),
}

pub type Exchange = Arc<dyn Fn(Request) -> Result<Reply, String> + Send + Sync>;

/// Talks to the server over HTTP.
pub fn http(code: Code) -> Exchange {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .new_agent();
    Arc::new(move |req| {
        let auth = format!("Bearer {}", code.token);
        let resp = match req {
            Request::Poll { server_id, revision } => agent
                .get(format!("{}/v1/state", code.url))
                .query("server", server_id)
                .query("since", revision.to_string())
                .header("Authorization", auth)
                .call(),
            Request::Send(history) => agent
                .post(format!("{}/v1/sync", code.url))
                .header("Authorization", auth)
                .content_type("application/json")
                .send(serde_json::to_vec(&history).map_err(|e| e.to_string())?),
        };
        let mut resp = resp.map_err(|_| "the server is unreachable")?;
        match resp.status().as_u16() {
            200 => {
                let body = resp.body_mut().read_to_vec().map_err(|e| e.to_string())?;
                serde_json::from_slice(&body).map_err(|_| "the server gave an unexpected answer".into())
            }
            401 => Err("the server rejected the sync code".into()),
            status => Err(format!("the server answered with status {status}")),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        let code = Code::parse(" https://example.org/api/#abc\n").unwrap();
        assert_eq!(code, Code { url: "https://example.org/api".into(), token: "abc".into() });
        assert!(Code::parse("http://127.0.0.1:8080/api#abc").is_ok());
        for bad in ["", "https://example.org", "https://example.org#", "http://example.org#abc",
            "http://localhost.example.org#abc", "https://example.org#a b"] {
            assert!(Code::parse(bad).is_err(), "{bad}");
        }

        let dir = tempfile::tempdir().unwrap();
        let path = code_path(&dir.path().join("sub/state.json"));
        assert_eq!(Code::load(&path), Ok(None));
        code.save(&path).unwrap();
        assert_eq!(Code::load(&path), Ok(Some(code)));
    }
}
