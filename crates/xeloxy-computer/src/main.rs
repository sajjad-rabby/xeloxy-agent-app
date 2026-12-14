use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::json;
use std::io::{self, BufRead, BufReader, Write};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use xeloxy_computer::helper::Helper;
use xeloxy_computer::protocol::{
    parse_request, CaptureResult, Command, ErrorCode, HelperError, Response, ZoomResult,
    SUPPORTED_ACTIONS, SUPPORTED_COMMANDS,
};

const MAX_REQUEST_BYTES: usize = 1_048_576;

type Writer = Arc<Mutex<io::BufWriter<io::Stdout>>>;

fn main() {
    let exit_code = run();
    std::process::exit(exit_code);
}

fn run() -> i32 {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.as_slice() {
        [] => serve(),
        [flag] if flag == "--check" => {
            let writer = output_writer();
            write_response(&writer, check_response());
            0
        }
        [flag] if flag == "--version" => {
            print!("{}", version_text());
            0
        }
        _ => {
            let writer = output_writer();
            write_response(
                &writer,
                Response::failure(
                    None,
                    HelperError::invalid("usage: xeloxy-computer [--check|--version]"),
                ),
            );
            2
        }
    }
}

/// The helper's own version, for a caller that needs to know which build it
/// is talking to.
///
/// The setup carries one helper and one application, and a mismatch between
/// them would be hard to diagnose from a log. The release gate checks that
/// this text is in the shipped binary, so a release cannot carry a helper
/// built at another version.
fn version_text() -> String {
    format!("xeloxy-computer {}\n", env!("CARGO_PKG_VERSION"))
}

