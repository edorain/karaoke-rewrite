use super::decode_lyric_candidates;

#[test]
fn lrclib_results_keep_only_usable_synchronized_recordings() {
    let response = br#"[
      {"id":1,"trackName":"Song","artistName":"Singer","albumName":"Album","duration":120.5,"instrumental":false,"syncedLyrics":"[00:01.00] First line\n[00:03.00] Second line"},
      {"id":2,"trackName":"Song","artistName":"Singer","albumName":"Live","duration":121,"instrumental":false,"syncedLyrics":"[00:02.00] Different version"},
      {"id":3,"trackName":"Song","artistName":"Singer","albumName":"Album","duration":120,"instrumental":false,"syncedLyrics":null},
      {"id":4,"trackName":"Song","artistName":"Singer","albumName":"Album","duration":120,"instrumental":true,"syncedLyrics":"[00:01.00] Ignored"},
      {"id":5,"trackName":"Song","artistName":"Singer","albumName":"Album","duration":120,"instrumental":false,"syncedLyrics":"[bad] invalid"}
    ]"#;
    let candidates = decode_lyric_candidates(response).unwrap();
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0].candidate.id, 1);
    assert_eq!(candidates[1].candidate.album, "Live");
    assert!(decode_lyric_candidates(b"not JSON").is_err());
}

#[test]
fn lyric_lookup_frames_are_strict_and_private_result_metadata_has_no_lyric_text() {
    use crate::{
        ClientMessage, Intent, LyricCandidate, LyricStatus, ServerMessage, VERSION, decode_client,
        decode_server, encode_client, encode_server,
    };
    let frame = ClientMessage::Command {
        protocol_version: VERSION,
        command_id: 10,
        expected_revision: None,
        command: Intent::FindLyrics {
            play_token: 7,
            query: "歌詞".into(),
        },
    };
    let json = encode_client(&frame).unwrap();
    insta::assert_snapshot!(json, @r#"{"type":"command","protocol_version":1,"command_id":10,"expected_revision":null,"command":{"type":"find_lyrics","play_token":7,"query":"歌詞"}}"#);
    assert_eq!(decode_client(&json).unwrap(), frame);
    assert!(decode_client(&json.replace("\"query\":", "\"role\":\"host\",\"query\":")).is_err());
    let chosen = ClientMessage::Command {
        protocol_version: VERSION,
        command_id: 11,
        expected_revision: None,
        command: Intent::ChooseLyrics {
            play_token: 7,
            candidate_id: 42,
        },
    };
    let json = encode_client(&chosen).unwrap();
    insta::assert_snapshot!(json, @r#"{"type":"command","protocol_version":1,"command_id":11,"expected_revision":null,"command":{"type":"choose_lyrics","play_token":7,"candidate_id":42}}"#);
    assert_eq!(decode_client(&json).unwrap(), chosen);
    let result = ServerMessage::Lyrics {
        protocol_version: VERSION,
        play_token: 7,
        status: LyricStatus::Results,
        duration_ms: Some(120_000),
        candidates: vec![LyricCandidate {
            id: 42,
            title: "歌詞".into(),
            artist: "Singer".into(),
            album: "Album".into(),
            duration_ms: 121_000,
        }],
    };
    let json = encode_server(&result).unwrap();
    insta::assert_snapshot!(json, @r#"{"type":"lyrics","protocol_version":1,"play_token":7,"status":"results","duration_ms":120000,"candidates":[{"id":42,"title":"歌詞","artist":"Singer","album":"Album","duration_ms":121000}]}"#);
    assert_eq!(decode_server(&json).unwrap(), result);
}
