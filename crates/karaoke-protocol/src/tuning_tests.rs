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

#[test]
fn practice_loop_frames_are_generation_bound_and_reject_short_loops() {
    use karaoke_core::{PitchTempoChange, PlayToken, PracticeLoop};

    let set = command(Intent::SetPracticeLoop {
        play_token: 7,
        start_ms: 2_000,
        end_ms: 12_000,
    });
    let clear = command(Intent::ClearPracticeLoop { play_token: 7 });
    let set_json = encode_client(&set).unwrap();
    let clear_json = encode_client(&clear).unwrap();
    insta::assert_snapshot!(set_json, @r#"{"type":"command","protocol_version":1,"command_id":10,"expected_revision":null,"command":{"type":"set_practice_loop","play_token":7,"start_ms":2000,"end_ms":12000}}"#);
    insta::assert_snapshot!(clear_json, @r#"{"type":"command","protocol_version":1,"command_id":10,"expected_revision":null,"command":{"type":"clear_practice_loop","play_token":7}}"#);
    assert_eq!(decode_client(&set_json).unwrap(), set);
    assert_eq!(decode_client(&clear_json).unwrap(), clear);
    assert!(decode_client(&set_json.replace("12000", "12000.5")).is_err());

    let ClientMessage::Command {
        command: intent, ..
    } = set
    else {
        panic!("expected a command");
    };
    assert!(!intent.requires_host(), "D22 lets both roles set a loop");
    assert_eq!(
        Command::try_from(intent).unwrap(),
        Command::Tune(
            PlayToken::new(7),
            PitchTempoChange::Loop(PracticeLoop::new(2_000, 12_000))
        )
    );
    assert_eq!(
        Command::try_from(Intent::ClearPracticeLoop { play_token: 7 }).unwrap(),
        Command::Tune(PlayToken::new(7), PitchTempoChange::Loop(None))
    );
    for (start_ms, end_ms) in [(5_000, 5_999), (6_000, 5_000), (0, 0)] {
        assert_eq!(
            Command::try_from(Intent::SetPracticeLoop {
                play_token: 7,
                start_ms,
                end_ms
            }),
            Err(WireRejection::InvalidCommand)
        );
    }
}

#[test]
fn confirmed_practice_loop_frames_carry_an_optional_range() {
    use crate::WireLoop;

    let frame = ServerMessage::PracticeLoop {
        protocol_version: VERSION,
        play_token: 7,
        range: Some(WireLoop {
            start_ms: 2_000,
            end_ms: 12_000,
        }),
        changing: false,
    };
    let json = encode_server(&frame).unwrap();
    insta::assert_snapshot!(json, @r#"{"type":"practice_loop","protocol_version":1,"play_token":7,"range":{"start_ms":2000,"end_ms":12000},"changing":false}"#);
    assert_eq!(decode_server(&json).unwrap(), frame);
    let cleared = ServerMessage::PracticeLoop {
        protocol_version: VERSION,
        play_token: 7,
        range: None,
        changing: true,
    };
    insta::assert_snapshot!(encode_server(&cleared).unwrap(), @r#"{"type":"practice_loop","protocol_version":1,"play_token":7,"range":null,"changing":true}"#);
}
