use karaoke_core::{Command, PitchTempoChange, PlayToken, SubtitleChoice};

use crate::{
    ClientMessage, Intent, ServerMessage, VERSION, WireSubtitleTrack, decode_client, decode_server,
    encode_client, encode_server,
};

#[test]
fn subtitle_intents_and_snapshots_are_generation_bound() {
    let command = Intent::SelectSubtitle {
        play_token: 7,
        track_id: 2,
    };
    assert!(!command.requires_host());
    assert_eq!(
        Command::try_from(command.clone()).unwrap(),
        Command::Tune(
            PlayToken::new(7),
            PitchTempoChange::Subtitle(SubtitleChoice::new(2))
        )
    );
    let frame = ClientMessage::Command {
        protocol_version: VERSION,
        command_id: 10,
        expected_revision: None,
        command,
    };
    let json = encode_client(&frame).unwrap();
    insta::assert_snapshot!(json, @r#"{"type":"command","protocol_version":1,"command_id":10,"expected_revision":null,"command":{"type":"select_subtitle","play_token":7,"track_id":2}}"#);
    assert_eq!(decode_client(&json).unwrap(), frame);
    assert!(decode_client(&json.replace("\"track_id\":2", "\"track_id\":-2")).is_err());
    assert!(
        decode_client(&json.replace("\"track_id\":2", "\"track_id\":2,\"role\":\"host\"")).is_err()
    );
    let frame = ServerMessage::Subtitles {
        protocol_version: VERSION,
        play_token: 7,
        tracks: vec![WireSubtitleTrack {
            id: 2,
            label: "歌詞".into(),
        }],
        selected: 0,
        changing: false,
    };
    let json = encode_server(&frame).unwrap();
    insta::assert_snapshot!(json, @r#"{"type":"subtitles","protocol_version":1,"play_token":7,"tracks":[{"id":2,"label":"歌詞"}],"selected":0,"changing":false}"#);
    assert_eq!(decode_server(&json).unwrap(), frame);
}

#[test]
fn lyric_timing_intents_are_bounded_and_generation_bound() {
    use karaoke_core::{LyricOffset, PitchTempoChange, PlayToken};
    let valid = Intent::SetLyricOffset {
        play_token: 7,
        track_id: 2,
        offset_ms: -150,
    };
    assert_eq!(
        Command::try_from(valid).unwrap(),
        Command::Tune(
            PlayToken::new(7),
            PitchTempoChange::LyricOffset(SubtitleChoice::new(2), LyricOffset::new(-150).unwrap())
        )
    );
    for offset_ms in [-15000, -2050, 2050, 15000] {
        assert!(
            Command::try_from(Intent::SetLyricOffset {
                play_token: 7,
                track_id: 2,
                offset_ms
            })
            .is_ok(),
            "D22 allows lyric timing within ±15 s"
        );
    }
    for offset_ms in [-15050, 1, 15050] {
        assert!(
            Command::try_from(Intent::SetLyricOffset {
                play_token: 7,
                track_id: 2,
                offset_ms
            })
            .is_err()
        );
    }
    let frame = ServerMessage::LyricTiming {
        protocol_version: VERSION,
        play_token: 7,
        track_id: 2,
        offset_ms: -150,
    };
    insta::assert_snapshot!(serde_json::to_string(&frame).unwrap(), @r#"{"type":"lyric_timing","protocol_version":1,"play_token":7,"track_id":2,"offset_ms":-150}"#);
}
