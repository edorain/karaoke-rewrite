use std::collections::{BTreeMap, BTreeSet};

use crate::{ClientId, DisplayName, EntryId, PlayToken, State, Volume, replace_catalog};

#[test]
fn public_identifiers_preserve_values_used_by_the_wire_and_player() {
    assert_eq!(ClientId::new(15).get(), 15, "wire singer ID");
    assert_eq!(EntryId::new(37).get(), 37, "wire request ID");
    assert_eq!(PlayToken::new(28).get(), 28, "engine generation");
}

#[test]
fn public_state_preserves_configured_volume_and_lists_original_singer_names() {
    let first = ClientId::new(3);
    let second = ClientId::new(7);
    let singers = BTreeMap::from([
        (second, DisplayName::new("夜の歌".to_owned())),
        (first, DisplayName::new("Mélanie".to_owned())),
    ]);
    let volume = Volume::new(37).expect("startup volume is valid");
    let state = State::new_with_volume(BTreeSet::new(), singers, volume);

    assert_eq!(
        state.volume(),
        Some(volume),
        "startup volume reaches the public view"
    );
    assert!(
        state
            .singers()
            .map(|(id, name)| (id, name.as_str()))
            .eq([(first, "Mélanie"), (second, "夜の歌")]),
        "public snapshots list singers in ID order with their original names"
    );
}

#[test]
fn catalog_revision_reports_the_committed_replacement() {
    let state = State::new(BTreeSet::new(), BTreeMap::new());
    assert_eq!(
        state.catalog_revision(),
        None,
        "no scan before startup replacement"
    );
    let replaced = replace_catalog(&state, BTreeMap::new()).expect("publish the startup scan");
    assert_eq!(
        replaced.state.catalog_revision(),
        Some(replaced.state.revision()),
        "catalog revision identifies the published scan"
    );
}
