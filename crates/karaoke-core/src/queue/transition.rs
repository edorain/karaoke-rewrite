use std::{cmp::Ordering, collections::BTreeMap, sync::Arc};

use super::{
    Applied, ClientId, Command, Ctx, DisplayName, EntryId, Event, PendingEntry, Picture, Rejection,
    Role, State,
};
use crate::{Playback, SongId};

mod downloads;
mod playback;
pub use downloads::{discard_download, install_download};
pub use playback::apply_player_event;

/// Applies a trusted singer's command without mutating the supplied state.
///
/// # Errors
///
/// Rejects an unregistered sender, a forbidden or invalid request, or a change
/// for which no revision can be allocated.
pub fn apply(state: &State, command: Command, ctx: &Ctx) -> Result<Applied, Rejection> {
    if !state.names.contains_key(&ctx.client) {
        return Err(Rejection::UnknownClient);
    }
    if requires_host(&command) && ctx.role != Role::Host {
        return Err(Rejection::Forbidden);
    }

    // The actor can publish this owned snapshot only after the full change succeeds.
    let mut next = state.clone();
    let events = match command {
        Command::AddToQueue(song) => add_to_queue(&mut next, song, ctx)?,
        Command::QueueDownload(title) => enqueue(&mut next, None, title, ctx)?,
        Command::RemoveOwnEntry(entry) => remove_pending(&mut next, entry, Some(ctx.client))?,
        Command::RemoveAnyEntry(entry) => remove_pending(&mut next, entry, None)?,
        Command::Reorder { entry, after } => reorder_pending(&mut next, entry, after)?,
        Command::ClearQueue => clear_pending(&mut next),
        Command::RenameSelf(name) => rename(&mut next, ctx.client, name),
        Command::SelectPicture(picture) => select_picture(&mut next, ctx.client, picture)?,
        Command::RescanLibrary | Command::SetNormalization => Vec::new(),
        Command::SetJoinQr(visible) => {
            if next.current().is_none() {
                return Err(Rejection::InvalidPlaybackState);
            }
            if next.join_qr == visible {
                Vec::new()
            } else {
                next.join_qr = visible;
                vec![Event::JoinQrChanged(visible)]
            }
        }
        Command::Skip => playback::skip(&mut next)?,
        Command::UndoSkip => playback::undo_skip(&mut next)?,
        Command::Restart => playback::restart(&mut next)?,
        Command::Pause => playback::pause(&mut next)?,
        Command::Resume => playback::resume(&mut next)?,
        Command::SelectAudio(token)
        | Command::Seek(token)
        | Command::Tune(token, _)
        | Command::RetrieveLyrics(token) => {
            if next
                .current()
                .is_none_or(|current| current.play_token != token)
            {
                return Err(Rejection::StalePlayback);
            }
            if !matches!(
                next.playback(),
                Playback::Playing { .. } | Playback::Paused { .. }
            ) {
                return Err(Rejection::InvalidPlaybackState);
            }
            Vec::new()
        }
        Command::SetVolume(volume) => playback::set_volume(&mut next, volume),
    };
    commit(next, events)
}

fn commit(mut next: State, events: Vec<Event>) -> Result<Applied, Rejection> {
    if !events.is_empty() {
        next.revision = next.revision.next()?;
    }
    Ok(Applied {
        state: next,
        events,
    })
}

/// Registers a singer identity allocated by the server.
///
/// # Errors
///
/// Rejects an existing identity or a change for which no revision can be allocated.
pub fn register_singer(
    state: &State,
    singer: ClientId,
    name: DisplayName,
) -> Result<Applied, Rejection> {
    if state.names.contains_key(&singer) {
        return Err(Rejection::ClientAlreadyRegistered);
    }
    let mut next = state.clone();
    // The server uses one name in the state and another in the revision batch.
    next.names.insert(singer, name.clone());
    commit(next, vec![Event::SingerJoined { singer, name }])
}

/// Installs the worker's successful scan as one revision.
///
/// Current and pending requests retain their original catalog titles.
///
/// # Errors
///
/// Rejects the replacement when no revision can be allocated.
pub fn replace_catalog(
    state: &State,
    catalog: BTreeMap<SongId, String>,
) -> Result<Applied, Rejection> {
    let mut next = state.clone();
    let event = update_catalog(&mut next, catalog)?;
    commit(next, vec![event])
}

fn update_catalog(
    state: &mut State,
    catalog: BTreeMap<SongId, String>,
) -> Result<Event, Rejection> {
    state.catalog_revision = Some(state.revision.next()?);
    state.catalog = Arc::new(catalog);
    Ok(Event::CatalogReplaced)
}

