use std::collections::{BTreeMap, BTreeSet};

use crate::{
    ClientId, Command, Ctx, DisplayName, EntryId, Event, Rejection, Role, SongId, State, apply,
    replace_catalog,
};

const fn guest_request(client: ClientId, id: u64) -> Ctx {
    Ctx {
        client,
        role: Role::Guest,
        entry_id: Some(EntryId::new(id)),
    }
}

#[test]
fn replacement_keeps_queued_titles_and_rejects_new_adds_of_removed_songs() {
    let singer = ClientId::new(1);
    let song = SongId::new("folder/song.mp4".to_owned()).expect("valid path");
    let mut state = State::new(
        BTreeSet::new(),
        BTreeMap::from([(singer, DisplayName::new("Singer".to_owned()))]),
    );
    let catalog = BTreeMap::from([(song.clone(), "Original title 🎵".to_owned())]);
    let replacement = replace_catalog(&state, catalog).expect("publish a catalog");
    assert_eq!(
        replacement.events,
        [Event::CatalogReplaced],
        "successful replacement publishes one event"
    );
    state = replacement.state;

    for id in [1, 2] {
        state = apply(
            &state,
            Command::AddToQueue(song.clone()),
            &guest_request(singer, id),
        )
        .expect("catalog contains the song")
        .state;
    }
    let rescanned = replace_catalog(&state, BTreeMap::new())
        .expect("publish an empty catalog")
        .state;
    assert_eq!(
        rescanned.current(),
        state.current(),
        "rescan leaves current playback untouched"
    );
    assert_eq!(
        rescanned.pending(),
        state.pending(),
        "rescan preserves queued requests"
    );
    assert_eq!(
        rescanned
            .pending()
            .first()
            .map(|entry| entry.title.as_str()),
        Some("Original title 🎵"),
        "requests retain the original catalog title"
    );
    assert_eq!(
        apply(
            &rescanned,
            Command::AddToQueue(song),
            &guest_request(singer, 3)
        ),
        Err(Rejection::UnknownSong),
        "new requests use the replacement catalog"
    );
}

#[test]
fn only_a_host_can_request_a_rescan() {
    let singer = ClientId::new(1);
    let state = State::new(
        BTreeSet::new(),
        BTreeMap::from([(singer, DisplayName::new("Singer".to_owned()))]),
    );
    let guest = Ctx {
        client: singer,
        role: Role::Guest,
        entry_id: None,
    };
    assert_eq!(
        apply(&state, Command::RescanLibrary, &guest),
        Err(Rejection::Forbidden),
        "a guest cannot request a scan"
    );
    let host = Ctx {
        role: Role::Host,
        ..guest
    };
    let allowed = apply(&state, Command::RescanLibrary, &host).expect("host may request a scan");
    assert_eq!(
        allowed.state, state,
        "request alone does not replace the catalog"
    );
    assert!(
        allowed.events.is_empty(),
        "worker result publishes the change later"
    );
}

#[test]
fn only_a_host_can_rename_and_neither_path_may_be_in_use() {
    let singer = ClientId::new(1);
    let source = SongId::new("source.mp4".to_owned()).expect("source ID");
    let target = SongId::new("target.mp4".to_owned()).expect("target ID");
    let idle = State::new(
        BTreeSet::from([source.clone(), target.clone()]),
        BTreeMap::from([(singer, DisplayName::new("Singer".to_owned()))]),
    );
    assert_eq!(
        idle.check_song_rename(Role::Guest, &source, &target),
        Err(Rejection::Forbidden)
    );
    assert_eq!(idle.check_song_rename(Role::Host, &source, &target), Ok(()));
    let loading = apply(
        &idle,
        Command::AddToQueue(target.clone()),
        &guest_request(singer, 1),
    )
    .expect("target begins loading")
    .state;
    assert_eq!(
        loading.check_song_rename(Role::Host, &source, &target),
        Err(Rejection::SongInUse)
    );
    let queued = apply(
        &loading,
        Command::AddToQueue(source.clone()),
        &guest_request(singer, 2),
    )
    .expect("source becomes pending")
    .state;
    let fresh = SongId::new("fresh.mp4".to_owned()).expect("new target ID");
    assert_eq!(
        queued.check_song_rename(Role::Host, &source, &fresh),
        Err(Rejection::SongInUse)
    );
    assert_eq!(
        queued.check_song_rename(Role::Host, &fresh, &source),
        Err(Rejection::UnknownSong)
    );
}
