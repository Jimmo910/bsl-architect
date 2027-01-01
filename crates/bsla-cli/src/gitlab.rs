//! Maintain a single analyzer comment on a GitLab MR.

use anyhow::{Result, anyhow, ensure};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{
    Deserialize, Deserializer,
    de::{SeqAccess, Visitor},
};
use std::collections::BTreeSet;
use std::io::{BufReader, Read};
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use url::Url;

pub use bsla_report::COMMENT_MARKER;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Private,
    Job,
}

impl TokenKind {
    fn header(self) -> &'static str {
        match self {
            Self::Private => "PRIVATE-TOKEN",
            Self::Job => "JOB-TOKEN",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteAction {
    Created(u64),
    Updated(u64),
}

/// Omit Debug to keep the token out of diagnostics.
pub struct GitLab {
    agent: ureq::Agent,
    notes_url: String,
    token: ureq::http::HeaderValue,
    token_kind: TokenKind,
}

#[derive(Deserialize)]
struct Note {
    id: u64,
    body: String,
}

struct NoteIds(BTreeSet<u64>);

impl<'de> Deserialize<'de> for NoteIds {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct NotesVisitor;
        impl<'de> Visitor<'de> for NotesVisitor {
            type Value = NoteIds;
            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("an array of GitLab notes")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> std::result::Result<NoteIds, A::Error> {
                let mut ids = BTreeSet::new();
                // Keep only matching note IDs and the current note body in memory.
                while let Some(note) = sequence.next_element::<Note>()? {
                    if note.body.starts_with(COMMENT_MARKER) {
                        ids.insert(note.id);
                    }
                }
                Ok(NoteIds(ids))
            }
        }
        deserializer.deserialize_seq(NotesVisitor)
    }
}

impl GitLab {
    /// Read the token only from the specified environment variable.
    pub fn from_env(api: &str, project: &str, mr: u64, token_env: &str, kind: TokenKind) -> Result<Self> {
        let token = std::env::var(token_env)
            .map_err(|_| anyhow!("GitLab token environment variable is unset or contains invalid UTF-8"))?;
        Self::with_token(api, project, mr, token, kind, Duration::from_secs(30))
    }

    /// Let the caller supply the secret and set a timeout for each HTTP request.
    pub fn with_token(
        api: &str,
        project: &str,
        mr: u64,
        token: String,
        kind: TokenKind,
        timeout: Duration,
    ) -> Result<Self> {
        ensure!(
            !token.is_empty() && token.bytes().all(|b| (0x21..=0x7e).contains(&b)),
            "Invalid GitLab token"
        );
        let mut token =
            ureq::http::HeaderValue::from_str(&token).map_err(|_| anyhow!("Invalid GitLab token"))?;
        token.set_sensitive(true);
        let url = Url::parse(api).map_err(|_| anyhow!("Invalid GitLab API URL"))?;
        ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "Invalid GitLab API URL"
        );
        ensure!(
            !project.is_empty() && mr > 0 && !timeout.is_zero(),
            "Missing GitLab project, MR or timeout"
        );
        let project = utf8_percent_encode(project, NON_ALPHANUMERIC);
        let notes_url = format!(
            "{}/projects/{project}/merge_requests/{mr}/notes",
            url.as_str().trim_end_matches('/')
        );
        #[cfg(windows)]
        let provider = TlsProvider::NativeTls;
        #[cfg(not(windows))]
        let provider = TlsProvider::Rustls;
        let config = ureq::Agent::config_builder()
            .tls_config(
                TlsConfig::builder()
                    .provider(provider)
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .timeout_global(Some(timeout))
            .max_redirects(0)
            .http_status_as_error(false)
            .build();
        Ok(Self {
            agent: config.into(),
            notes_url,
            token,
            token_kind: kind,
        })
    }

    fn note_ids(&self) -> Result<BTreeSet<u64>> {
        let mut page = 1_u32;
        let mut ids = BTreeSet::new();
        loop {
            let response = self
                .agent
                .get(&self.notes_url)
                .query("per_page", "100")
                .query("page", page.to_string())
                .header(self.token_kind.header(), &self.token)
                .call();
            let mut response = checked_response(response)?;
            let status = response.status().as_u16();
            let next = response
                .headers()
                .get("X-Next-Page")
                .map(|header| header.to_str().map(str::to_owned))
                .transpose()
                .map_err(|_| anyhow!("GitLab HTTP {status}: invalid pagination"))?;
            let notes = read_notes(response.body_mut().as_reader(), status)?;
            ids.extend(notes.0);
            match next.filter(|next| !next.is_empty()) {
                None => break,
                Some(next) => {
                    let next: u32 = next
                        .parse()
                        .map_err(|_| anyhow!("GitLab HTTP {status}: invalid pagination"))?;
                    ensure!(
                        next > page && next <= 10_000,
                        "GitLab HTTP {status}: pagination loop or page limit exceeded"
                    );
                    page = next;
                }
            }
        }
        Ok(ids)
    }

