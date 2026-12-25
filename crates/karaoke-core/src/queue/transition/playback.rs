use std::time::Duration;

use crate::queue::{
    Applied, CurrentEntry, Event, PendingEntry, QueueEntry, Rejection, Skipped, State,
};
use crate::{PlayToken, Playback, PlaybackObservation, Volume};

use super::commit;

/// Applies a trusted worker observation through the same revision and event
/// path as singer commands. Idle and stale generations produce no change.
///
/// # Errors
///
/// Returns a rejection when no revision can be allocated for a change.
pub fn apply_player_event(
    state: &State,
    observation: PlaybackObservation,
) -> Result<Applied, Rejection> {
    let mut next = state.clone();
    if state.current().map(|current| current.play_token) != Some(observation.token()) {
        return commit(next, Vec::new());
    }
    let events = match observation {
        PlaybackObservation::Loaded(_) => start(&mut next),
        PlaybackObservation::Ended(_) => vec![advance(&mut next)?],
        PlaybackObservation::Error { token, reason } => {
            vec![Event::PlaybackFailed { token, reason }, advance(&mut next)?]
        }
        PlaybackObservation::Position { token, elapsed } => {
            update_position(&mut next, token, elapsed)
        }
    };
    commit(next, events)
}

pub(super) fn load(state: &mut State, entry: QueueEntry) -> Result<Event, Rejection> {
    // One revision can request at most one load, including when restarting an entry.
    let current = CurrentEntry {
        entry,
        play_token: PlayToken::new(state.revision.next()?.get()),
    };
    state.playback = Playback::Loading(current.clone());
    Ok(Event::PlaybackLoading(current))
}

fn advance(state: &mut State) -> Result<Event, Rejection> {
    if let Some(event) = load_next(state)? {
        return Ok(event);
    }
    state.playback = Playback::Idle;
    state.join_qr = false;
    Ok(Event::PlaybackIdle)
}

fn load_next(state: &mut State) -> Result<Option<Event>, Rejection> {
    let Some((index, song)) = state
        .pending
        .iter()
        .enumerate()
        .find_map(|(index, entry)| entry.song.as_ref().map(|song| (index, song.clone())))
    else {
        return Ok(None);
    };
    let entry = state.pending.remove(index);
    load(
        state,
        QueueEntry {
            id: entry.id,
            title: entry.title,
            singer: entry.singer,
            song,
        },
    )
    .map(Some)
}

pub(super) fn start_if_idle(state: &mut State, events: &mut Vec<Event>) -> Result<(), Rejection> {
    if state.current().is_none()
        && let Some(event) = load_next(state)?
    {
        events.push(event);
    }
    Ok(())
}

pub(super) fn skip(state: &mut State) -> Result<Vec<Event>, Rejection> {
    let current = state
        .current()
        .ok_or(Rejection::InvalidPlaybackState)?
        .entry
        .clone();
    let position = state.playback.position().unwrap_or_default();
    let event = advance(state)?;
    state.skipped = Some(Skipped {
        entry: current,
        position,
        replacement: state.current().map(|current| current.play_token),
    });
    Ok(vec![event])
}

/// Reloads the skipped song and returns its replacement, if any, to the front of the queue.
///
/// Clients add the skipped song before loading it and re-add the replacement afterwards, so the
/// batch replays with the same checks as an ordinary add and load.
pub(super) fn undo_skip(state: &mut State) -> Result<Vec<Event>, Rejection> {
    if state.undo_skip_position().is_none() {
        return Err(Rejection::InvalidPlaybackState);
    }
    let skipped = state
        .skipped
        .take()
        .ok_or(Rejection::InvalidPlaybackState)?;
    if !state.has_song(&skipped.entry.song) {
        return Err(Rejection::UnknownSong);
    }
    let replacement = state.current().map(|current| current.entry.clone());
    let mut events = vec![Event::EntryAdded(pending(&skipped.entry))];
    events.push(load(state, skipped.entry)?);
    if let Some(replacement) = replacement {
        let entry = pending(&replacement);
        state.pending.insert(0, entry.clone());
        events.push(Event::EntryAdded(entry));
        if state.pending.len() > 1 {
            events.push(Event::EntryReordered {
                entry: replacement.id,
                after: None,
            });
        }
    }
    Ok(events)
}

fn pending(entry: &QueueEntry) -> PendingEntry {
    PendingEntry {
        id: entry.id,
        song: Some(entry.song.clone()),
        title: entry.title.clone(),
        singer: entry.singer,
    }
}

pub(super) fn restart(state: &mut State) -> Result<Vec<Event>, Rejection> {
    let current = state.current().ok_or(Rejection::InvalidPlaybackState)?;
    let entry = current.entry.clone();
    Ok(vec![load(state, entry)?])
}

pub(super) fn pause(state: &mut State) -> Result<Vec<Event>, Rejection> {
    match &state.playback {
        Playback::Idle | Playback::Loading(_) => Err(Rejection::InvalidPlaybackState),
        Playback::Paused { .. } => Ok(Vec::new()),
        Playback::Playing { current, position } => {
            let token = current.play_token;
            state.playback = Playback::Paused {
                current: current.clone(),
                position: *position,
            };
            Ok(vec![Event::PlaybackPaused(token)])
        }
    }
}

pub(super) fn resume(state: &mut State) -> Result<Vec<Event>, Rejection> {
    match &state.playback {
        Playback::Idle | Playback::Loading(_) => Err(Rejection::InvalidPlaybackState),
        Playback::Playing { .. } => Ok(Vec::new()),
        Playback::Paused { current, position } => {
            let token = current.play_token;
            state.playback = Playback::Playing {
                current: current.clone(),
                position: *position,
            };
            Ok(vec![Event::PlaybackResumed(token)])
        }
    }
}

pub(super) fn set_volume(state: &mut State, volume: Volume) -> Vec<Event> {
    if state.volume == Some(volume) {
        return Vec::new();
    }
    state.volume = Some(volume);
    vec![Event::VolumeChanged(volume)]
}

fn start(state: &mut State) -> Vec<Event> {
    match &state.playback {
        Playback::Loading(current) => {
            let token = current.play_token;
            state.playback = Playback::Playing {
                current: current.clone(),
                position: Duration::ZERO,
            };
            vec![Event::PlaybackStarted(token)]
        }
        Playback::Idle | Playback::Playing { .. } | Playback::Paused { .. } => Vec::new(),
    }
}

fn update_position(state: &mut State, token: PlayToken, elapsed: Duration) -> Vec<Event> {
    match &mut state.playback {
        Playback::Playing { position, .. } | Playback::Paused { position, .. } => {
            if elapsed == *position {
                return Vec::new();
            }
            *position = elapsed;
            vec![Event::PlaybackPosition { token, elapsed }]
        }
        Playback::Idle | Playback::Loading(_) => Vec::new(),
    }
}