fn serve() -> i32 {
    let writer = output_writer();
    let helper = Arc::new(Helper::new());
    let mut input = BufReader::new(io::stdin().lock());
    let mut workers: Vec<JoinHandle<()>> = Vec::new();

    loop {
        workers.retain(|worker| !worker.is_finished());
        match read_next_line(&mut input, MAX_REQUEST_BYTES) {
            Ok(NextLine::Eof) => break,
            Ok(NextLine::TooLong) => {
                write_response(
                    &writer,
                    Response::failure(
                        None,
                        HelperError::invalid("request line exceeds the 1 MiB limit"),
                    ),
                );
                continue;
            }
            Ok(NextLine::InvalidUtf8) => {
                write_response(
                    &writer,
                    Response::failure(
                        None,
                        HelperError::invalid("request line must be valid UTF-8"),
                    ),
                );
                continue;
            }
            Ok(NextLine::Line(line)) => {
                if line.trim().is_empty() {
                    continue;
                }
                let value: serde_json::Value = match serde_json::from_str(&line) {
                    Ok(value) => value,
                    Err(error) => {
                        write_response(
                            &writer,
                            Response::failure(
                                None,
                                HelperError::invalid(format!("invalid JSON request: {error}")),
                            ),
                        );
                        continue;
                    }
                };
                let request = match parse_request(value) {
                    Ok(request) => request,
                    Err((id, error)) => {
                        write_response(&writer, Response::failure(id, error));
                        continue;
                    }
                };

                match request.command {
                    Command::Windows => {
                        let response = match helper.list_windows() {
                            Ok(windows) => {
                                Response::success(request.id, json!({"windows": windows}))
                            }
                            Err(error) => Response::failure(request.id, error),
                        };
                        write_response(&writer, response);
                    }
                    Command::Apps => {
                        let response = match helper.list_apps() {
                            Ok(apps) => Response::success(request.id, json!({"apps": apps})),
                            Err(error) => Response::failure(request.id, error),
                        };
                        write_response(&writer, response);
                    }
                    Command::Focus { target } => {
                        let response = match helper.focus(&target) {
                            Ok(()) => Response::success(
                                request.id,
                                json!({"focused": true, "target": target}),
                            ),
                            Err(error) => Response::failure(request.id, error),
                        };
                        write_response(&writer, response);
                    }
                    Command::Capture { target } => {
                        let response = match helper.capture(&target) {
                            Ok(frame) => Response::success(
                                request.id,
                                serde_json::to_value(CaptureResult {
                                    target: frame.target,
                                    frame_id: frame.frame_id,
                                    width: frame.width,
                                    height: frame.height,
                                    bounds: frame.bounds,
                                    coordinate_space: "capture_relative_physical_pixels".to_owned(),
                                    png_base64: BASE64.encode(frame.png),
                                })
                                .unwrap_or(serde_json::Value::Null),
                            ),
                            Err(error) => Response::failure(request.id, error),
                        };
                        write_response(&writer, response);
                    }
                    Command::Input {
                        target,
                        frame_id,
                        actions,
                    } => {
                        let helper = Arc::clone(&helper);
                        let writer = Arc::clone(&writer);
                        let id = request.id;
                        let worker = thread::spawn(move || {
                            let result =
                                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                    helper.input(&target, &frame_id, &actions)
                                }));
                            let response = match result {
                                Ok(Ok(outcome)) => Response::success(
                                    id,
                                    json!({
                                        "target": target,
                                        "frame_id": frame_id,
                                        "actions_applied": outcome.actions_applied,
                                        "may_have_acted": true,
                                        "actions_replayed": false
                                    }),
                                ),
                                Ok(Err(error)) => Response::failure(id, error),
                                Err(_) => Response::failure(
                                    id,
                                    HelperError::new(
                                        ErrorCode::DispatchUncertain,
                                        "the input worker stopped unexpectedly",
                                    )
                                    .with_detail("may_have_acted", true)
                                    .with_detail("actions_replayed", false),
                                ),
                            };
                            write_response(&writer, response);
                        });
                        workers.push(worker);
                    }
                    Command::Status => {
                        write_response(&writer, Response::success(request.id, helper.status()));
                    }
                    Command::Cancel => {
                        let response = match helper.cancel() {
                            Ok(()) => Response::success(
                                request.id,
                                json!({
                                    "cancelled": true,
                                    "idempotent": true,
                                    "cleanup": {"complete": true}
                                }),
                            ),
                            Err(error) => Response::failure(request.id, error),
                        };
                        write_response(&writer, response);
                    }
                    Command::Pause => {
                        let response = match helper.pause() {
                            Ok(()) => Response::success(
                                request.id,
                                json!({
                                    "paused": true,
                                    "cleanup": {"complete": true}
                                }),
                            ),
                            Err(error) => Response::failure(request.id, error),
                        };
                        write_response(&writer, response);
                    }
                    Command::Resume => {
                        let response = match helper.resume() {
                            Ok(()) => Response::success(
                                request.id,
                                json!({
                                    "resumed": true,
                                    "cleanup": {"complete": true}
                                }),
                            ),
                            Err(error) => Response::failure(request.id, error),
                        };
                        write_response(&writer, response);
                    }
                    Command::Close => {
                        let response = match helper.close() {
                            Ok(confirmed) => Response::success(
                                request.id,
                                json!({
                                    "closed": true,
                                    "cleanup": {"complete": confirmed, "confirmed": confirmed}
                                }),
                            ),
                            Err(error) => Response::failure(request.id, error),
                        };
                        write_response(&writer, response);
                    }
                    Command::Zoom {
                        target,
                        source_frame_id,
                        rect,
                    } => {
                        let response = match helper.zoom(&target, &source_frame_id, rect) {
                            Ok(frame) => {
                                let factor = xeloxy_computer::crop::zoom_factor(
                                    frame.source_width,
                                    frame.source_height,
                                    &rect,
                                );
                                Response::success(
                                    request.id,
                                    serde_json::to_value(ZoomResult {
                                        target: target.clone(),
                                        source_frame_id: frame.source_frame_id,
                                        frame_id: frame.frame_id,
                                        width: frame.width,
                                        height: frame.height,
                                        bounds: xeloxy_computer::protocol::PhysicalRect {
                                            x: rect.x as i32,
                                            y: rect.y as i32,
                                            width: frame.width,
                                            height: frame.height,
                                        },
                                        coordinate_space: "capture_relative_physical_pixels"
                                            .to_owned(),
                                        zoom_factor: factor,
                                        png_base64: BASE64.encode(frame.png),
                                    })
                                    .unwrap_or(serde_json::Value::Null),
                                )
                            }
                            Err(error) => Response::failure(request.id, error),
                        };
                        write_response(&writer, response);
                    }
                }
            }
            Err(_) => {
                write_response(
                    &writer,
                    Response::failure(None, HelperError::invalid("failed to read stdin")),
                );
                break;
            }
        }
    }

    let cleanup_uncertain = helper.end_and_report_uncertainty();
    for worker in workers {
        let _ = worker.join();
    }
    if cleanup_uncertain {
        1
    } else {
        0
    }
}