    /// Update the note with the lowest ID. After creation, remove duplicates from concurrent writes. Leave notes
    /// without the leading marker untouched.
    pub fn upsert(&self, body: &str) -> Result<NoteAction> {
        ensure!(
            body.starts_with(COMMENT_MARKER),
            "Comment does not start with the analyzer marker"
        );
        let mut ids = self.note_ids()?;
        let existing = ids.first().copied();
        let payload = serde_json::to_string(&serde_json::json!({ "body": body }))
            .map_err(|_| anyhow!("Could not prepare the GitLab comment"))?;
        let response = if let Some(id) = existing {
            self.agent
                .put(format!("{}/{id}", self.notes_url))
                .header(self.token_kind.header(), &self.token)
                .header("Content-Type", "application/json")
                .send(&payload)
        } else {
            self.agent
                .post(&self.notes_url)
                .header(self.token_kind.header(), &self.token)
                .header("Content-Type", "application/json")
                .send(&payload)
        };
        let mut response = checked_response(response)?;
        if let Some(id) = existing {
            self.remove_duplicates(&ids, id)?;
            return Ok(NoteAction::Updated(id));
        }
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .read_to_string()
            .map_err(|_| anyhow!("GitLab HTTP {status}: could not read the new note"))?;
        #[derive(Deserialize)]
        struct Created {
            id: u64,
        }
        let note: Created = serde_json::from_str(&text)
            .map_err(|_| anyhow!("GitLab HTTP {status}: invalid response to note creation"))?;
        ids = self.note_ids()?;
        ids.insert(note.id);
        let canonical = ids
            .first()
            .copied()
            .ok_or_else(|| anyhow!("GitLab did not return a note ID"))?;
        if canonical != note.id {
            checked_response(
                self.agent
                    .put(format!("{}/{canonical}", self.notes_url))
                    .header(self.token_kind.header(), &self.token)
                    .header("Content-Type", "application/json")
                    .send(&payload),
            )?;
        }
        self.remove_duplicates(&ids, canonical)?;
        Ok(if canonical == note.id {
            NoteAction::Created(canonical)
        } else {
            NoteAction::Updated(canonical)
        })
    }

    fn remove_duplicates(&self, ids: &BTreeSet<u64>, canonical: u64) -> Result<()> {
        for id in ids.iter().filter(|id| **id != canonical) {
            let response = self
                .agent
                .delete(format!("{}/{id}", self.notes_url))
                .header(self.token_kind.header(), &self.token)
                .call();
            // A concurrent client may already have removed this duplicate.
            if response
                .as_ref()
                .is_ok_and(|response| response.status().as_u16() == 404)
            {
                continue;
            }
            checked_response(response)?;
        }
        Ok(())
    }
}

fn checked_response(
    result: std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<ureq::http::Response<ureq::Body>> {
    // Omit the raw error, URL and response body. The server could echo the token in any of them.
    let response = result.map_err(|error| match error {
        ureq::Error::Timeout(_) => anyhow!("GitLab: HTTP request timed out"),
        _ => anyhow!("GitLab: network or TLS error during HTTP request"),
    })?;
    let status = response.status().as_u16();
    ensure!(
        response.status().is_success(),
        "GitLab HTTP {status}: server rejected the request"
    );
    Ok(response)
}

fn read_notes(reader: impl Read, status: u16) -> Result<NoteIds> {
    // serde_json reads one byte at a time. Buffer reads to avoid an HTTP transport call and a timeout check per
    // byte.
    serde_json::from_reader(BufReader::new(reader)).map_err(|error| {
        if error.is_io() {
            anyhow!("GitLab HTTP {status}: could not read response body (connection lost or timed out)")
        } else if error.is_eof() {
            anyhow!("GitLab HTTP {status}: incomplete note list response body")
        } else {
            anyhow!("GitLab HTTP {status}: invalid note list")
        }
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn notes_parser_avoids_a_transport_read_for_every_byte() {
        struct CountReads<'a> {
            input: Cursor<&'a [u8]>,
            calls: usize,
        }
        impl Read for CountReads<'_> {
            fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
                self.calls += 1;
                self.input.read(buffer)
            }
        }
        let text = serde_json::json!([
            { "id": 7, "body": format!("{COMMENT_MARKER}{}", "é".repeat(256 * 1024)) },
            { "id": 8, "body": format!("Unrelated note {COMMENT_MARKER}") }
        ])
        .to_string();
        let mut reader = CountReads {
            input: Cursor::new(text.as_bytes()),
            calls: 0,
        };
        let notes = read_notes(&mut reader, 200).unwrap();
        assert_eq!(notes.0, BTreeSet::from([7]));
        // Buffered page reads require fewer than one transport call per 100 bytes. Without buffering, serde_json
        // makes one per byte.
        assert!(
            reader.calls < text.len() / 100,
            "Transport reads: {}",
            reader.calls
        );
        assert_eq!(reader.input.position(), text.len() as u64);
    }
}
