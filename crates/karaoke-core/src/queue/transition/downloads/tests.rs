use proptest::{
    prelude::{ProptestConfig, any, prop, prop_assert, prop_assert_eq, proptest},
    test_runner::RngSeed,
};

use crate::{ClientId, Command, Ctx, DisplayName, Role, apply};

use super::*;

proptest! {
    #![proptest_config(ProptestConfig {
        rng_seed: RngSeed::Fixed(0x444C_5155),
        ..ProptestConfig::default()
    })]

    #[test]
    fn advancing_skips_unready_entries_without_reordering_them(
        downloads in prop::collection::vec(any::<bool>(), 1..32),
    ) {
        let song = SongId::new("song.mp4".to_owned()).unwrap();
        let catalog = BTreeMap::from([(song.clone(), "Song".to_owned())]);
        let singer = ClientId::new(1);
        let mut state = State::new(
            BTreeSet::from([song.clone()]),
            BTreeMap::from([(singer, DisplayName::new("Singer".to_owned()))]),
        );
        let mut ctx = Ctx { client: singer, role: Role::Guest, entry_id: None };
        let mut waiting = BTreeSet::new();
        let mut ready = Vec::new();
        for (id, downloading) in (1_u64..).zip(downloads) {
            let id = EntryId::new(id);
            ctx.entry_id = Some(id);
            let command = if downloading {
                waiting.insert(id);
                Command::QueueDownload("Awaiting media".to_owned())
            } else {
                ready.push(id);
                Command::AddToQueue(song.clone())
            };
            state = apply(&state, command, &ctx).unwrap().state;
        }
        for id in ready {
            prop_assert_eq!(state.current().map(|current| current.entry.id), Some(id));
            state = apply(&state, Command::Skip, &ctx).unwrap().state;
        }
        prop_assert!(state.current().is_none());
        prop_assert_eq!(
            state.pending().iter().map(|entry| entry.id).collect::<Vec<_>>(),
            waiting.iter().copied().collect::<Vec<_>>(),
        );
        state = install_download(&state, catalog, &song, &waiting).unwrap().state;
        for id in waiting {
            prop_assert_eq!(state.current().map(|current| current.entry.id), Some(id));
            state = apply(&state, Command::Skip, &ctx).unwrap().state;
        }
        prop_assert!(state.current().is_none());
        prop_assert!(state.pending().is_empty());
    }
}
