use std::{collections::VecDeque, io, time::Duration};

use karaoke_core::PlayToken;
use serde_json::Value;

use crate::PlayerEvent;

use super::SKIP_MESSAGE;

#[derive(Debug)]
pub(super) struct IpcEvents {
    token: PlayToken,
    entry_id: Option<u64>,
    ready: bool,
    terminal: bool,
    pub(super) window_input: VecDeque<super::window::Message>,
}

impl IpcEvents {
    pub(super) const fn new(token: PlayToken) -> Self {
        Self {
            token,
            entry_id: None,
            ready: false,
            terminal: false,
            window_input: VecDeque::new(),
        }
    }

    pub(super) const fn ready(&self) -> bool {
        self.ready || self.terminal
    }

    pub(super) fn decode(&mut self, line: &[u8]) -> io::Result<Option<PlayerEvent>> {
        let value: Value = serde_json::from_slice(line).map_err(io::Error::other)?;
        if self.terminal {
            return Ok(None);
        }
        let event = value.get("event").and_then(Value::as_str);
        let observed = match event {
            Some("start-file") if self.entry_id.is_none() => {
                self.entry_id = entry_id(&value);
                None
            }
            Some("file-loaded") if self.entry_id.is_some() && !self.ready => {
                self.ready = true;
                Some(PlayerEvent::Loaded(self.token))
            }
            Some("client-message") if self.ready && is_skip(&value) => {
                self.terminal = true;
                Some(PlayerEvent::SkipRequested(self.token))
            }
            Some("client-message") => {
                if let Some(input) = super::window::Message::decode(&value) {
                    self.window_input.push_back(input);
                }
                None
            }
            Some("end-file") if self.entry_id.is_some() && self.entry_id == entry_id(&value) => {
                self.terminal = true;
                if value.get("reason").and_then(Value::as_str) == Some("eof") {
                    Some(PlayerEvent::Ended(self.token))
                } else {
                    Some(self.failed())
                }
            }
            Some("property-change") if self.ready => self.timing(&value),
            Some("shutdown") => {
                self.terminal = true;
                Some(PlayerEvent::Error {
                    token: self.token,
                    kind: io::ErrorKind::BrokenPipe,
                })
            }
            None if value
                .get("request_id")
                .and_then(Value::as_u64)
                .is_some_and(|id| id % 2 == 0)
                && value
                    .get("error")
                    .and_then(Value::as_str)
                    .is_some_and(|error| error != "success") =>
            {
                self.terminal = true;
                Some(self.failed())
            }
            _ => None,
        };
        Ok(observed)
    }

    fn timing(&self, value: &Value) -> Option<PlayerEvent> {
        let seconds = value.get("data").and_then(Value::as_f64)?;
        let elapsed = Duration::try_from_secs_f64(seconds).ok()?;
        match value.get("name").and_then(Value::as_str)? {
            "duration" => Some(PlayerEvent::Duration {
                token: self.token,
                length: elapsed,
            }),
            "playback-time" => Some(PlayerEvent::Position {
                token: self.token,
                elapsed,
            }),
            _ => None,
        }
    }

    const fn failed(&self) -> PlayerEvent {
        PlayerEvent::Error {
            token: self.token,
            kind: io::ErrorKind::InvalidData,
        }
    }
}

fn entry_id(value: &Value) -> Option<u64> {
    value.get("playlist_entry_id").and_then(Value::as_u64)
}

fn is_skip(value: &Value) -> bool {
    let Some(args) = value.get("args").and_then(Value::as_array) else {
        return false;
    };
    matches!(args.as_slice(), [message] if message.as_str() == Some(SKIP_MESSAGE))
}
