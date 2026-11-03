//! Server-sent event stream with reconnect and deduplication.
//!
//! The OpenCode event stream carries an event id. On reconnect the client
//! asks the server to resume after the last id it saw, and it also keeps a
//! bounded set of recently seen ids so a server that ignores the `after`
//! parameter cannot deliver the same event twice.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use xeloxy_core::{Result, XeloxyError};

/// One decoded SSE frame.
#[derive(Debug, Clone, PartialEq)]
pub struct SseEvent {
    /// Optional `event:` name.
    pub event: Option<String>,
    /// Concatenated `data:` payload.
    pub data: String,
}

/// Parse a single SSE line. Returns `None` for comments, blanks and
/// unrelated fields.
pub fn parse_sse_line(line: &str) -> Option<SseEvent> {
    let line = line.trim_end_matches(['\r', '\n']);
    if line.is_empty() || line.starts_with(':') {
        return None;
    }
    if let Some(rest) = line.strip_prefix("event:") {
        return Some(SseEvent {
            event: Some(rest.trim().to_string()),
            data: String::new(),
        });
    }
    if let Some(rest) = line.strip_prefix("data:") {
        return Some(SseEvent {
            event: None,
            data: rest.trim_start().to_string(),
        });
    }
    None
}

/// Parse a full SSE block (one or more lines) into a single event.
pub fn parse_sse_block(block: &str) -> Option<SseEvent> {
    let mut event = None;
    let mut data_lines = Vec::new();
    for line in block.lines() {
        match parse_sse_line(line) {
            Some(SseEvent {
                event: Some(name), ..
            }) => event = Some(name),
            Some(SseEvent { data, .. }) => data_lines.push(data),
            None => {}
        }
    }
    if event.is_none() && data_lines.is_empty() {
        return None;
    }
    Some(SseEvent {
        event,
        data: data_lines.join("\n"),
    })
}

/// One event from the OpenCode stream.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ServerEvent {
    /// Event id, used for resume and deduplication.
    pub id: String,
    /// Event type, e.g. `server.connected`, `message.part.updated`.
    #[serde(rename = "type")]
    pub kind: String,
    /// Event payload.
    #[serde(default)]
    pub properties: serde_json::Value,
}

/// Tracks the last seen event id and recently delivered ids.
#[derive(Debug, Clone)]
pub struct EventCursor {
    last_id: Option<String>,
    seen: VecDeque<String>,
    capacity: usize,
}

impl Default for EventCursor {
    fn default() -> Self {
        Self::new(512)
    }
}

impl EventCursor {
    /// Build a cursor that remembers `capacity` recent ids.
    pub fn new(capacity: usize) -> Self {
        Self {
            last_id: None,
            seen: VecDeque::with_capacity(capacity.min(1024)),
            capacity: capacity.max(1),
        }
    }

    /// The id to resume after.
    pub fn last_id(&self) -> Option<&str> {
        self.last_id.as_deref()
    }

    /// Whether this event was already delivered.
    pub fn is_duplicate(&self, id: &str) -> bool {
        self.seen.iter().any(|seen| seen == id)
    }

    /// Record a delivered event id.
    pub fn record(&mut self, id: &str) {
        if id.is_empty() {
            return;
        }
        self.last_id = Some(id.to_string());
        if !self.seen.iter().any(|seen| seen == id) {
            self.seen.push_back(id.to_string());
            while self.seen.len() > self.capacity {
                self.seen.pop_front();
            }
        }
    }

    /// Forget the cursor (used when switching sessions).
    pub fn reset(&mut self) {
        self.last_id = None;
        self.seen.clear();
    }
}

/// Read an SSE stream, yielding deduplicated events.
///
/// The stream ends when the server closes it; the caller decides whether to
/// reconnect.
pub async fn read_events(
    response: reqwest::Response,
    cursor: &mut EventCursor,
) -> Result<Vec<ServerEvent>> {
    let mut events = Vec::new();
    let mut response = response;

    let mut data_lines: Vec<String> = Vec::new();
    let mut event_id: Option<String> = None;
    let mut buffer = String::new();

    loop {
        // `reqwest::Response` is a byte stream, not an `AsyncRead`, so the
        // chunk loop below assembles lines by hand.
        let chunk = response
            .chunk()
            .await
            .map_err(|e| XeloxyError::Engine(format!("event stream read failed: {e}")))?;
        let Some(chunk) = chunk else {
            break;
        };

        buffer.push_str(&String::from_utf8_lossy(&chunk));

        while let Some(idx) = buffer.find('\n') {
            let line: String = buffer.drain(..=idx).collect();
            let trimmed = line.trim_end_matches(['\r', '\n']);

            if trimmed.is_empty() {
                // Blank line terminates an event.
                if !data_lines.is_empty() {
                    let payload = data_lines.join("\n");
                    data_lines.clear();
                    let id = event_id.take().unwrap_or_default();
                    if let Some(event) = parse_event(&id, &payload) {
                        if !cursor.is_duplicate(&event.id) {
                            cursor.record(&event.id);
                            events.push(event);
                        }
                    }
                }
                continue;
            }

            if let Some(rest) = trimmed.strip_prefix("id:") {
                event_id = Some(rest.trim().to_string());
            } else if let Some(rest) = trimmed.strip_prefix("data:") {
                data_lines.push(rest.trim_start().to_string());
            }
        }
    }

    // A final event without a trailing blank line.
    if !data_lines.is_empty() {
        let payload = data_lines.join("\n");
        let id = event_id.take().unwrap_or_default();
        if let Some(event) = parse_event(&id, &payload) {
            if !cursor.is_duplicate(&event.id) {
                cursor.record(&event.id);
                events.push(event);
            }
        }
    }

    Ok(events)
}

/// Parse one SSE payload into an event.
fn parse_event(id: &str, payload: &str) -> Option<ServerEvent> {
    let value: serde_json::Value = serde_json::from_str(payload).ok()?;
    let event_id = value
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| id.to_string());
    let kind = value
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string();
    let properties = value.get("properties").cloned().unwrap_or_default();

    Some(ServerEvent {
        id: event_id,
        kind,
        properties,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_detects_duplicates() {
        let mut cursor = EventCursor::new(4);
        assert!(!cursor.is_duplicate("evt_1"));
        cursor.record("evt_1");
        assert!(cursor.is_duplicate("evt_1"));
        assert_eq!(cursor.last_id(), Some("evt_1"));
    }

    #[test]
    fn cursor_forgets_old_ids_beyond_capacity() {
        let mut cursor = EventCursor::new(2);
        cursor.record("a");
        cursor.record("b");
        cursor.record("c");
        assert!(!cursor.is_duplicate("a"));
        assert!(cursor.is_duplicate("b"));
        assert!(cursor.is_duplicate("c"));
    }

    #[test]
    fn cursor_reset_clears_state() {
        let mut cursor = EventCursor::default();
        cursor.record("evt_1");
        cursor.reset();
        assert!(!cursor.is_duplicate("evt_1"));
        assert_eq!(cursor.last_id(), None);
    }

    #[test]
    fn parses_an_event_payload() {
        let event = parse_event(
            "",
            r#"{"id":"evt_1","type":"server.connected","properties":{}}"#,
        )
        .unwrap();
        assert_eq!(event.id, "evt_1");
        assert_eq!(event.kind, "server.connected");
    }

    #[test]
    fn ignores_malformed_payloads() {
        assert!(parse_event("evt_1", "not json").is_none());
    }
}
