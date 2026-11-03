//! Server-Sent Event parsing for the OpenCode event stream.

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
    let mut data_lines: Vec<String> = Vec::new();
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
