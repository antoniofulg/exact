//! Bounded per-fixture record of matched `answer fetch` HTTP requests for `expect fetch` (#3518).
//!
//! Keeps one count and the last request (in issue order) per `(prefix, method)`
//! `answer fetch` fixture key: the request's method, its own headers and its
//! in-memory body.
//! A request may carry a secret anywhere in them, so `state` shows the request
//! only to a revealed read, which the test runner compares and never prints;
//! a plain read shows the count alone. Bodies over 64 KiB are not buffered, file
//! bodies (`exactBodyFrom`) are recorded as not captured without reading the
//! filesystem, and credential headers keep presence only. A `Blob`, `FormData`
//! or `Request` body arrives as the bytes the prelude made of it and is recorded;
//! the web host, which reads one only asynchronously, records it as not captured.

use crate::Request;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Maximum request body bytes captured per matched fetch fixture (64 KiB).
pub(crate) const MAX_CAPTURED_BODY_BYTES: usize = 64 * 1024;

const CREDENTIAL_HEADERS: &[&str] = &["authorization", "proxy-authorization", "cookie"];
/// Request headers stripped by ibex2's transport guard (`Headers::for_request`).
const FORBIDDEN_REQUEST_HEADERS: &[&str] = &[
    "host",
    "connection",
    "content-length",
    "transfer-encoding",
    "upgrade",
    "keep-alive",
    "proxy-connection",
    "te",
    "trailer",
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum RecordedBody {
    Text(String),
    OverLimit(usize),
    Binary(usize),
    Unreadable(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RecordedRequest {
    /// The method, uppercased as the fixture keys compare it.
    method: String,
    /// Lowercased header names; `None` marks a present credential header whose value is never kept.
    headers: BTreeMap<String, Option<String>>,
    body: RecordedBody,
}

fn capture_headers(request: &Request) -> BTreeMap<String, Option<String>> {
    let mut headers: BTreeMap<String, Option<String>> = BTreeMap::new();
    for (name, value) in &request.headers {
        let lower = name.to_ascii_lowercase();
        if FORBIDDEN_REQUEST_HEADERS.contains(&lower.as_str()) {
            continue;
        }
        if CREDENTIAL_HEADERS.contains(&lower.as_str()) {
            headers.insert(lower, None);
            continue;
        }
        let trimmed = value.trim_matches(|c| matches!(c, ' ' | '\t' | '\r' | '\n'));
        match headers.get_mut(&lower) {
            Some(Some(existing)) => {
                existing.push_str(", ");
                existing.push_str(trimmed);
            }
            _ => {
                headers.insert(lower, Some(trimmed.to_string()));
            }
        }
    }
    headers
}

fn body_from_bytes(bytes: &[u8]) -> RecordedBody {
    if bytes.len() > MAX_CAPTURED_BODY_BYTES {
        return RecordedBody::OverLimit(bytes.len());
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => RecordedBody::Text(text.to_string()),
        Err(_) => RecordedBody::Binary(bytes.len()),
    }
}

impl RecordedRequest {
    /// Snapshot a matched request's own headers and in-memory body. Never performs I/O.
    pub(super) fn from_request(request: &Request) -> Self {
        let headers = capture_headers(request);
        let body = if request.body_from.is_some() {
            RecordedBody::Unreadable("exactBodyFrom file body is not captured")
        } else {
            body_from_bytes(&request.body)
        };
        debug_assert!(headers
            .iter()
            .all(|(k, v)| !CREDENTIAL_HEADERS.contains(&k.as_str()) || v.is_none()));
        debug_assert!(match &body {
            RecordedBody::Text(s) => s.len() <= MAX_CAPTURED_BODY_BYTES,
            _ => true,
        });
        Self {
            method: request.method.to_ascii_uppercase(),
            headers,
            body,
        }
    }

    fn write_json(&self, out: &mut String) {
        out.push_str("{\"method\":");
        crate::json::quote(&self.method, out);
        out.push_str(",\"headers\":{");
        for (j, (k, v)) in self.headers.iter().enumerate() {
            if j > 0 {
                out.push(',');
            }
            crate::json::quote(k, out);
            out.push(':');
            match v {
                Some(val) => crate::json::quote(val, out),
                None => out.push_str("null"),
            }
        }
        out.push_str("},\"body\":");
        match &self.body {
            RecordedBody::Text(text) => crate::json::quote(text, out),
            RecordedBody::OverLimit(n) => {
                out.push_str(&format!("null,\"bodyOverLimit\":true,\"bodyBytes\":{n}"));
            }
            RecordedBody::Binary(n) => {
                out.push_str(&format!("null,\"bodyBinary\":true,\"bodyBytes\":{n}"));
            }
            RecordedBody::Unreadable(reason) => {
                out.push_str("null,\"bodyUnreadable\":");
                crate::json::quote(reason, out);
            }
        }
        out.push('}');
    }
}

#[derive(Debug, Clone)]
struct FetchRecord {
    prefix: String,
    method: Option<String>,
    times: u32,
    last_seq: u64,
    last: Arc<RecordedRequest>,
}

#[derive(Debug, Default)]
pub(super) struct FetchLog {
    records: Vec<FetchRecord>,
}

impl FetchLog {
    pub(super) fn record(
        &mut self,
        prefix: &str,
        method: Option<&str>,
        seq: u64,
        request: Arc<RecordedRequest>,
    ) {
        let norm = method.map(str::to_ascii_uppercase);
        if let Some(rec) = self
            .records
            .iter_mut()
            .find(|r| exact_grants::same_fault_prefix(&r.prefix, prefix) && r.method == norm)
        {
            rec.times = rec.times.saturating_add(1);
            if seq >= rec.last_seq {
                rec.last_seq = seq;
                rec.last = request;
            }
        } else {
            self.records.push(FetchRecord {
                prefix: prefix.to_string(),
                method: norm,
                times: 1,
                last_seq: seq,
                last: request,
            });
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// `state.fetches`: each fixture's count, and with `reveal` its last request.
    pub(super) fn to_json(&self, reveal: bool) -> String {
        let mut out = String::from("[");
        for (i, rec) in self.records.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("{\"prefix\":");
            crate::json::quote(&rec.prefix, &mut out);
            if let Some(method) = &rec.method {
                out.push_str(",\"method\":");
                crate::json::quote(method, &mut out);
            }
            out.push_str(&format!(",\"times\":{}", rec.times));
            if reveal {
                out.push_str(",\"last\":");
                rec.last.write_json(&mut out);
            }
            out.push('}');
        }
        out.push(']');
        out
    }
}
