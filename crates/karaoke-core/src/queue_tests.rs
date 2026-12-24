use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::{ProptestConfig, any, prop, prop_assert, prop_assert_eq, proptest};
use proptest::test_runner::RngSeed;

use crate::{ClientId, Command, Ctx, DisplayName, EntryId, Rejection, Role, SongId, State, apply};

const HOST: ClientId = ClientId::new(1);
const GUEST: ClientId = ClientId::new(2);
const UNKNOWN: ClientId = ClientId::new(3);

fn song() -> SongId {
    SongId::new("原曲.MP4".to_owned()).expect("valid song path")
}

fn add() -> Command {
    Command::AddToQueue(song())
}

fn name(value: &str) -> DisplayName {
    DisplayName::new(value.to_owned())
}

fn initial_state() -> State {
    State::new(
        BTreeSet::from([song()]),
        BTreeMap::from([(HOST, name("Singer")), (GUEST, name("Singer"))]),
    )
}

fn ctx(client: ClientId, role: Role, id: u64) -> Ctx {
    Ctx {
        client,
        role,
        entry_id: Some(EntryId::new(id)),
    }
}

fn updated(state: &State, command: Command, context: &Ctx) -> State {
    apply(state, command, context)
        .expect("command should succeed")
        .state
}

fn seeded_queue() -> State {
    let state = initial_state();
    let state = updated(&state, add(), &ctx(HOST, Role::Host, 1));
    let state = updated(&state, add(), &ctx(GUEST, Role::Guest, 2));
    let state = updated(&state, add(), &ctx(HOST, Role::Host, 3));
    updated(&state, add(), &ctx(GUEST, Role::Guest, 4))
}

fn pending_ids(state: &State) -> Vec<EntryId> {
    state.pending().iter().map(|entry| entry.id).collect()
}

#[test]
fn shared_join_qr_is_idempotent_and_resets_when_the_queue_ends() {
    let idle = initial_state();
    assert!(!idle.join_qr());
    let loading = updated(&idle, add(), &ctx(GUEST, Role::Guest, 1));
    let shown = apply(
        &loading,
        Command::SetJoinQr(true),
        &ctx(GUEST, Role::Guest, 2),
    )
    .unwrap();
    assert!(shown.state.join_qr());
    assert_eq!(shown.state.revision().get(), loading.revision().get() + 1);
    assert_eq!(shown.events, [crate::Event::JoinQrChanged(true)]);
    let repeated = apply(
        &shown.state,
        Command::SetJoinQr(true),
        &ctx(HOST, Role::Host, 3),
    )
    .unwrap();
    assert_eq!(repeated.state, shown.state);
    assert_eq!(repeated.events, []);
    let hidden = updated(
        &shown.state,
        Command::SetJoinQr(false),
        &ctx(HOST, Role::Host, 4),
    );
    assert!(!hidden.join_qr());
    let shown = updated(&hidden, Command::SetJoinQr(true), &ctx(HOST, Role::Host, 5));
    let ended = updated(&shown, Command::Skip, &ctx(GUEST, Role::Guest, 6));
    assert!(!ended.join_qr());
    assert_eq!(
        apply(&idle, Command::SetJoinQr(true), &ctx(GUEST, Role::Guest, 7)).unwrap_err(),
        Rejection::InvalidPlaybackState
    );
}

#[test]
fn both_roles_can_add_duplicates_and_the_first_request_becomes_current() {
    let state = initial_state();
    let applied = apply(&state, add(), &ctx(GUEST, Role::Guest, 1)).expect("guest may add");
    let playing = applied.state.current().expect("first request is current");
    assert_eq!(playing.entry.id, EntryId::new(1), "first entry is promoted");
    assert_eq!(
        playing.entry.singer, GUEST,
        "the authenticated guest owns the entry"
    );
    assert_eq!(
        applied.state.revision().get(),
        1,
        "the add and promotion share a revision"
    );
    assert_eq!(
        applied.events.len(),
        2,
        "addition and promotion appear in one batch"
    );

    let state = updated(&applied.state, add(), &ctx(GUEST, Role::Guest, 2));
    let state = updated(&state, add(), &ctx(HOST, Role::Host, 3));
    assert_eq!(
        pending_ids(&state),
        [EntryId::new(2), EntryId::new(3)],
        "intentional duplicate requests are queued in order"
    );
    assert_eq!(
        state.current(),
        Some(playing),
        "adding while active preserves the current load"
    );
}

