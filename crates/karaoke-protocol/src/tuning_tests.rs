use karaoke_core::Command;

use crate::{
    ClientMessage, Intent, ServerMessage, VERSION, WireRejection, decode_client, decode_server,
    encode_client, encode_server,
};

fn command(intent: Intent) -> ClientMessage {
    ClientMessage::Command {
        protocol_version: VERSION,
        command_id: 10,
        expected_revision: None,
        command: intent,
    }
}

#[test]
fn tuning_intents_are_versioned_generation_bound_and_strict() {
    let pitch = command(Intent::SetPitch {
        play_token: 7,
        semitones: -6,
    });
    let tempo = command(Intent::SetTempo {
        play_token: 7,
        percent: 125,
    });
    let pitch_json = encode_client(&pitch).unwrap();
    let tempo_json = encode_client(&tempo).unwrap();
    insta::assert_snapshot!(pitch_json, @r#"{"type":"command","protocol_version":1,"command_id":10,"expected_revision":null,"command":{"type":"set_pitch","play_token":7,"semitones":-6}}"#);
    insta::assert_snapshot!(tempo_json, @r#"{"type":"command","protocol_version":1,"command_id":10,"expected_revision":null,"command":{"type":"set_tempo","play_token":7,"percent":125}}"#);
    assert_eq!(decode_client(&pitch_json).unwrap(), pitch);
    assert_eq!(decode_client(&tempo_json).unwrap(), tempo);
    assert!(decode_client(&pitch_json.replace("-6", "1.5")).is_err());
    assert!(
        decode_client(&tempo_json.replace(r#""percent":125"#, r#""percent":125,"speed":2"#))
            .is_err()
    );
    assert!(decode_client(&pitch_json.replace(r#","play_token":7"#, "")).is_err());
}

#[test]
fn confirmed_tuning_and_private_failure_frames_round_trip() {
    let snapshot = ServerMessage::PitchTempo {
        protocol_version: VERSION,
        play_token: 7,
        semitones: -2,
        tempo_percent: 105,
        video_offset_ms: 0,
        changing: false,
    };
    let failure = ServerMessage::PitchTempoFailed {
        protocol_version: VERSION,
        play_token: 7,
    };
    let snapshot_json = encode_server(&snapshot).unwrap();
    let failure_json = encode_server(&failure).unwrap();
    insta::assert_snapshot!(snapshot_json, @r#"{"type":"pitch_tempo","protocol_version":1,"play_token":7,"semitones":-2,"tempo_percent":105,"video_offset_ms":0,"changing":false}"#);
    insta::assert_snapshot!(failure_json, @r#"{"type":"pitch_tempo_failed","protocol_version":1,"play_token":7}"#);
    assert_eq!(decode_server(&snapshot_json).unwrap(), snapshot);
    assert_eq!(decode_server(&failure_json).unwrap(), failure);
}

#[test]
fn every_wire_pitch_and_tempo_value_is_checked_against_the_approved_range() {
    for semitones in i8::MIN..=i8::MAX {
        let result = Command::try_from(Intent::SetPitch {
            play_token: 1,
            semitones,
        });
        assert_eq!(result.is_ok(), (-6..=6).contains(&semitones));
        if result.is_err() {
            assert_eq!(result, Err(WireRejection::InvalidCommand));
        }
    }
    for percent in u8::MIN..=u8::MAX {
        let result = Command::try_from(Intent::SetTempo {
            play_token: 1,
            percent,
        });
        assert_eq!(result.is_ok(), (75..=125).contains(&percent));
        if result.is_err() {
            assert_eq!(result, Err(WireRejection::InvalidCommand));
        }
    }
}
