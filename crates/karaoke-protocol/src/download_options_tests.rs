use crate::{
    ServerMessage, VERSION, WireDownloadCopy, WireDownloadQuality, decode_client, decode_server,
    encode_client, encode_server,
};

#[test]
fn download_options_messages_are_strict_and_round_trip() {
    let request = r#"{"type":"command","protocol_version":1,"command_id":1,"expected_revision":null,"command":{"type":"request_download_with_options","url":"https://youtu.be/abcdefghij0","quality":"up_to_360p","captions":true}}"#;
    assert_eq!(
        encode_client(&decode_client(request).unwrap()).unwrap(),
        request
    );
    for invalid in [
        request.replace("up_to_360p", "four_k"),
        request.replace(":true", r#":"yes""#),
        request.replace(r#""captions":true"#, r#""captions":true,"role":"host""#),
    ] {
        assert!(decode_client(&invalid).is_err());
    }
    let queue = ServerMessage::DownloadQueueWithOptions {
        protocol_version: VERSION,
        jobs: vec![WireDownloadCopy {
            job_id: 7,
            video_id: "abcdefghij0".to_owned(),
            quality: WireDownloadQuality::UpTo360p,
            captions: true,
        }],
    };
    let encoded = encode_server(&queue).unwrap();
    assert_eq!(decode_server(&encoded).unwrap(), queue);
    insta::assert_snapshot!(encoded, @r#"{"type":"download_queue_with_options","protocol_version":1,"jobs":[{"job_id":7,"video_id":"abcdefghij0","quality":"up_to_360p","captions":true}]}"#);
}
