use super::*;

#[test]
fn download_and_queue_frames_preserve_entry_identity_and_validate_intents() {
    let command = r#"{"type":"command","protocol_version":1,"command_id":9,"expected_revision":null,"command":{"type":"request_download_and_queue","url":"https://youtu.be/abcdefghij0","quality":"up_to_360p","captions":true}}"#;
    let decoded = decode_client(command).unwrap();
    assert_eq!(encode_client(&decoded).unwrap(), command);
    assert!(
        decode_client(&command.replace("\"captions\":true", "\"captions\":true,\"job_id\":7"))
            .is_err()
    );

    let snapshot = r#"{"type":"snapshot","protocol_version":1,"revision":3,"state":{"playback":{"type":"idle"},"volume":null,"pending":[{"entry_id":4,"title":"YouTube video abcdefghij0","singer_id":2,"downloading":true}],"singers":[]}}"#;
    let ready = r#"{"type":"event","protocol_version":1,"revision":4,"events":[{"type":"catalog_replaced"},{"type":"entry_ready","entry":{"entry_id":4,"song_id":"installed.mp4","title":"installed","singer_id":2}}]}"#;
    for json in [snapshot, ready] {
        assert_eq!(encode_server(&decode_server(json).unwrap()).unwrap(), json);
    }
    insta::assert_snapshot!(format!("{command}\n{snapshot}\n{ready}"), @r#"
    {"type":"command","protocol_version":1,"command_id":9,"expected_revision":null,"command":{"type":"request_download_and_queue","url":"https://youtu.be/abcdefghij0","quality":"up_to_360p","captions":true}}
    {"type":"snapshot","protocol_version":1,"revision":3,"state":{"playback":{"type":"idle"},"volume":null,"pending":[{"entry_id":4,"title":"YouTube video abcdefghij0","singer_id":2,"downloading":true}],"singers":[]}}
    {"type":"event","protocol_version":1,"revision":4,"events":[{"type":"catalog_replaced"},{"type":"entry_ready","entry":{"entry_id":4,"song_id":"installed.mp4","title":"installed","singer_id":2}}]}
    "#);
}
