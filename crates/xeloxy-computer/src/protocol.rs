use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fmt;

pub const MAX_ACTIONS: usize = 8;
pub const MAX_TEXT_CHARS: usize = 8_000;
pub const MAX_KEY_CHARS: usize = 16;
pub const MAX_DRAG_POINTS: usize = 256;
pub const MAX_WAIT_MS: u64 = 5_000;
pub const MAX_DRAG_MS: u64 = 5_000;
pub const MAX_SCROLL_DELTA: i32 = 12_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidArguments,
    UnsupportedAction,
    TargetUnknown,
    TargetMoved,
    TargetClosed,
    ObservationRequired,
    ObservationExpired,
    OutOfBounds,
    PersonInterrupted,
    DispatchUncertain,
    CleanupPending,
    Cancelled,
    UnsupportedPlatform,
}

impl ErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidArguments => "invalid_arguments",
            Self::UnsupportedAction => "unsupported_action",
            Self::TargetUnknown => "target_unknown",
            Self::TargetMoved => "target_moved",
            Self::TargetClosed => "target_closed",
            Self::ObservationRequired => "observation_required",
            Self::ObservationExpired => "observation_expired",
            Self::OutOfBounds => "out_of_bounds",
            Self::PersonInterrupted => "person_interrupted",
            Self::DispatchUncertain => "dispatch_uncertain",
            Self::CleanupPending => "cleanup_pending",
            Self::Cancelled => "cancelled",
            Self::UnsupportedPlatform => "unsupported_platform",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Clone, Debug)]
pub struct HelperError {
    pub code: ErrorCode,
    pub message: String,
    pub details: Map<String, Value>,
}

impl HelperError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: Map::new(),
        }
    }

    pub fn with_detail(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.details.insert(key.into(), value.into());
        self
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidArguments, message)
    }

    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::UnsupportedAction, message)
    }
}

