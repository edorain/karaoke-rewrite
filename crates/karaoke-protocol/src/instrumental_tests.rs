use std::collections::BTreeMap;

use crate::{
    ServerMessage, VERSION, WireAudioMode, WireInstrumentalStatus, decode_server, encode_server,
};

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

#[test]
fn audio_selection_frames_are_versioned_and_generation_bound() {
    use crate::{ClientMessage, Intent, WireAudioMode, decode_client, encode_client};

    let command = ClientMessage::Command {
        protocol_version: VERSION,
        command_id: 10,
        expected_revision: None,
        command: Intent::SelectAudio {
            play_token: 7,
            mode: WireAudioMode::Instrumental,
        },
    };
    let json = encode_client(&command).expect("encode selection");
    insta::assert_snapshot!(json, @r#"{"type":"command","protocol_version":1,"command_id":10,"expected_revision":null,"command":{"type":"select_audio","play_token":7,"mode":"instrumental"}}"#);
    assert_eq!(decode_client(&json).expect("decode selection"), command);
    for invalid in [
        json.replace(r#","play_token":7"#, ""),
        json.replace(
            r#""play_token":7"#,
            r#""play_token":7,"path":"/tmp/input.flac""#,
        ),
        json.replace(r#""mode":"instrumental""#, r#""mode":"unknown""#),
    ] {
        assert!(decode_client(&invalid).is_err());
    }

    let audio = ServerMessage::AudioSelection {
        protocol_version: VERSION,
        play_token: 7,
        mode: WireAudioMode::Original,
        preference: WireAudioMode::Instrumental,
        switching: true,
    };
    let failure = ServerMessage::AudioSwitchFailed {
        protocol_version: VERSION,
        play_token: 7,
    };
    let audio_json = encode_server(&audio).expect("encode audio");
    let failure_json = encode_server(&failure).expect("encode failure");
    insta::assert_snapshot!(audio_json, @r#"{"type":"audio_selection","protocol_version":1,"play_token":7,"mode":"original","preference":"instrumental","switching":true}"#);
    insta::assert_snapshot!(failure_json, @r#"{"type":"audio_switch_failed","protocol_version":1,"play_token":7}"#);
    assert_eq!(decode_server(&audio_json).expect("decode audio"), audio);
    assert_eq!(
        decode_server(&failure_json).expect("decode failure"),
        failure
    );
}

#[test]
fn seek_frames_address_one_load_and_accept_only_integer_positions() {
    use crate::{ClientMessage, Intent, decode_client, encode_client};

    let command = ClientMessage::Command {
        protocol_version: VERSION,
        command_id: 10,
        expected_revision: None,
        command: Intent::Seek {
            play_token: 7,
            position_ms: 5000,
        },
    };
    let json = encode_client(&command).unwrap();
    insta::assert_snapshot!(json, @r#"{"type":"command","protocol_version":1,"command_id":10,"expected_revision":null,"command":{"type":"seek","play_token":7,"position_ms":5000}}"#);
    assert_eq!(decode_client(&json).unwrap(), command);
    for value in ["-1", "1.5", "null"] {
        assert!(decode_client(&json.replace("5000", value)).is_err());
    }
    assert!(decode_client(&json.replace(r#","play_token":7"#, "")).is_err());

    let range = ServerMessage::SeekRange {
        protocol_version: VERSION,
        play_token: 7,
        duration_ms: 20000,
    };
    let failure = ServerMessage::SeekFailed {
        protocol_version: VERSION,
        play_token: 7,
    };
    let range_json = encode_server(&range).unwrap();
    let failure_json = encode_server(&failure).unwrap();
    insta::assert_snapshot!(range_json, @r#"{"type":"seek_range","protocol_version":1,"play_token":7,"duration_ms":20000}"#);
    insta::assert_snapshot!(failure_json, @r#"{"type":"seek_failed","protocol_version":1,"play_token":7}"#);
    assert_eq!(decode_server(&range_json).unwrap(), range);
    assert_eq!(decode_server(&failure_json).unwrap(), failure);
}

#[test]
fn waveform_names_its_load_and_audio_variant() {
    let outline = ServerMessage::Waveform {
        protocol_version: VERSION,
        play_token: 7,
        mode: WireAudioMode::Instrumental,
        peaks: vec![0, 50, 100],
    };
    let json = encode_server(&outline).unwrap();
    insta::assert_snapshot!(json, @r#"{"type":"waveform","protocol_version":1,"play_token":7,"mode":"instrumental","peaks":[0,50,100]}"#);
    assert_eq!(decode_server(&json).unwrap(), outline);
    assert!(decode_server(&json.replace("100]", "256]")).is_err());
    assert!(decode_server(&json.replace(r#","mode":"instrumental""#, "")).is_err());
}
