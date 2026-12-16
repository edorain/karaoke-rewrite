use std::collections::BTreeMap;

use crate::{ServerMessage, VERSION, WireInstrumentalStatus, decode_server, encode_server};

#[test]
fn instrumental_snapshot_and_update_keep_exact_song_identity() {
    let song = "歌/Track.MP4";
    let snapshot = ServerMessage::Instrumentals {
        protocol_version: VERSION,
        songs: BTreeMap::from([(song.to_owned(), WireInstrumentalStatus::Ready)]),
    };
    let update = ServerMessage::InstrumentalChanged {
        protocol_version: VERSION,
        song_id: song.to_owned(),
        status: WireInstrumentalStatus::Failed,
    };
    let snapshot_json = encode_server(&snapshot).expect("encode snapshot");
    let update_json = encode_server(&update).expect("encode update");
    insta::assert_snapshot!(snapshot_json, @r#"{"type":"instrumentals","protocol_version":1,"songs":{"歌/Track.MP4":"ready"}}"#);
    insta::assert_snapshot!(update_json, @r#"{"type":"instrumental_changed","protocol_version":1,"song_id":"歌/Track.MP4","status":"failed"}"#);
    assert_eq!(
        decode_server(&snapshot_json).expect("decode snapshot"),
        snapshot
    );
    assert_eq!(decode_server(&update_json).expect("decode update"), update);
}