impl fmt::Display for HelperError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for HelperError {}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ErrorPayload {
    pub code: ErrorCode,
    pub message: String,
    #[serde(default, flatten)]
    pub details: Map<String, Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Response {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorPayload>,
}

impl Response {
    pub fn success(id: Option<String>, result: Value) -> Self {
        Self {
            id,
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    pub fn failure(id: Option<String>, error: HelperError) -> Self {
        Self {
            id,
            ok: false,
            result: None,
            error: Some(ErrorPayload {
                code: error.code,
                message: error.message,
                details: error.details,
            }),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct WindowIdentity {
    /// Decimal string to avoid cross-language integer precision loss.
    pub hwnd: String,
    pub pid: u32,
    /// Win32 process creation FILETIME as a decimal string.
    pub process_start_time: String,
}

#[derive(Deserialize)]
struct RawWindowIdentity {
    hwnd: String,
    pid: u32,
    process_start_time: String,
}

impl TryFrom<RawWindowIdentity> for WindowIdentity {
    type Error = HelperError;

    fn try_from(raw: RawWindowIdentity) -> Result<Self, Self::Error> {
        let hwnd = raw
            .hwnd
            .parse::<u64>()
            .map_err(|_| HelperError::invalid("target.hwnd must be a decimal string"))?;
        let process_start_time = raw.process_start_time.parse::<u64>().map_err(|_| {
            HelperError::invalid("target.process_start_time must be a decimal string")
        })?;

        if hwnd == 0 || hwnd > isize::MAX as u64 {
            return Err(HelperError::invalid("target.hwnd is out of range"));
        }
        if raw.pid == 0 {
            return Err(HelperError::invalid("target.pid must be non-zero"));
        }
        if process_start_time == 0 {
            return Err(HelperError::invalid(
                "target.process_start_time must be non-zero",
            ));
        }

        Ok(Self {
            hwnd: raw.hwnd,
            pid: raw.pid,
            process_start_time: raw.process_start_time,
        })
    }
}

impl From<WindowIdentity> for RawWindowIdentity {
    fn from(value: WindowIdentity) -> Self {
        Self {
            hwnd: value.hwnd,
            pid: value.pid,
            process_start_time: value.process_start_time,
        }
    }
}

impl<'de> Deserialize<'de> for WindowIdentity {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = RawWindowIdentity::deserialize(deserializer)?;
        WindowIdentity::try_from(raw).map_err(serde::de::Error::custom)
    }
}

impl WindowIdentity {
    pub fn new(hwnd: u64, pid: u32, process_start_time: u64) -> Self {
        Self {
            hwnd: hwnd.to_string(),
            pid,
            process_start_time: process_start_time.to_string(),
        }
    }

    pub fn hwnd_value(&self) -> Result<u64, HelperError> {
        self.hwnd
            .parse::<u64>()
            .map_err(|_| HelperError::invalid("target.hwnd is invalid"))
    }

    pub fn process_start_time_value(&self) -> Result<u64, HelperError> {
        self.process_start_time
            .parse::<u64>()
            .map_err(|_| HelperError::invalid("target.process_start_time is invalid"))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PhysicalRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WindowInfo {
    pub target: WindowIdentity,
    pub title: String,
    pub bounds: PhysicalRect,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppInfo {
    pub target: WindowIdentity,
    pub title: String,
    pub executable_path: String,
}

/// A rectangle in capture-relative physical pixels.
///
/// The rectangle is validated against the source frame before any crop is
/// attempted, so an out-of-range request never reaches the encoder.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl CropRect {
    /// The smallest crop that is still useful.
    pub const MIN_EDGE: u32 = 8;

    /// Whether the rectangle is inside `frame_width` by `frame_height`.
    ///
    /// The additions are checked, so a rectangle whose right or bottom edge
    /// would wrap is rejected rather than silently cropped.
    pub fn fits(&self, frame_width: u32, frame_height: u32) -> bool {
        if self.width < Self::MIN_EDGE || self.height < Self::MIN_EDGE {
            return false;
        }
        match self.x.checked_add(self.width) {
            Some(right) if right <= frame_width => {}
            _ => return false,
        }
        match self.y.checked_add(self.height) {
            Some(bottom) if bottom <= frame_height => {}
            _ => return false,
        }
        true
    }
}

/// The wire shape of a capture result.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CaptureResult {
    pub target: WindowIdentity,
    pub frame_id: String,
    pub width: u32,
    pub height: u32,
    pub bounds: PhysicalRect,
    pub coordinate_space: String,
    pub png_base64: String,
}

/// The wire shape of a zoom result.
///
/// The zoom is a crop of one retained source frame, so it names that source
/// and never replaces it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ZoomResult {
    pub target: WindowIdentity,
    pub source_frame_id: String,
    pub frame_id: String,
    pub width: u32,
    pub height: u32,
    pub bounds: PhysicalRect,
    pub coordinate_space: String,
    pub zoom_factor: f64,
    pub png_base64: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Move {
        x: i32,
        y: i32,
    },
    Click {
        x: i32,
        y: i32,
    },
    DoubleClick {
        x: i32,
        y: i32,
    },
    TripleClick {
        x: i32,
        y: i32,
    },
    RightClick {
        x: i32,
        y: i32,
    },
    Scroll {
        x: i32,
        y: i32,
        #[serde(default)]
        delta_x: i32,
        #[serde(default)]
        delta_y: i32,
    },
    Drag {
        points: Vec<Point>,
        #[serde(default = "default_drag_duration_ms")]
        duration_ms: u64,
    },
    Type {
        text: String,
    },
    Key {
        key: String,
    },
    Wait {
        duration_ms: u64,
    },
}

fn default_drag_duration_ms() -> u64 {
    100
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Modifier {
    Control,
    Alt,
    Shift,
    Windows,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NamedKey {
    Enter,
    Tab,
    Escape,
    Space,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum KeyBase {
    Character(char),
    Named(NamedKey),
    Function(u8),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KeyChord {
    pub modifiers: Vec<Modifier>,
    pub key: KeyBase,
}

pub fn parse_key_chord(value: &str) -> Result<KeyChord, HelperError> {
    if value.is_empty() {
        return Err(HelperError::invalid("key must not be empty"));
    }
    if value.chars().count() > MAX_KEY_CHARS {
        return Err(HelperError::invalid("key exceeds the 16-character limit"));
    }

    let parts: Vec<&str> = value.split('+').collect();
    if parts.iter().any(|part| part.is_empty()) {
        return Err(HelperError::invalid(
            "key chord contains an empty component",
        ));
    }

    let (base, modifier_parts) = parts
        .split_last()
        .expect("split always returns at least one component");
    let mut modifiers = Vec::new();
    for modifier in modifier_parts {
        let parsed = match modifier.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => Modifier::Control,
            "alt" => Modifier::Alt,
            "shift" => Modifier::Shift,
            "win" | "windows" | "meta" => Modifier::Windows,
            _ => return Err(HelperError::unsupported("unsupported key modifier")),
        };
        if modifiers.contains(&parsed) {
            return Err(HelperError::invalid("key chord repeats a modifier"));
        }
        modifiers.push(parsed);
    }

    let lower = base.to_ascii_lowercase();
    let key = match lower.as_str() {
        "enter" | "return" => KeyBase::Named(NamedKey::Enter),
        "tab" => KeyBase::Named(NamedKey::Tab),
        "escape" | "esc" => KeyBase::Named(NamedKey::Escape),
        "space" => KeyBase::Named(NamedKey::Space),
        "backspace" => KeyBase::Named(NamedKey::Backspace),
        "delete" | "del" => KeyBase::Named(NamedKey::Delete),
        "insert" | "ins" => KeyBase::Named(NamedKey::Insert),
        "home" => KeyBase::Named(NamedKey::Home),
        "end" => KeyBase::Named(NamedKey::End),
        "pageup" => KeyBase::Named(NamedKey::PageUp),
        "pagedown" => KeyBase::Named(NamedKey::PageDown),
        "up" => KeyBase::Named(NamedKey::Up),
        "down" => KeyBase::Named(NamedKey::Down),
        "left" => KeyBase::Named(NamedKey::Left),
        "right" => KeyBase::Named(NamedKey::Right),
        _ => {
            if let Some(number) = lower.strip_prefix('f') {
                if let Ok(number) = number.parse::<u8>() {
                    if (1..=24).contains(&number) {
                        KeyBase::Function(number)
                    } else {
                        return Err(HelperError::unsupported("unsupported function key"));
                    }
                } else if base.chars().count() == 1 {
                    KeyBase::Character(base.chars().next().expect("one character"))
                } else {
                    return Err(HelperError::unsupported("unsupported key name"));
                }
            } else if base.chars().count() == 1 {
                KeyBase::Character(base.chars().next().expect("one character"))
            } else {
                return Err(HelperError::unsupported("unsupported key name"));
            }
        }
    };

    Ok(KeyChord { modifiers, key })
}

pub fn parse_actions(values: &[Value]) -> Result<Vec<Action>, HelperError> {
    if values.is_empty() {
        return Err(HelperError::invalid(
            "actions must contain at least one action",
        ));
    }
    if values.len() > MAX_ACTIONS {
        return Err(HelperError::invalid("actions exceeds the 8-action limit"));
    }

    let mut actions = Vec::with_capacity(values.len());
    for value in values {
        let action_name = value
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| HelperError::invalid("each action requires a string action field"))?;
        const KNOWN: &[&str] = &[
            "move",
            "click",
            "double_click",
            "triple_click",
            "right_click",
            "scroll",
            "drag",
            "type",
            "key",
            "wait",
        ];
        if !KNOWN.contains(&action_name) {
            return Err(HelperError::unsupported(format!(
                "unsupported action: {action_name}"
            )));
        }
        let action: Action = serde_json::from_value(value.clone())
            .map_err(|error| HelperError::invalid(format!("malformed action: {error}")))?;
        actions.push(action);
    }

    validate_actions(&actions)?;
    Ok(actions)
}

pub fn validate_actions(actions: &[Action]) -> Result<(), HelperError> {
    if actions.is_empty() {
        return Err(HelperError::invalid(
            "actions must contain at least one action",
        ));
    }
    if actions.len() > MAX_ACTIONS {
        return Err(HelperError::invalid("actions exceeds the 8-action limit"));
    }

    for action in actions {
        match action {
            Action::Type { text } => {
                let length = text.chars().count();
                if length == 0 {
                    return Err(HelperError::invalid("type text must not be empty"));
                }
                if length > MAX_TEXT_CHARS {
                    return Err(HelperError::invalid(
                        "type text exceeds the 8000-character limit",
                    ));
                }
            }
            Action::Key { key } => {
                parse_key_chord(key)?;
            }
            Action::Drag {
                points,
                duration_ms,
            } => {
                if points.len() < 2 {
                    return Err(HelperError::invalid("drag requires at least two points"));
                }
                if points.len() > MAX_DRAG_POINTS {
                    return Err(HelperError::invalid("drag exceeds the 256-point limit"));
                }
                if *duration_ms > MAX_DRAG_MS {
                    return Err(HelperError::invalid(
                        "drag duration exceeds the 5000-millisecond limit",
                    ));
                }
            }
            Action::Wait { duration_ms } => {
                if *duration_ms > MAX_WAIT_MS {
                    return Err(HelperError::invalid(
                        "wait duration exceeds the 5000-millisecond limit",
                    ));
                }
            }
            Action::Scroll {
                delta_x, delta_y, ..
            } => {
                if delta_x.unsigned_abs() > MAX_SCROLL_DELTA as u32
                    || delta_y.unsigned_abs() > MAX_SCROLL_DELTA as u32
                {
                    return Err(HelperError::invalid("scroll delta is out of range"));
                }
                if *delta_x == 0 && *delta_y == 0 {
                    return Err(HelperError::invalid(
                        "scroll requires a non-zero delta_x or delta_y",
                    ));
                }
            }
            Action::Move { .. }
            | Action::Click { .. }
            | Action::DoubleClick { .. }
            | Action::TripleClick { .. }
            | Action::RightClick { .. } => {}
        }
    }

    Ok(())
}

pub fn validate_coordinates(actions: &[Action], bounds: &PhysicalRect) -> Result<(), HelperError> {
    let check_point = |point: Point| -> Result<(), HelperError> {
        if point.x < 0
            || point.y < 0
            || point.x >= bounds.width as i32
            || point.y >= bounds.height as i32
        {
            return Err(HelperError::new(
                ErrorCode::OutOfBounds,
                "coordinate is outside the physical capture bounds",
            ));
        }
        Ok(())
    };

    for action in actions {
        match action {
            Action::Move { x, y }
            | Action::Click { x, y }
            | Action::DoubleClick { x, y }
            | Action::TripleClick { x, y }
            | Action::RightClick { x, y }
            | Action::Scroll { x, y, .. } => check_point(Point { x: *x, y: *y })?,
            Action::Drag { points, .. } => {
                for point in points {
                    check_point(*point)?;
                }
            }
            Action::Type { .. } | Action::Key { .. } | Action::Wait { .. } => {}
        }
    }

    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Windows,
    Apps,
    Focus {
        target: WindowIdentity,
    },
    Capture {
        target: WindowIdentity,
    },
    Input {
        target: WindowIdentity,
        frame_id: String,
        actions: Vec<Action>,
    },
    Status,
    Cancel,
    Pause,
    Resume,
    Close,
    Zoom {
        target: WindowIdentity,
        source_frame_id: String,
        rect: CropRect,
    },
}

#[derive(Clone, Debug)]
pub struct ParsedRequest {
    pub id: Option<String>,
    pub command: Command,
}

#[derive(Deserialize)]
struct RawEnvelope {
    id: Option<String>,
    command: String,
    #[serde(flatten)]
    fields: Map<String, Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TargetFields {
    target: WindowIdentity,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InputFields {
    target: WindowIdentity,
    frame_id: String,
    actions: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ZoomFields {
    target: WindowIdentity,
    source_frame_id: String,
    rect: CropRect,
}

pub fn parse_request(value: Value) -> Result<ParsedRequest, (Option<String>, HelperError)> {
    let tentative_id = value
        .as_object()
        .and_then(|object| object.get("id"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    let envelope: RawEnvelope = serde_json::from_value(value).map_err(|error| {
        (
            tentative_id.clone(),
            HelperError::invalid(format!("invalid request envelope: {error}")),
        )
    })?;

    let no_fields = |command: &str| -> Result<(), HelperError> {
        if envelope.fields.is_empty() {
            Ok(())
        } else {
            Err(HelperError::invalid(format!(
                "{command} does not accept command-specific fields"
            )))
        }
    };

    let command = match envelope.command.as_str() {
        "windows" => {
            no_fields("windows").map_err(|error| (envelope.id.clone(), error))?;
            Command::Windows
        }
        "apps" => {
            no_fields("apps").map_err(|error| (envelope.id.clone(), error))?;
            Command::Apps
        }
        "focus" => {
            let fields: TargetFields = serde_json::from_value(Value::Object(envelope.fields))
                .map_err(|error| {
                    (
                        envelope.id.clone(),
                        HelperError::invalid(format!("invalid focus request: {error}")),
                    )
                })?;
            Command::Focus {
                target: fields.target,
            }
        }
        "capture" => {
            let fields: TargetFields = serde_json::from_value(Value::Object(envelope.fields))
                .map_err(|error| {
                    (
                        envelope.id.clone(),
                        HelperError::invalid(format!("invalid capture request: {error}")),
                    )
                })?;
            Command::Capture {
                target: fields.target,
            }
        }
        "input" => {
            let fields: InputFields = serde_json::from_value(Value::Object(envelope.fields))
                .map_err(|error| {
                    (
                        envelope.id.clone(),
                        HelperError::invalid(format!("invalid input request: {error}")),
                    )
                })?;
            if fields.frame_id.is_empty() {
                return Err((
                    envelope.id.clone(),
                    HelperError::invalid("input frame_id must not be empty"),
                ));
            }
            let actions =
                parse_actions(&fields.actions).map_err(|error| (envelope.id.clone(), error))?;
            Command::Input {
                target: fields.target,
                frame_id: fields.frame_id,
                actions,
            }
        }
        "status" => {
            no_fields("status").map_err(|error| (envelope.id.clone(), error))?;
            Command::Status
        }
        "cancel" => {
            no_fields("cancel").map_err(|error| (envelope.id.clone(), error))?;
            Command::Cancel
        }
        "pause" => {
            no_fields("pause").map_err(|error| (envelope.id.clone(), error))?;
            Command::Pause
        }
        "resume" => {
            no_fields("resume").map_err(|error| (envelope.id.clone(), error))?;
            Command::Resume
        }
        "close" => {
            no_fields("close").map_err(|error| (envelope.id.clone(), error))?;
            Command::Close
        }
        "zoom" => {
            let fields: ZoomFields = serde_json::from_value(Value::Object(envelope.fields))
                .map_err(|error| {
                    (
                        envelope.id.clone(),
                        HelperError::invalid(format!("invalid zoom request: {error}")),
                    )
                })?;
            if fields.source_frame_id.is_empty() {
                return Err((
                    envelope.id.clone(),
                    HelperError::invalid("zoom source_frame_id must not be empty"),
                ));
            }
            if fields.rect.width == 0 || fields.rect.height == 0 {
                return Err((
                    envelope.id.clone(),
                    HelperError::invalid("zoom rectangle must have a non-zero width and height"),
                ));
            }
            Command::Zoom {
                target: fields.target,
                source_frame_id: fields.source_frame_id,
                rect: fields.rect,
            }
        }
        unknown => {
            return Err((
                envelope.id.clone(),
                HelperError::unsupported(format!("unsupported command: {unknown}")),
            ));
        }
    };

    Ok(ParsedRequest {
        id: envelope.id,
        command,
    })
}

pub const SUPPORTED_COMMANDS: &[&str] = &[
    "windows", "apps", "focus", "capture", "input", "status", "cancel", "pause", "resume", "close",
    "zoom",
];

pub const SUPPORTED_ACTIONS: &[&str] = &[
    "move",
    "click",
    "double_click",
    "triple_click",
    "right_click",
    "scroll",
    "drag",
    "type",
    "key",
    "wait",
];

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn identity_is_an_object_with_lossless_decimal_fields() {
        let identity = WindowIdentity::new(123, 456, 789);
        let value = serde_json::to_value(&identity).expect("serialize identity");
        assert_eq!(
            value,
            json!({
                "hwnd": "123",
                "pid": 456,
                "process_start_time": "789"
            })
        );
    }

    #[test]
    fn extreme_scroll_deltas_are_rejected_without_panicking() {
        // i32::MIN.abs() panics in debug builds and wraps negative in
        // release, which used to let the most extreme delta through.
        for delta in [i32::MIN, i32::MAX, MAX_SCROLL_DELTA + 1] {
            let actions = [Action::Scroll {
                x: 0,
                y: 0,
                delta_x: 0,
                delta_y: delta,
            }];
            assert!(validate_actions(&actions).is_err(), "delta {delta}");
        }
        let actions = [Action::Scroll {
            x: 0,
            y: 0,
            delta_x: 0,
            delta_y: -120,
        }];
        assert!(validate_actions(&actions).is_ok());
    }

    #[test]
    fn pid_only_target_is_rejected() {
        let error = serde_json::from_value::<WindowIdentity>(json!({"pid": 42}))
            .expect_err("PID-only identity must fail");
        assert!(error.to_string().contains("missing field"));
    }

    #[test]
    fn action_limit_is_enforced_before_dispatch() {
        let action = json!({"action": "wait", "duration_ms": 1});
        let values = vec![action; MAX_ACTIONS + 1];
        let error = parse_actions(&values).expect_err("nine actions must fail");
        assert_eq!(error.code, ErrorCode::InvalidArguments);
    }

    #[test]
    fn unknown_action_is_explicitly_unsupported() {
        let error =
            parse_actions(&[json!({"action": "teleport"})]).expect_err("unknown action must fail");
        assert_eq!(error.code, ErrorCode::UnsupportedAction);
    }

    #[test]
    fn text_and_key_limits_are_enforced() {
        let text = "a".repeat(MAX_TEXT_CHARS);
        assert!(parse_actions(&[json!({"action": "type", "text": text})]).is_ok());
        let text = "a".repeat(MAX_TEXT_CHARS + 1);
        assert!(parse_actions(&[json!({"action": "type", "text": text})]).is_err());

        assert!(parse_actions(&[json!({"action": "key", "key": "ctrl+shift+a"})]).is_ok());
        let error = parse_actions(&[json!({"action": "key", "key": "a".repeat(17)})])
            .expect_err("long key must fail");
        assert_eq!(error.code, ErrorCode::InvalidArguments);
    }

    #[test]
    fn drag_point_limit_is_enforced() {
        let points: Vec<Point> = (0..MAX_DRAG_POINTS)
            .map(|index| Point {
                x: index as i32,
                y: 0,
            })
            .collect();
        assert!(parse_actions(&[json!({"action": "drag", "points": points})]).is_ok());

        let points: Vec<Point> = (0..=MAX_DRAG_POINTS)
            .map(|index| Point {
                x: index as i32,
                y: 0,
            })
            .collect();
        assert!(parse_actions(&[json!({"action": "drag", "points": points})]).is_err());
    }

    #[test]
    fn coordinates_must_be_inside_physical_capture_bounds() {
        let bounds = PhysicalRect {
            x: 100,
            y: 200,
            width: 800,
            height: 600,
        };
        assert!(validate_coordinates(&[Action::Click { x: 0, y: 0 }], &bounds).is_ok());
        assert!(validate_coordinates(&[Action::Click { x: 800, y: 599 }], &bounds).is_err());
        assert!(validate_coordinates(&[Action::Click { x: -1, y: 0 }], &bounds).is_err());
    }

    #[test]
    fn person_interruption_error_keeps_replay_metadata() {
        let error = HelperError::new(ErrorCode::PersonInterrupted, "person input detected")
            .with_detail("may_have_acted", true)
            .with_detail("actions_replayed", false);
        let response = Response::failure(Some("1".into()), error);
        let value = serde_json::to_value(response).expect("serialize response");
        assert_eq!(value["ok"], false);
        assert_eq!(value["error"]["code"], "person_interrupted");
        assert_eq!(value["error"]["may_have_acted"], true);
        assert_eq!(value["error"]["actions_replayed"], false);
    }

    #[test]
    fn zoom_command_parses_with_target_source_frame_and_rectangle() {
        let request = parse_request(serde_json::json!({
            "id": "7",
            "command": "zoom",
            "target": {"hwnd": "100", "pid": 42, "process_start_time": "999"},
            "source_frame_id": "frame-1",
            "rect": {"x": 4, "y": 6, "width": 16, "height": 12}
        }))
        .expect("zoom request must parse");
        assert_eq!(request.id.as_deref(), Some("7"));
        match request.command {
            Command::Zoom {
                target,
                source_frame_id,
                rect,
            } => {
                assert_eq!(target.hwnd, "100");
                assert_eq!(target.pid, 42);
                assert_eq!(target.process_start_time, "999");
                assert_eq!(source_frame_id, "frame-1");
                assert_eq!(rect.x, 4);
                assert_eq!(rect.y, 6);
                assert_eq!(rect.width, 16);
                assert_eq!(rect.height, 12);
            }
            other => panic!("expected Zoom command, got {other:?}"),
        }
    }

    #[test]
    fn the_old_scalar_zoom_is_refused() {
        let result = parse_request(serde_json::json!({
            "id": "8",
            "command": "zoom",
            "target": {"hwnd": "100", "pid": 42, "process_start_time": "999"},
            "factor": 2.0
        }));
        assert!(result.is_err());
    }

    #[test]
    fn a_zero_sized_zoom_rectangle_is_refused() {
        let result = parse_request(serde_json::json!({
            "id": "9",
            "command": "zoom",
            "target": {"hwnd": "100", "pid": 42, "process_start_time": "999"},
            "source_frame_id": "frame-1",
            "rect": {"x": 0, "y": 0, "width": 0, "height": 12}
        }));
        assert!(result.is_err());
    }

    #[test]
    fn a_response_deserializes_with_its_id_and_result() {
        let value = serde_json::json!({
            "id": "10",
            "ok": true,
            "result": {"paused": true}
        });
        let response: Response = serde_json::from_value(value).expect("the response deserializes");
        assert_eq!(response.id.as_deref(), Some("10"));
        assert!(response.ok);
        assert_eq!(response.result.expect("a result")["paused"], true);
        assert!(response.error.is_none());
    }

    #[test]
    fn an_error_response_deserializes_with_its_flattened_details() {
        let value = serde_json::json!({
            "id": "11",
            "ok": false,
            "error": {
                "code": "person_interrupted",
                "message": "person input detected",
                "may_have_acted": true,
                "actions_replayed": false
            }
        });
        let response: Response = serde_json::from_value(value).expect("the response deserializes");
        assert!(!response.ok);
        let error = response.error.expect("an error");
        assert_eq!(error.code, ErrorCode::PersonInterrupted);
        assert_eq!(error.details["may_have_acted"], true);
        assert_eq!(error.details["actions_replayed"], false);
    }

    #[test]
    fn every_stable_error_code_round_trips() {
        for code in [
            ErrorCode::InvalidArguments,
            ErrorCode::UnsupportedAction,
            ErrorCode::TargetUnknown,
            ErrorCode::TargetMoved,
            ErrorCode::TargetClosed,
            ErrorCode::ObservationRequired,
            ErrorCode::ObservationExpired,
            ErrorCode::OutOfBounds,
            ErrorCode::PersonInterrupted,
            ErrorCode::DispatchUncertain,
            ErrorCode::CleanupPending,
            ErrorCode::Cancelled,
            ErrorCode::UnsupportedPlatform,
        ] {
            let value = serde_json::to_value(code).expect("the code serializes");
            let parsed: ErrorCode = serde_json::from_value(value).expect("the code deserializes");
            assert_eq!(parsed, code);
        }
    }

    #[test]
    fn a_crop_rectangle_is_checked_against_the_frame() {
        let rect = CropRect {
            x: 4,
            y: 6,
            width: 16,
            height: 12,
        };
        assert!(rect.fits(32, 32));
        assert!(rect.fits(20, 32));
        assert!(!rect.fits(19, 32));
        assert!(rect.fits(32, 18));
        assert!(!rect.fits(32, 17));
        assert!(!CropRect {
            x: 0,
            y: 0,
            width: 4,
            height: 4,
        }
        .fits(32, 32));
    }

    #[test]
    fn pause_resume_close_commands_parse_without_fields() {
        for (cmd, expected) in [
            ("pause", Command::Pause),
            ("resume", Command::Resume),
            ("close", Command::Close),
        ] {
            let request = parse_request(serde_json::json!({
                "id": "9",
                "command": cmd
            }))
            .expect("{cmd} request must parse");
            assert_eq!(request.id.as_deref(), Some("9"));
            assert_eq!(request.command, expected);
        }
    }

    #[test]
    fn supported_commands_includes_lifecycle_commands() {
        assert!(SUPPORTED_COMMANDS.contains(&"pause"));
        assert!(SUPPORTED_COMMANDS.contains(&"resume"));
        assert!(SUPPORTED_COMMANDS.contains(&"close"));
        assert!(SUPPORTED_COMMANDS.contains(&"zoom"));
    }
}
