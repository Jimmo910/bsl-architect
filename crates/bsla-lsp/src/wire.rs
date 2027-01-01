//! JSON-RPC frames over a byte stream with arbitrary chunk boundaries.
use crate::LspError;
use serde_json::Value;
use std::io::{BufRead, Read, Write};

const MAX_FRAME: usize = 64 * 1024 * 1024;
pub(crate) const MAX_HEADER: usize = 64 * 1024;

/// Read one frame, skipping log lines before the headers.
pub fn read_frame(reader: &mut impl BufRead) -> Result<Value, LspError> {
    let mut length = None;
    let mut total = 0;
    loop {
        let mut line = String::new();
        let count = (&mut *reader)
            .take((MAX_HEADER - total + 1) as u64)
            .read_line(&mut line)
            .map_err(|error| LspError::Stream(error.to_string()))?;
        if count == 0 {
            return Err(LspError::Stream("End of stdout".into()));
        }
        total += count;
        if total > MAX_HEADER {
            return Err(LspError::Protocol("Header too large".into()));
        }
        if line == "\r\n" || line == "\n" {
            if length.is_some() {
                break;
            }
        } else if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("Content-Length") {
                if length.is_some() {
                    return Err(LspError::Protocol("Duplicate Content-Length".into()));
                }
                let parsed = value
                    .trim()
                    .parse::<usize>()
                    .map_err(|error| LspError::Protocol(error.to_string()))?;
                if parsed > MAX_FRAME {
                    return Err(LspError::Protocol("Frame too large".into()));
                }
                length = Some(parsed);
            }
        }
    }
    let mut body = vec![0; length.ok_or_else(|| LspError::Protocol("Missing Content-Length".into()))?];
    reader
        .read_exact(&mut body)
        .map_err(|error| LspError::Stream(error.to_string()))?;
    serde_json::from_slice(&body).map_err(|error| LspError::Protocol(error.to_string()))
}

/// Write the header with the UTF-8 byte length and flush the buffer.
pub fn write_frame(writer: &mut impl Write, message: &Value) -> Result<(), LspError> {
    write_frames(writer, std::slice::from_ref(message))
}

/// Combine all frames in the window into a single stream write.
pub fn write_frames(writer: &mut impl Write, messages: &[Value]) -> Result<(), LspError> {
    let mut buffer = Vec::new();
    for message in messages {
        let body = serde_json::to_vec(message).map_err(|error| LspError::Protocol(error.to_string()))?;
        write!(&mut buffer, "Content-Length: {}\r\n\r\n", body.len())
            .and_then(|()| buffer.write_all(&body))
            .map_err(|error| LspError::Stream(error.to_string()))?;
    }
    writer
        .write_all(&buffer)
        .and_then(|()| writer.flush())
        .map_err(|error| LspError::Stream(error.to_string()))
}
