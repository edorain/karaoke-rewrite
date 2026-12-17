use crate::{
    ServerMessage, VERSION, WireDownloadJob, WireDownloadStatus, decode_client, decode_server,
    encode_server,
};

#[test]
fn download_envelopes_round_trip_and_reject_unexpected_request_fields() {
    let messages = [
        ServerMessage::DownloadsAvailable {
            protocol_version: VERSION,
        },
        ServerMessage::DownloadQueue {
            protocol_version: VERSION,
            jobs: vec![WireDownloadJob {
                job_id: 7,
                video_id: "abcdefghij0".to_owned(),
            }],
        },
        ServerMessage::DownloadStatus {
            protocol_version: VERSION,
            job_id: 7,
            status: WireDownloadStatus::TimedOut,
        },
    ];
    let encoded: Vec<_> = messages
        .iter()
        .map(|message| {
            let json = encode_server(message).expect("encode download message");
            assert_eq!(
                &decode_server(&json).expect("decode download message"),
                message,
                "successful round trip"
            );
            json
        })
        .collect();
    insta::assert_snapshot!(encoded.join("\n"), @r#"
    {"type":"downloads_available","protocol_version":1}
    {"type":"download_queue","protocol_version":1,"jobs":[{"job_id":7,"video_id":"abcdefghij0"}]}
    {"type":"download_status","protocol_version":1,"job_id":7,"status":"timed_out"}
    "#);
    let request = r#"{"type":"command","protocol_version":1,"command_id":1,"command":{"type":"request_download","url":"https://youtu.be/abcdefghij0"}}"#;
    let cancel = r#"{"type":"command","protocol_version":1,"command_id":2,"command":{"type":"cancel_download","job_id":7}}"#;
    insta::assert_snapshot!([request, cancel].map(|raw| {
        let message = decode_client(raw).expect("decode download intent");
        crate::encode_client(&message).expect("encode download intent")
    }).join("\n"), @r#"
    {"type":"command","protocol_version":1,"command_id":1,"expected_revision":null,"command":{"type":"request_download","url":"https://youtu.be/abcdefghij0"}}
    {"type":"command","protocol_version":1,"command_id":2,"expected_revision":null,"command":{"type":"cancel_download","job_id":7}}
    "#);
    let forged = request.replace("\"url\":", "\"role\":\"host\",\"url\":");
    assert!(decode_client(&forged).is_err(), "reject forged authority");
}

#[test]
fn download_details_and_queue_full_rejection_round_trip() {
    use crate::{WireDownloadCopy, WireDownloadQuality, WireRejection};

    let messages = [
        ServerMessage::DownloadDetails {
            protocol_version: VERSION,
            copy: WireDownloadCopy {
                job_id: 7,
                video_id: "abcdefghij0".to_owned(),
                quality: WireDownloadQuality::UpTo360p,
                captions: true,
            },
        },
        ServerMessage::Rejected {
            protocol_version: VERSION,
            command_id: 9,
            reason: WireRejection::DownloadQueueFull,
        },
    ];
    let encoded = messages.map(|message| {
        let json = encode_server(&message).expect("encode download feedback");
        assert_eq!(
            decode_server(&json).expect("decode download feedback"),
            message
        );
        json
    });
    insta::assert_snapshot!(encoded.join("\n"), @r#"
    {"type":"download_details","protocol_version":1,"copy":{"job_id":7,"video_id":"abcdefghij0","quality":"up_to_360p","captions":true}}
    {"type":"rejected","protocol_version":1,"command_id":9,"reason":"download_queue_full"}
    "#);
}