fn output_writer() -> Writer {
    Arc::new(Mutex::new(io::BufWriter::new(io::stdout())))
}

fn write_response(writer: &Writer, response: Response) {
    let mut writer = writer.lock().unwrap_or_else(|error| error.into_inner());
    let _ = serde_json::to_writer(&mut *writer, &response);
    let _ = writer.write_all(b"\n");
    let _ = writer.flush();
}

fn check_response() -> Response {
    if xeloxy_computer::platform::platform_supported() {
        Response::success(
            None,
            json!({
                "ready": true,
                "platform": xeloxy_computer::platform::platform_name(),
                "transport": "newline_delimited_json_stdio",
                "listener": false,
                "receives_credentials": false,
                "desktop_control_performed": false,
                "supported_commands": SUPPORTED_COMMANDS,
                "supported_actions": SUPPORTED_ACTIONS,
                "interruption_detection": "low_level_mouse_keyboard_hooks"
            }),
        )
    } else {
        Response::failure(
            None,
            HelperError::new(
                ErrorCode::UnsupportedPlatform,
                "the native computer helper is only supported on Windows",
            )
            .with_detail("ready", false)
            .with_detail("platform", "unsupported")
            .with_detail("supported_commands", SUPPORTED_COMMANDS)
            .with_detail("supported_actions", SUPPORTED_ACTIONS),
        )
    }
}

enum NextLine {
    Line(String),
    TooLong,
    InvalidUtf8,
    Eof,
}

fn read_next_line(reader: &mut impl BufRead, maximum: usize) -> io::Result<NextLine> {
    let mut bytes = Vec::new();
    let mut too_long = false;

    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            if bytes.is_empty() && !too_long {
                return Ok(NextLine::Eof);
            }
            break;
        }

        let newline = available.iter().position(|byte| *byte == b'\n');
        let consumed = newline.map(|index| index + 1).unwrap_or(available.len());
        if !too_long {
            if bytes.len().saturating_add(consumed) > maximum {
                too_long = true;
                bytes.clear();
            } else {
                bytes.extend_from_slice(&available[..consumed]);
            }
        }
        reader.consume(consumed);
        if newline.is_some() {
            break;
        }
    }

    if too_long {
        return Ok(NextLine::TooLong);
    }
    while bytes.last() == Some(&b'\r') {
        bytes.pop();
    }
    match String::from_utf8(bytes) {
        Ok(line) => Ok(NextLine::Line(line)),
        Err(_) => Ok(NextLine::InvalidUtf8),
    }
}

#[cfg(test)]
mod tests {
    use super::version_text;

    #[test]
    fn the_version_text_carries_the_package_version() {
        // The release gate checks that this text is in the shipped binary,
        // so that a release cannot carry a helper built at another version.
        // If this text stops carrying the version, the gate stops working,
        // so it is checked here.
        let text = version_text();
        assert!(
            text.contains(env!("CARGO_PKG_VERSION")),
            "the version text does not carry the package version: {text}"
        );
        assert!(
            text.starts_with("xeloxy-computer "),
            "the version text does not name the helper: {text}"
        );
        assert!(text.ends_with('\n'), "the version text has no line break");
    }
}
