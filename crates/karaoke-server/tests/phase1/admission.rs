use std::{net::SocketAddr, time::Duration};

use futures_util::{SinkExt, StreamExt};
use karaoke_protocol::{
    ClientMessage, ErrorCode, ServerMessage, SessionToken, VERSION, WireRole, decode_server,
    encode_client,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

use super::fixture::{Fixture, Peer};
use crate::web::TEST_INVITATION;

#[tokio::test]
async fn invitation_admission_and_catalog_access_require_current_credentials() {
    let fixture = Fixture::start().await;
    for (token, invitation) in [
        (None, None),
        (None, Some(SessionToken::new([1; 16]))),
        (Some(SessionToken::new([1; 16])), None),
        (Some(TEST_INVITATION), None),
    ] {
        assert_eq!(
            rejected_hello(fixture.guest, token, invitation).await,
            ServerMessage::Error {
                protocol_version: VERSION,
                code: ErrorCode::InvalidSession
            }
        );
    }
    let (first, _) = Peer::join(fixture.guest, WireRole::Guest, None, None).await;
    let (second, snapshot) = Peer::join(fixture.guest, WireRole::Guest, None, None).await;
    assert_ne!(first.token, second.token);
    assert_eq!(snapshot.state.singers.len(), 2);
    let (tab, resumed) = Peer::join(fixture.guest, WireRole::Guest, Some(first.token), None).await;
    assert_eq!(tab.id, first.id);
    assert_eq!(resumed, snapshot);
    for token in [
        None,
        Some(TEST_INVITATION),
        Some(SessionToken::new([1; 16])),
    ] {
        assert!(
            catalog(fixture.guest, token)
                .await
                .starts_with("HTTP/1.0 401")
        );
    }
    let page = catalog(fixture.guest, Some(first.token)).await;
    assert!(page.starts_with("HTTP/1.0 200"));
    assert!(page.contains("first.mp4"));
    assert!(!page.contains(&String::from(TEST_INVITATION)));
    fixture.stop().await;
}

async fn rejected_hello(
    bind: SocketAddr,
    token: Option<SessionToken>,
    invitation: Option<SessionToken>,
) -> ServerMessage {
    let mut request = format!("ws://{bind}/ws").into_client_request().unwrap();
    request
        .headers_mut()
        .insert("origin", format!("http://{bind}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let hello = ClientMessage::Hello {
        protocol_version: VERSION,
        token,
        invitation,
        last_revision: None,
    };
    socket
        .send(Message::Text(encode_client(&hello).unwrap().into()))
        .await
        .unwrap();
    let frame = timeout(Duration::from_secs(3), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    decode_server(frame.into_text().unwrap().as_str()).unwrap()
}

async fn catalog(bind: SocketAddr, token: Option<SessionToken>) -> String {
    timeout(Duration::from_secs(3), async {
        let mut socket = TcpStream::connect(bind).await.unwrap();
        let authorization = token.map_or_else(String::new, |token| {
            format!("Authorization: Bearer {}\r\n", String::from(token))
        });
        let request = format!("GET /library HTTP/1.0\r\nHost: {bind}\r\n{authorization}\r\n");
        socket.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).await.unwrap();
        response
    })
    .await
    .unwrap()
}
