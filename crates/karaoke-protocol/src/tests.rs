use insta::assert_snapshot;

use crate::{
    ClientMessage, ErrorCode, Intent, PlaybackView, PublicState, ServerMessage, SessionToken,
    VERSION, WireEvent, WireRejection, WireRole, decode_client, decode_server, encode_client,
    encode_server,
};

#[test]
fn join_qr_frames_are_strict_and_shared() {
    let command = r#"{"type":"command","protocol_version":1,"command_id":6,"expected_revision":null,"command":{"type":"set_join_qr","visible":true}}"#;
    let frame = decode_client(command).unwrap();
    assert!(
        matches!(&frame, ClientMessage::Command { command: intent @ Intent::SetJoinQr { visible: true }, .. } if !intent.requires_host())
    );
    assert_eq!(encode_client(&frame).unwrap(), command);
    assert!(decode_client(&command.replace("true", "1")).is_err());
    assert!(decode_client(&command.replace("true", "true,\"role\":\"host\"")).is_err());
    let state = ServerMessage::JoinQr {
        protocol_version: VERSION,
        visible: true,
    };
    assert_snapshot!(encode_server(&state).unwrap(), @r#"{"type":"join_qr","protocol_version":1,"visible":true}"#);
    let events = ServerMessage::Event {
        protocol_version: VERSION,
        revision: 7,
        events: vec![WireEvent::JoinQrChanged { visible: true }],
    };
    assert_snapshot!(encode_server(&events).unwrap(), @r#"{"type":"event","protocol_version":1,"revision":7,"events":[{"type":"join_qr_changed","visible":true}]}"#);
    assert_eq!(
        decode_server(&encode_server(&state).unwrap()).unwrap(),
        state
    );
}

#[test]
fn client_message_snapshots() {
    let hello = ClientMessage::Hello {
        protocol_version: VERSION,
        token: None,
        invitation: Some(SessionToken::new([0xAB; 16])),
        last_revision: Some(4),
    };
    assert!(!format!("{hello:?}").contains("abababababababababababababababab"));
    let command = ClientMessage::Command {
        protocol_version: VERSION,
        command_id: 2,
        expected_revision: Some(4),
        command: Intent::Reorder {
            entry: 7,
            after: None,
        },
    };
    let ping = ClientMessage::Ping {
        protocol_version: VERSION,
    };
    let encode = |frame: &ClientMessage| encode_client(frame).expect("serialize client message");
    assert_snapshot!(encode(&hello), @r#"{"type":"hello","protocol_version":1,"token":null,"invitation":"abababababababababababababababab","last_revision":4}"#);
    assert_snapshot!(encode(&command), @r#"{"type":"command","protocol_version":1,"command_id":2,"expected_revision":4,"command":{"type":"reorder","entry":7,"after":null}}"#);
    assert_snapshot!(encode(&ping), @r#"{"type":"ping","protocol_version":1}"#);
    for frame in [hello, command, ping] {
        assert_eq!(
            decode_client(&encode(&frame)).expect("round-trip client message"),
            frame,
            "wire message round-trips"
        );
    }
}

#[test]
fn server_message_snapshots() {
    let welcome = ServerMessage::Welcome {
        protocol_version: VERSION,
        client_id: 3,
        role: WireRole::Guest,
        token: Some(SessionToken::new([0xAB; 16])),
    };
    let snapshot = ServerMessage::Snapshot {
        protocol_version: VERSION,
        revision: 4,
        state: PublicState {
            playback: PlaybackView::Idle,
            volume: None,
            pending: Vec::new(),
            singers: Vec::new(),
        },
    };
    let event = ServerMessage::Event {
        protocol_version: VERSION,
        revision: 5,
        events: vec![WireEvent::PendingCleared],
    };
    let accepted = ServerMessage::Accepted {
        protocol_version: VERSION,
        command_id: 2,
        revision: 4,
    };
    let rejected = ServerMessage::Rejected {
        protocol_version: VERSION,
        command_id: 2,
        reason: WireRejection::Stale,
    };
    let pong = ServerMessage::Pong {
        protocol_version: VERSION,
    };
    let error = ServerMessage::Error {
        protocol_version: VERSION,
        code: ErrorCode::InvalidSession,
    };
    let encode = |frame: &ServerMessage| encode_server(frame).expect("serialize server message");
    assert_snapshot!(encode(&welcome), @r#"{"type":"welcome","protocol_version":1,"client_id":3,"role":"guest","token":"abababababababababababababababab"}"#);
    assert_snapshot!(encode(&snapshot), @r#"{"type":"snapshot","protocol_version":1,"revision":4,"state":{"playback":{"type":"idle"},"volume":null,"pending":[],"singers":[]}}"#);
    assert_snapshot!(encode(&event), @r#"{"type":"event","protocol_version":1,"revision":5,"events":[{"type":"pending_cleared"}]}"#);
    assert_snapshot!(encode(&accepted), @r#"{"type":"accepted","protocol_version":1,"command_id":2,"revision":4}"#);
    assert_snapshot!(encode(&rejected), @r#"{"type":"rejected","protocol_version":1,"command_id":2,"reason":"stale"}"#);
    assert_snapshot!(encode(&pong), @r#"{"type":"pong","protocol_version":1}"#);
    assert_snapshot!(encode(&error), @r#"{"type":"error","protocol_version":1,"code":"invalid_session"}"#);
    for frame in [welcome, snapshot, event, accepted, rejected, pong, error] {
        assert_eq!(
            decode_server(&encode(&frame)).expect("round-trip server message"),
            frame,
            "wire message round-trips"
        );
    }
}

#[test]
fn strict_decoder_rejects_wrong_version_and_unknown_fields_at_any_level() {
    for bad in [
        r#"{"type":"hello","protocol_version":2}"#,
        r#"{"type":"hello"}"#,
        r#"{"type":"hello","protocol_version":1,"role":"host"}"#,
        r#"{"type":"hello","protocol_version":1,"token":"not-a-128-bit-token"}"#,
        r#"{"type":"hello","protocol_version":1,"invitation":"not-a-128-bit-token"}"#,
        r#"{"type":"command","protocol_version":1,"command_id":2,"command":{"type":"skip","role":"host"}}"#,
        r#"{"type":"command","protocol_version":1,"command_id":2,"command":{"type":"reorder","entry":2,"index":1}}"#,
        r#"{"type":"command","protocol_version":1,"command_id":2,"command":{"type":"player_event"}}"#,
    ] {
        assert!(
            decode_client(bad).is_err(),
            "invalid message was accepted: {bad}"
        );
    }
    assert_eq!(
        format!("{:?}", SessionToken::new([0xAB; 16])),
        "SessionToken([redacted])",
        "debug output redacts tokens"
    );
}

#[test]
fn oversized_frames_are_rejected_and_invalid_commands_keep_their_id() {
    use crate::{DecodeError, MAX_INBOUND_BYTES};

    let oversized = " ".repeat(MAX_INBOUND_BYTES.saturating_add(1));
    assert_eq!(
        decode_client(&oversized),
        Err(DecodeError::Oversized),
        "an oversized frame is rejected before decoding"
    );
    assert_eq!(
        decode_client(
            r#"{"type":"command","protocol_version":1,"command_id":18,"command":{"type":"skip","role":"host"}}"#
        ),
        Err(DecodeError::Invalid {
            command_id: Some(18)
        }),
        "an invalid command with an identifiable ID can receive a private rejection"
    );
}

#[test]
fn library_rescan_is_a_host_intent_and_worker_result_cannot_be_forged() {
    let raw = r#"{"type":"command","protocol_version":1,"command_id":6,"command":{"type":"rescan_library"}}"#;
    let decoded = decode_client(raw).expect("host rescan is a recognized intent");
    let ClientMessage::Command { command, .. } = decoded else {
        panic!("expected command");
    };
    assert!(
        command.requires_host(),
        "rescan is classified as privileged"
    );
    assert!(
        decode_client(r#"{"type":"command","protocol_version":1,"command_id":7,"command":{"type":"catalog_replaced"}}"#).is_err(),
        "a client cannot submit a report from the library worker"
    );
}

#[test]
fn profile_picture_wire_contract() {
    let frame = ClientMessage::Command {
        protocol_version: VERSION,
        command_id: 1,
        expected_revision: None,
        command: Intent::SelectPicture { picture: 2 },
    };
    let encoded = encode_client(&frame).unwrap();
    assert_snapshot!(encoded, @r#"{"type":"command","protocol_version":1,"command_id":1,"expected_revision":null,"command":{"type":"select_picture","picture":2}}"#);
    assert_eq!(decode_client(&encoded).unwrap(), frame);
    assert_eq!(
        karaoke_core::Command::try_from(Intent::SelectPicture { picture: 5 }),
        Err(WireRejection::InvalidCommand)
    );
    assert!(karaoke_core::Command::try_from(Intent::SelectPicture { picture: 0 }).is_ok());
    let event = WireEvent::SingerChanged {
        singer: crate::SingerView {
            client_id: 1,
            name: "Otter".to_owned(),
            picture: Some(2),
        },
    };
    assert_snapshot!(serde_json::to_string(&event).unwrap(), @r#"{"type":"singer_changed","singer":{"client_id":1,"name":"Otter","picture":2}}"#);
}
