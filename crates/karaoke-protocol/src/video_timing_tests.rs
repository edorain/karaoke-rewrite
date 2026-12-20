use karaoke_core::{Command, PitchTempoChange, PlayToken, VideoOffset};

use crate::{
    ClientMessage, Intent, ServerMessage, VERSION, decode_client, decode_server, encode_client,
    encode_server,
};

#[test]
fn video_timing_intent_is_strict_and_bounded() {
    for offset_ms in [-2050, -2000, -50, 0, 1, 50, 2000, 2050] {
        let intent = Intent::SetVideoOffset {
            play_token: 7,
            offset_ms,
        };
        let result = Command::try_from(intent);
        assert_eq!(
            result.is_ok(),
            (-2000..=2000).contains(&offset_ms) && offset_ms % 50 == 0
        );
        if let Ok(command) = result {
            assert_eq!(
                command,
                Command::Tune(
                    PlayToken::new(7),
                    PitchTempoChange::VideoOffset(VideoOffset::new(offset_ms).unwrap())
                )
            );
        }
    }
    let frame = ClientMessage::Command {
        protocol_version: VERSION,
        command_id: 10,
        expected_revision: None,
        command: Intent::SetVideoOffset {
            play_token: 7,
            offset_ms: -150,
        },
    };
    let json = encode_client(&frame).unwrap();
    insta::assert_snapshot!(json, @r#"{"type":"command","protocol_version":1,"command_id":10,"expected_revision":null,"command":{"type":"set_video_offset","play_token":7,"offset_ms":-150}}"#);
    assert_eq!(decode_client(&json).unwrap(), frame);
    assert!(decode_client(&json.replace("-150", "1.5")).is_err());
    assert!(decode_client(&json.replace(r#","play_token":7"#, "")).is_err());
}

#[test]
fn confirmed_video_offset_is_shared_in_tuning_frame() {
    let frame = ServerMessage::PitchTempo {
        protocol_version: VERSION,
        play_token: 7,
        semitones: 2,
        tempo_percent: 105,
        video_offset_ms: -150,
        changing: false,
    };
    let json = encode_server(&frame).unwrap();
    insta::assert_snapshot!(json, @r#"{"type":"pitch_tempo","protocol_version":1,"play_token":7,"semitones":2,"tempo_percent":105,"video_offset_ms":-150,"changing":false}"#);
    assert_eq!(decode_server(&json).unwrap(), frame);
}
