use std::{io, path::Path};

use serde_json::{Value, json};
use tokio::time::timeout;

use super::{Engine, IPC_WRITE_LIMIT, read_frame};

#[derive(Debug)]
pub(super) struct AudioTracks {
    original: u64,
    instrumental: u64,
}

impl Engine {
    pub(super) async fn select_audio(&mut self, instrumental: Option<&Path>) -> io::Result<()> {
        if self.audio_tracks.is_none() {
            let Some(path) = instrumental else {
                return Ok(());
            };
            let path = path.to_str().ok_or(io::ErrorKind::InvalidInput)?;
            let original = self.audio_id().await?;
            // The primary MP4 is already open. Let libavformat probe the cache file.
            self.exchange(json!(["set_property", "options/demuxer-lavf-format", ""]))
                .await?;
            self.exchange(json!(["audio-add", path, "auto"])).await?;
            let tracks = self.exchange(json!(["get_property", "track-list"])).await?;
            let instrumental = tracks
                .as_array()
                .into_iter()
                .flatten()
                .find(|track| {
                    track.get("type").and_then(Value::as_str) == Some("audio")
                        && track.get("codec").and_then(Value::as_str) == Some("flac")
                        && track.get("external-filename").and_then(Value::as_str) == Some(path)
                })
                .and_then(|track| track.get("id").and_then(Value::as_u64))
                .ok_or_else(|| io::Error::other("mpv did not attach the instrumental track"))?;
            self.audio_tracks = Some(AudioTracks {
                original,
                instrumental,
            });
        }
        let Some(tracks) = &self.audio_tracks else {
            return Ok(());
        };
        let target = if instrumental.is_some() {
            tracks.instrumental
        } else {
            tracks.original
        };
        let previous = self.audio_id().await?;
        if previous == target {
            return Ok(());
        }
        if let Err(error) = self.set_audio_id(target).await {
            self.set_audio_id(previous).await.map_err(|restore| {
                io::Error::other(format!(
                    "audio selection failed ({error}) and restoration failed ({restore})"
                ))
            })?;
            return Err(error);
        }
        Ok(())
    }

    async fn audio_id(&mut self) -> io::Result<u64> {
        self.exchange(json!(["get_property", "aid"]))
            .await?
            .as_u64()
            .ok_or_else(|| io::Error::other("mpv has no selected audio track"))
    }

    async fn set_audio_id(&mut self, id: u64) -> io::Result<()> {
        self.exchange(json!(["set_property", "aid", id])).await?;
        if self.audio_id().await? != id {
            return Err(io::Error::other(
                "mpv did not select the requested audio track",
            ));
        }
        Ok(())
    }

    pub(super) async fn exchange(&mut self, command: Value) -> io::Result<Value> {
        let request = self.write_command(command, true).await?;
        timeout(IPC_WRITE_LIMIT, self.receive_reply(request))
            .await
            .map_err(|elapsed| io::Error::new(io::ErrorKind::TimedOut, elapsed))?
    }

    async fn receive_reply(&mut self, request: u64) -> io::Result<Value> {
        loop {
            let line = read_frame(&mut self.ipc, &mut self.partial).await?;
            let frame: Value = serde_json::from_slice(&line).map_err(io::Error::other)?;
            if frame.get("request_id").and_then(Value::as_u64) == Some(request) {
                if frame.get("error").and_then(Value::as_str) != Some("success") {
                    return Err(io::Error::other(format!(
                        "mpv request failed: {:?}",
                        frame.get("error")
                    )));
                }
                return Ok(frame.get("data").cloned().unwrap_or(Value::Null));
            }
            if let Some(event) = self.events.decode(&line)? {
                self.queued.push_back(event);
            }
        }
    }
}
