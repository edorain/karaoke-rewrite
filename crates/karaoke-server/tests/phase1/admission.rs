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

#[tokio::test]
async fn lan_host_mode_requires_admission_and_preserves_connection_permissions() {
    use karaoke_protocol::{Intent, WireRejection};

    let fixture = Fixture::start().await;
    let (mut guest, _) = Peer::join(fixture.guest, WireRole::Guest, None, None).await;
    let (other, snapshot) = Peer::join(fixture.guest, WireRole::Guest, None, None).await;
    guest.through(snapshot.revision).await;
    for token in [
        None,
        Some(TEST_INVITATION),
        Some(SessionToken::new([1; 16])),
    ] {
        let mut host = host_socket(fixture.guest, token, None).await;
        assert!(matches!(
            host_frame(&mut host).await,
            ServerMessage::Error {
                code: ErrorCode::InvalidSession,
                ..
            }
        ));
    }
    let mut host = host_socket(fixture.guest, Some(guest.token), None).await;
    let mut second_host = host_socket(fixture.guest, Some(other.token), None).await;
    for (socket, id) in [(&mut host, guest.id), (&mut second_host, other.id)] {
        assert!(
            matches!(host_frame(socket).await, ServerMessage::Welcome { client_id, role: WireRole::Host, token: None, .. } if client_id == id)
        );
        assert!(
            matches!(host_frame(socket).await, ServerMessage::Snapshot { state, .. } if state == snapshot.state)
        );
    }
    let clear = ClientMessage::Command {
        protocol_version: VERSION,
        command_id: 91,
        expected_revision: None,
        command: Intent::RescanLibrary,
    };
    host.send(Message::Text(encode_client(&clear).unwrap().into()))
        .await
        .unwrap();
    let receipt = host_frame(&mut host).await;
    assert!(
        matches!(receipt, ServerMessage::Accepted { command_id: 91, .. })
            || matches!(
                receipt,
                ServerMessage::Rejected { command_id: 91, reason, .. }
                    if reason != WireRejection::Forbidden
            ),
        "the host connection passes the host-only check: {receipt:?}"
    );
    guest
        .reject(91, Intent::RescanLibrary, WireRejection::Forbidden)
        .await;
    let original_token = guest.token;
    let (returned, resumed) = guest.rejoin(fixture.guest, WireRole::Guest).await;
    assert_eq!(returned.token, original_token);
    assert_eq!(resumed.state, snapshot.state);
    fixture.stop().await;
}

async fn host_socket(
    bind: SocketAddr,
    token: Option<SessionToken>,
    invitation: Option<SessionToken>,
) -> tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>> {
    let mut request = format!("ws://{bind}/host/ws")
        .into_client_request()
        .unwrap();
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
    socket
}

async fn host_frame(
    socket: &mut tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>,
) -> ServerMessage {
    let frame = timeout(Duration::from_secs(3), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    decode_server(frame.into_text().unwrap().as_str()).unwrap()
}

#[tokio::test]
async fn direct_lan_host_invitation_starts_as_guest_and_requires_matching_origin() {
    let fixture = Fixture::start().await;
    let mut request = format!("ws://{}/host/ws", fixture.guest)
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("origin", "http://wrong.invalid".parse().unwrap());
    assert!(connect_async(request).await.is_err());
    let mut host = host_socket(fixture.guest, None, Some(SessionToken::new([1; 16]))).await;
    assert!(matches!(
        host_frame(&mut host).await,
        ServerMessage::Error {
            code: ErrorCode::InvalidSession,
            ..
        }
    ));
    let mut invited = host_socket(fixture.guest, None, Some(TEST_INVITATION)).await;
    let ServerMessage::Welcome {
        client_id,
        role: WireRole::Guest,
        token: Some(token),
        ..
    } = host_frame(&mut invited).await
    else {
        panic!("new participants start as guests");
    };
    assert!(matches!(
        host_frame(&mut invited).await,
        ServerMessage::Snapshot { .. }
    ));
    let mut host = host_socket(fixture.guest, Some(token), None).await;
    assert!(
        matches!(host_frame(&mut host).await, ServerMessage::Welcome { client_id: id, role: WireRole::Host, token: None, .. } if id == client_id)
    );
    fixture.stop().await;
}
