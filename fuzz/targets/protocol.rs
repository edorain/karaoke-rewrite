#![no_main]

use karaoke_protocol::{decode_client, decode_server, encode_client, encode_server};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return;
    };
    if let Ok(message) = decode_client(text) {
        let encoded = encode_client(&message).expect("client message encodes");
        assert_eq!(decode_client(&encoded), Ok(message), "client round-trip");
    }
    if let Ok(message) = decode_server(text) {
        let encoded = encode_server(&message).expect("server message encodes");
        let decoded = decode_server(&encoded).expect("encoded server message decodes");
        assert_eq!(decoded, message, "server round-trip");
    }
});
