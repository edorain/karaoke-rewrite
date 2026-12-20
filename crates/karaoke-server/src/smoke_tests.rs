use std::{collections::BTreeSet, net::SocketAddr, time::Duration};

use futures_util::{SinkExt, StreamExt};
use karaoke_protocol::{
    ClientMessage, ServerMessage, VERSION, WireRole, decode_server, encode_client,
};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::mpsc,
    task::JoinSet,
    time::timeout,
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use crate::{actor, config::Endpoint, web};

type Client = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn receive(client: &mut Client) -> ServerMessage {
    let frame = timeout(Duration::from_secs(2), client.next())
        .await
        .expect("server replies")
        .expect("socket remains open")
        .expect("valid frame");
    let text = frame.into_text().expect("text frame");
    decode_server(text.as_str()).expect("valid server message")
}

async fn send(client: &mut Client, message: &ClientMessage) {
    let text = encode_client(message).expect("encode client message");
    client
        .send(Message::Text(text.into()))
        .await
        .expect("send frame");
}

struct Fixture {
    bind: SocketAddr,
    origin: String,
    shutdown: CancellationToken,
    connections: TaskTracker,
    tasks: JoinSet<()>,
}

async fn start() -> Fixture {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback");
    let bind = listener.local_addr().expect("listener address");
    let origin = format!("http://{bind}");
    let shutdown = CancellationToken::new();
    let connections = TaskTracker::new();
    let (tx, rx) = mpsc::channel(actor::MAILBOX_CAPACITY);
    let stop = shutdown.clone();
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        actor::run(rx, stop, BTreeSet::new()).await;
    });
    let router = web::router(web::Listener {
        endpoint: Endpoint {
            bind,
            origin: origin.clone(),
            authority: bind.to_string(),
        },
        role: WireRole::Guest,
        invitation: web::TEST_INVITATION,
        actor: tx,
        shutdown: shutdown.clone(),
        connections: connections.clone(),
        debug_state: false,
    });
    let stop = shutdown.clone();
    tasks.spawn(async move {
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(stop.cancelled_owned())
        .await
        .expect("server shuts down");
    });
    Fixture {
        bind,
        origin,
        shutdown,
        connections,
        tasks,
    }
}

async fn verify_origin_rejection(url: &str) {
    let mut wrong_origin = url.into_client_request().expect("valid upgrade request");
    wrong_origin.headers_mut().insert(
        "origin",
        "http://wrong.invalid".parse().expect("valid header"),
    );
    assert!(
        connect_async(wrong_origin).await.is_err(),
        "unapproved origins cannot upgrade"
    );
}

#[tokio::test]
#[ignore = "requires permission to open loopback TCP sockets"]
async fn real_websocket_welcomes_snapshots_and_pongs() {
    let fixture = start().await;
    let url = format!("ws://{}/ws", fixture.bind);
    verify_origin_rejection(&url).await;
    let mut request = url.into_client_request().expect("valid upgrade request");
    request.headers_mut().insert(
        "origin",
        fixture.origin.parse().expect("valid origin header"),
    );
    let (mut client, _) = connect_async(request).await.expect("upgrade succeeds");
    send(
        &mut client,
        &ClientMessage::Hello {
            protocol_version: VERSION,
            token: None,
            invitation: Some(web::TEST_INVITATION),
            last_revision: None,
        },
    )
    .await;
    assert!(
        matches!(
            receive(&mut client).await,
            ServerMessage::Welcome {
                role: WireRole::Guest,
                token: Some(_),
                ..
            }
        ),
        "the guest receives its own token"
    );
    assert!(
        matches!(receive(&mut client).await, ServerMessage::Snapshot { .. }),
        "snapshot arrives before live frames"
    );
    send(
        &mut client,
        &ClientMessage::Ping {
            protocol_version: VERSION,
        },
    )
    .await;
    assert!(
        matches!(receive(&mut client).await, ServerMessage::Pong { .. }),
        "application ping receives pong"
    );
    client.close(None).await.expect("close client");
    fixture.shutdown.cancel();
    assert!(
        timeout(Duration::from_secs(3), fixture.tasks.join_all())
            .await
            .is_ok(),
        "owned tasks shut down"
    );
    fixture.connections.close();
    assert!(
        timeout(Duration::from_secs(3), fixture.connections.wait())
            .await
            .is_ok(),
        "upgraded connections shut down"
    );
}