#[test]
fn each_role_can_remove_its_own_entry_and_any_other_entry() {
    let state = seeded_queue();
    let guest = ctx(GUEST, Role::Guest, 5);
    let host = ctx(HOST, Role::Host, 5);
    let guest_entry = EntryId::new(2);
    let host_entry = EntryId::new(3);
    let guest_remove = updated(&state, Command::RemoveOwnEntry(guest_entry), &guest);
    assert_eq!(
        pending_ids(&guest_remove),
        [host_entry, EntryId::new(4)],
        "remaining requests keep their order"
    );
    let host_remove = updated(&state, Command::RemoveOwnEntry(host_entry), &host);
    assert_eq!(
        pending_ids(&host_remove),
        [guest_entry, EntryId::new(4)],
        "host can remove an owned request"
    );
    assert_eq!(
        apply(&state, Command::RemoveOwnEntry(host_entry), &guest),
        Err(Rejection::Forbidden),
        "only the owner may use remove-own"
    );
    assert_eq!(
        pending_ids(&updated(
            &state,
            Command::RemoveAnyEntry(host_entry),
            &guest
        )),
        [guest_entry, EntryId::new(4)],
        "a guest can remove another singer's request with remove-any"
    );
    assert_eq!(
        pending_ids(&updated(
            &state,
            Command::RemoveAnyEntry(guest_entry),
            &host
        )),
        [host_entry, EntryId::new(4)],
        "host can remove a guest request"
    );
}

#[test]
fn both_roles_can_reorder_and_unaffected_entries_keep_their_order() {
    let state = seeded_queue();
    let guest = ctx(GUEST, Role::Guest, 5);
    let host = ctx(HOST, Role::Host, 5);
    let first = EntryId::new(2);
    let middle = EntryId::new(3);
    let last = EntryId::new(4);

    let front = Command::Reorder {
        entry: last,
        after: None,
    };
    assert_eq!(
        pending_ids(&updated(&state, front.clone(), &guest)),
        [last, first, middle],
        "a guest can move an entry to the front"
    );
    let moved = updated(&state, front, &host);
    assert_eq!(
        pending_ids(&moved),
        [last, first, middle],
        "host can move an entry to the front"
    );
    let restored = updated(
        &moved,
        Command::Reorder {
            entry: last,
            after: Some(middle),
        },
        &host,
    );
    assert_eq!(
        pending_ids(&restored),
        [first, middle, last],
        "host can move an entry after a pending ID"
    );
}

#[test]
fn current_missing_and_self_anchors_are_rejected() {
    let state = seeded_queue();
    let host = ctx(HOST, Role::Host, 5);
    let last = EntryId::new(4);
    let current = EntryId::new(1);
    for (entry, after) in [
        (current, None),
        (last, Some(current)),
        (last, Some(EntryId::new(99))),
    ] {
        assert_eq!(
            apply(&state, Command::Reorder { entry, after }, &host),
            Err(Rejection::EntryNotPending),
            "both IDs must be pending"
        );
    }
    assert_eq!(
        apply(
            &state,
            Command::Reorder {
                entry: last,
                after: Some(last)
            },
            &host
        ),
        Err(Rejection::SelfAnchor),
        "an entry cannot anchor itself"
    );
    assert_eq!(
        apply(&state, Command::RemoveAnyEntry(current), &host),
        Err(Rejection::EntryNotPending),
        "the current entry cannot be removed as pending"
    );
}

#[test]
fn reordering_to_the_existing_position_succeeds_without_a_revision_change() {
    let state = seeded_queue();
    let host = ctx(HOST, Role::Host, 5);
    let no_op = apply(
        &state,
        Command::Reorder {
            entry: EntryId::new(3),
            after: Some(EntryId::new(2)),
        },
        &host,
    )
    .expect("moving to the existing position succeeds");
    assert_eq!(
        no_op.state, state,
        "no-op leaves revision and order unchanged"
    );
    assert!(no_op.events.is_empty(), "no-op emits no events");
}

#[test]
fn both_roles_can_clear_and_clearing_preserves_the_current_load() {
    let state = seeded_queue();
    let guest = ctx(GUEST, Role::Guest, 5);
    let host = ctx(HOST, Role::Host, 5);
    assert!(
        updated(&state, Command::ClearQueue, &guest)
            .pending()
            .is_empty(),
        "a guest can clear the pending queue"
    );
    let cleared = updated(&state, Command::ClearQueue, &host);
    assert!(
        cleared.pending().is_empty(),
        "host clears all pending entries"
    );
    assert_eq!(
        cleared.current(),
        state.current(),
        "clear preserves the current entry and token"
    );
    assert_eq!(
        cleared.revision().get(),
        5,
        "clearing bumps the revision once"
    );
    assert_eq!(
        updated(&cleared, Command::ClearQueue, &host),
        cleared,
        "clearing an empty pending queue is a no-op"
    );
}

#[test]
fn both_roles_can_rename_themselves_without_changing_singer_identity() {
    let state = seeded_queue();
    for (client, role, other) in [(HOST, Role::Host, GUEST), (GUEST, Role::Guest, HOST)] {
        let new_name = name("新しい名前 🎤");
        let revised = updated(
            &state,
            Command::RenameSelf(new_name.clone()),
            &ctx(client, role, 5),
        );
        assert_eq!(
            revised.display_name(client),
            Some(&new_name),
            "lookup yields the current singer name"
        );
        assert_eq!(
            revised.display_name(other),
            state.display_name(other),
            "only the authenticated singer is renamed"
        );
        assert_eq!(
            revised.pending(),
            state.pending(),
            "queue entries keep stable singer IDs"
        );
        assert_eq!(
            revised.current(),
            state.current(),
            "renaming preserves the current load"
        );
    }
}

