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
