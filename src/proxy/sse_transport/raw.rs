use super::super::ProxyError;
use axum::http::StatusCode;

#[derive(Debug)]
pub(in crate::proxy) struct RawSseEventDecoder {
    pending: Vec<u8>,
    line_start: usize,
    scan_at: usize,
    max_event_bytes: usize,
}

impl RawSseEventDecoder {
    pub(in crate::proxy) fn retained_bytes(&self) -> usize {
        self.pending.capacity()
    }

    pub(in crate::proxy) fn new(max_event_bytes: usize) -> Self {
        Self {
            pending: Vec::new(),
            line_start: 0,
            scan_at: 0,
            max_event_bytes: max_event_bytes.max(1),
        }
    }

    pub(in crate::proxy) fn push(&mut self, chunk: &[u8]) -> Result<Vec<Vec<u8>>, ProxyError> {
        let mut events = Vec::new();
        let mut offset = 0;
        while offset < chunk.len() {
            let room = self
                .max_event_bytes
                .saturating_add(1)
                .saturating_sub(self.pending.len());
            if room == 0 {
                return Err(raw_event_too_large(self.max_event_bytes));
            }
            let end = offset.saturating_add(room).min(chunk.len());
            self.pending.extend_from_slice(&chunk[offset..end]);
            offset = end;
            events.extend(self.drain(false)?);
        }
        Ok(events)
    }

    pub(in crate::proxy) fn finish(&mut self) -> Result<Vec<Vec<u8>>, ProxyError> {
        self.drain(true)
    }

    fn drain(&mut self, finish: bool) -> Result<Vec<Vec<u8>>, ProxyError> {
        let mut events = Vec::new();
        let mut consumed = 0;
        loop {
            // The blank line can dispatch on CR. Keep its optional LF in the
            // same size check if the frame is already at the exact wire limit.
            let blank_cr_fits = self.pending.len() - self.line_start == 1
                && self.pending.len() - consumed < self.max_event_bytes;
            let Some((line_end, delimiter_len)) =
                next_line_boundary(&self.pending, self.scan_at, finish || blank_cr_fits)
            else {
                self.scan_at = self
                    .pending
                    .len()
                    .saturating_sub(usize::from(self.pending.last() == Some(&b'\r')));
                break;
            };
            let next_line = line_end.saturating_add(delimiter_len);
            if next_line.saturating_sub(consumed) > self.max_event_bytes {
                return Err(raw_event_too_large(self.max_event_bytes));
            }
            if line_end == self.line_start {
                events.push(self.pending[consumed..next_line].to_vec());
                consumed = next_line;
                self.line_start = next_line;
                self.scan_at = next_line;
            } else {
                self.line_start = next_line;
                self.scan_at = next_line;
            }
        }
        if consumed > 0 {
            self.pending.drain(..consumed);
            self.line_start = self.line_start.saturating_sub(consumed);
            self.scan_at = self.scan_at.saturating_sub(consumed);
        }
        if self.pending.len() > self.max_event_bytes {
            return Err(raw_event_too_large(self.max_event_bytes));
        }
        if finish && !self.pending.is_empty() {
            events.push(std::mem::take(&mut self.pending));
            self.line_start = 0;
            self.scan_at = 0;
        }
        Ok(events)
    }
}

fn next_line_boundary(buffer: &[u8], start: usize, finish: bool) -> Option<(usize, usize)> {
    let mut index = start;
    while index < buffer.len() {
        match buffer[index] {
            b'\n' => return Some((index, 1)),
            b'\r' => match buffer.get(index + 1) {
                Some(b'\n') => return Some((index, 2)),
                Some(_) => return Some((index, 1)),
                None if finish => return Some((index, 1)),
                None => return None,
            },
            _ => index += 1,
        }
    }
    None
}

fn raw_event_too_large(limit: usize) -> ProxyError {
    ProxyError {
        status: StatusCode::PAYLOAD_TOO_LARGE,
        message: format!("upstream SSE event exceeded {limit} bytes"),
    }
}

fn for_each_raw_line(value: &[u8], mut visit: impl FnMut(&[u8], &[u8])) {
    let mut start = 0;
    while start < value.len() {
        let Some((end, delimiter_len)) = next_line_boundary(value, start, true) else {
            visit(&value[start..], &[]);
            return;
        };
        visit(&value[start..end], &value[end..end + delimiter_len]);
        start = end + delimiter_len;
    }
}

pub(in crate::proxy) fn sse_data_payload(event: &[u8]) -> Option<Vec<u8>> {
    let mut payload = Vec::new();
    let mut has_data = false;
    let mut valid_utf8 = true;
    for_each_raw_line(event, |line, _| {
        if line.is_empty() || line.starts_with(b":") {
            return;
        }
        let Ok(line) = std::str::from_utf8(line) else {
            valid_utf8 = false;
            return;
        };
        let (field, value) = line
            .split_once(':')
            .map(|(field, value)| (field, value.strip_prefix(' ').unwrap_or(value)))
            .unwrap_or((line, ""));
        if field == "data" {
            if has_data {
                payload.push(b'\n');
            }
            payload.extend_from_slice(value.as_bytes());
            has_data = true;
        }
    });
    (valid_utf8 && has_data).then_some(payload)
}

pub(in crate::proxy) fn rewrite_sse_data_payload(event: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(event.len().saturating_add(payload.len()));
    let mut replaced = false;
    for_each_raw_line(event, |line, delimiter| {
        let is_data = std::str::from_utf8(line).ok().is_some_and(|line| {
            line.split_once(':')
                .map(|(field, _)| field == "data")
                .unwrap_or(line == "data")
        });
        if is_data {
            if !replaced {
                output.extend_from_slice(b"data: ");
                output.extend_from_slice(payload);
                output.extend_from_slice(delimiter);
                replaced = true;
            }
            return;
        }
        output.extend_from_slice(line);
        output.extend_from_slice(delimiter);
    });
    output
}