const fn requires_host(command: &Command) -> bool {
    match command {
        Command::RescanLibrary | Command::SetNormalization => true,
        Command::RemoveAnyEntry(_)
        | Command::Reorder { .. }
        | Command::ClearQueue
        | Command::AddToQueue(_)
        | Command::QueueDownload(_)
        | Command::RemoveOwnEntry(_)
        | Command::RenameSelf(_)
        | Command::SelectPicture(_)
        | Command::Skip
        | Command::UndoSkip
        | Command::Restart
        | Command::Pause
        | Command::Resume
        | Command::SelectAudio(_)
        | Command::Seek(_)
        | Command::Tune(_, _)
        | Command::RetrieveLyrics(_)
        | Command::SetJoinQr(_)
        | Command::SetVolume(_) => false,
    }
}

fn add_to_queue(state: &mut State, song: SongId, ctx: &Ctx) -> Result<Vec<Event>, Rejection> {
    let title = state
        .catalog
        .get(&song)
        .ok_or(Rejection::UnknownSong)?
        .clone();
    enqueue(state, Some(song), title, ctx)
}

fn enqueue(
    state: &mut State,
    song: Option<SongId>,
    title: String,
    ctx: &Ctx,
) -> Result<Vec<Event>, Rejection> {
    let id = ctx
        .entry_id
        .filter(|id| state.last_entry_id.is_none_or(|last| *id > last))
        .ok_or(Rejection::InvalidEntryId)?;
    let entry = PendingEntry {
        id,
        song,
        title,
        singer: ctx.client,
    };
    let mut events = vec![Event::EntryAdded(entry.clone())];
    state.pending.push(entry);
    playback::start_if_idle(state, &mut events)?;
    state.last_entry_id = Some(id);
    Ok(events)
}

fn pending_index(state: &State, id: EntryId) -> Result<usize, Rejection> {
    state
        .pending
        .iter()
        .position(|entry| entry.id == id)
        .ok_or(Rejection::EntryNotPending)
}

fn remove_pending(
    state: &mut State,
    id: EntryId,
    owner: Option<ClientId>,
) -> Result<Vec<Event>, Rejection> {
    let index = pending_index(state, id)?;
    if let Some(owner) = owner {
        let entry = state.pending.get(index).ok_or(Rejection::EntryNotPending)?;
        if entry.singer != owner {
            return Err(Rejection::Forbidden);
        }
    }
    state.pending.remove(index);
    Ok(vec![Event::EntryRemoved(id)])
}

fn reorder_pending(
    state: &mut State,
    entry: EntryId,
    after: Option<EntryId>,
) -> Result<Vec<Event>, Rejection> {
    let source = pending_index(state, entry)?;
    let destination = match after {
        None => 0,
        Some(anchor) => {
            let index = pending_index(state, anchor)?;
            // Removing the source shifts any later anchor back by one slot.
            match source.cmp(&index) {
                Ordering::Less => index,
                Ordering::Equal => return Err(Rejection::SelfAnchor),
                Ordering::Greater => index.saturating_add(1),
            }
        }
    };
    if source == destination {
        return Ok(Vec::new());
    }
    let moved = state.pending.remove(source);
    state.pending.insert(destination, moved);
    Ok(vec![Event::EntryReordered { entry, after }])
}

fn clear_pending(state: &mut State) -> Vec<Event> {
    if state.pending.is_empty() {
        return Vec::new();
    }
    state.pending.clear();
    vec![Event::PendingCleared]
}

fn rename(state: &mut State, singer: ClientId, name: DisplayName) -> Vec<Event> {
    if state.names.get(&singer) == Some(&name) {
        return Vec::new();
    }
    state.names.insert(singer, name.clone());
    vec![Event::SingerRenamed {
        singer,
        name,
        picture: state.picture(singer),
    }]
}

fn select_picture(
    state: &mut State,
    singer: ClientId,
    picture: Option<Picture>,
) -> Result<Vec<Event>, Rejection> {
    if state.picture(singer) == picture {
        return Ok(Vec::new());
    }
    let name = state
        .names
        .get(&singer)
        .ok_or(Rejection::UnknownClient)?
        .clone();
    if let Some(preset) = picture {
        state.pictures.insert(singer, preset);
    } else {
        state.pictures.remove(&singer);
    }
    Ok(vec![Event::SingerPictureChanged {
        singer,
        name,
        picture,
    }])
}