#[test]
fn unknown_singers_unknown_songs_and_reused_entry_ids_are_rejected() {
    let state = seeded_queue();
    let missing = SongId::new("missing.mp4".to_owned()).expect("valid relative path");
    let host = ctx(HOST, Role::Host, 5);
    assert_eq!(
        apply(&state, add(), &ctx(UNKNOWN, Role::Host, 5)),
        Err(Rejection::UnknownClient),
        "only registered singers may submit intents"
    );
    assert_eq!(
        apply(&state, Command::AddToQueue(missing), &host),
        Err(Rejection::UnknownSong),
        "only catalog songs can be queued"
    );
    let state = updated(&state, Command::ClearQueue, &host);
    assert_eq!(
        apply(&state, add(), &ctx(HOST, Role::Host, 4)),
        Err(Rejection::InvalidEntryId),
        "cleared entry IDs cannot be reused"
    );
}

type Step = (u8, bool, bool, u64, Option<u64>);

fn generated_command((operation, _, _, entry, after): Step) -> Command {
    let entry = EntryId::new(entry);
    match operation {
        0..=1 => add(),
        2 => Command::RemoveOwnEntry(entry),
        3 => Command::RemoveAnyEntry(entry),
        4 => Command::Reorder {
            entry,
            after: after.map(EntryId::new),
        },
        5 => Command::ClearQueue,
        _ => Command::RenameSelf(name("Renamed")),
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        rng_seed: RngSeed::Fixed(0x4b41_5241),
        ..ProptestConfig::default()
    })]
    #[test]
    fn queue_invariants_hold_after_every_generated_command(
        steps in prop::collection::vec((0_u8..7, any::<bool>(), any::<bool>(), 1_u64..20,
            prop::option::of(1_u64..20)), 1..64),
    ) {
        let mut state = initial_state();
        for (id, step) in (1_u64..).zip(steps) {
            let (_, host_role, host_client, _, _) = step;
            let client = if host_client { HOST } else { GUEST };
            let role = if host_role { Role::Host } else { Role::Guest };
            let context = ctx(client, role, id);
            let command = generated_command(step);
            let before = state.clone();
            let result = apply(&state, command.clone(), &context);
            prop_assert_eq!(&result, &apply(&before, command.clone(), &context));
            prop_assert_eq!(&state, &before);
            if matches!(command, Command::RemoveAnyEntry(_) | Command::Reorder { .. } | Command::ClearQueue) {
                prop_assert!(result != Err(Rejection::Forbidden), "both roles may use shared queue commands");
            }
            if let Ok(applied) = result {
                let changed = applied.state != before;
                prop_assert_eq!(changed, !applied.events.is_empty());
                prop_assert_eq!(applied.state.revision().get(), before.revision().get().checked_add(u64::from(changed)).expect("small generated revision"));
                let pending = pending_ids(&applied.state);
                let mut all_ids = BTreeSet::from_iter(pending.iter().copied());
                prop_assert_eq!(all_ids.len(), pending.len());
                if let Some(current) = applied.state.current() {
                    prop_assert!(all_ids.insert(current.entry.id));
                }
                if let Command::RemoveOwnEntry(removed) | Command::RemoveAnyEntry(removed) = command {
                    let survivors: Vec<_> = pending_ids(&before).into_iter().filter(|id| *id != removed).collect();
                    prop_assert_eq!(pending, survivors);
                }
                state = applied.state;
            }
        }
    }
}

#[test]
fn profile_picture_is_owned_by_sender_and_repeated_selection_is_a_noop() {
    for (singer, role, other) in [(HOST, Role::Host, GUEST), (GUEST, Role::Guest, HOST)] {
        let state = initial_state();
        let context = ctx(singer, role, 1);
        let picture = crate::Picture::new(2);
        let applied = apply(&state, Command::SelectPicture(picture), &context).unwrap();
        assert_eq!(applied.state.picture(singer), picture);
        assert_eq!(applied.state.picture(other), None);
        assert_eq!(applied.state.revision().get(), state.revision().get() + 1);
        let repeated = apply(&applied.state, Command::SelectPicture(picture), &context).unwrap();
        assert_eq!(repeated.state, applied.state);
        assert_eq!(repeated.events.len(), 0);
        let reset = apply(&repeated.state, Command::SelectPicture(None), &context).unwrap();
        assert_eq!(reset.state.picture(singer), None);
        assert_eq!(
            reset.state.revision().get(),
            repeated.state.revision().get() + 1
        );
    }
}

#[test]
fn normalization_admission_is_host_only_and_independent_of_playback() {
    for state in [initial_state(), seeded_queue()] {
        assert_eq!(
            apply(
                &state,
                Command::SetNormalization,
                &ctx(GUEST, Role::Guest, 5)
            ),
            Err(Rejection::Forbidden)
        );
        let applied = apply(&state, Command::SetNormalization, &ctx(HOST, Role::Host, 5)).unwrap();
        assert_eq!(applied.state, state);
        assert!(
            applied.events.is_empty(),
            "normalization admission preserves the playback revision"
        );
    }
}
