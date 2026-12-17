use std::collections::{BTreeMap, BTreeSet};

use crate::{Applied, EntryId, Event, QueueEntry, Rejection, SongId, State};

use super::{commit, playback, update_catalog};

/// Publishes installed media and resolves this job's still-pending requests together.
///
/// # Errors
///
/// Rejects an unknown installed song or an exhausted revision counter.
pub fn install_download(
    state: &State,
    catalog: BTreeMap<SongId, String>,
    song: &SongId,
    entries: &BTreeSet<EntryId>,
) -> Result<Applied, Rejection> {
    let title = catalog.get(song).ok_or(Rejection::UnknownSong)?.clone();
    let mut next = state.clone();
    let mut events = vec![update_catalog(&mut next, catalog)?];
    for entry in &mut next.pending {
        if entry.song.is_none() && entries.contains(&entry.id) {
            entry.song = Some(song.clone());
            entry.title.clone_from(&title);
            events.push(Event::EntryReady(QueueEntry {
                id: entry.id,
                song: song.clone(),
                title: title.clone(),
                singer: entry.singer,
            }));
        }
    }
    playback::start_if_idle(&mut next, &mut events)?;
    commit(next, events)
}

/// Removes this job's still-pending requests after failure or cancellation.
///
/// # Errors
///
/// Rejects the change if no revision can be allocated.
pub fn discard_download(state: &State, entries: &BTreeSet<EntryId>) -> Result<Applied, Rejection> {
    let mut next = state.clone();
    let mut events = Vec::new();
    next.pending.retain(|entry| {
        if entry.song.is_none() && entries.contains(&entry.id) {
            events.push(Event::EntryRemoved(entry.id));
            false
        } else {
            true
        }
    });
    commit(next, events)
}

#[cfg(test)]
mod tests;
