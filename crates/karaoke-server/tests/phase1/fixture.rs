use std::{net::SocketAddr, path::Path, time::Duration};

use futures_util::{SinkExt, StreamExt};
use karaoke_core::{PlaybackObservation, SongId, Volume};
use karaoke_library::{MediaStore, ScanReport, Song};
use karaoke_player::{Player, PlayerEvent};
use karaoke_protocol::{
    ClientMessage, EntryView, Intent, PublicState, ServerMessage, SessionToken, VERSION, WireEvent,
    WireRejection, WireRole, decode_server, encode_client,
};
use karaoke_testkit::{FakeMediaStore, FakePlayer};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::{mpsc, watch},
    task::JoinSet,
    time::timeout,
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use crate::{
    actor,
    config::Endpoint,
    player_worker::{Desired, Mode},
    web,
};

const TIMEOUT: Duration = Duration::from_secs(3);
const TRACK_TIME: Duration = Duration::from_secs(30);
const SONGS: [&str; 3] = ["first.mp4", "second.mp4", "third.mp4"];
type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub(super) struct Fixture {
    pub(super) guest: SocketAddr,
    pub(super) host: SocketAddr,
    actor: mpsc::Sender<actor::Message>,
    desired: watch::Receiver<Desired>,
    player: FakePlayer,
    shutdown: CancellationToken,
    connections: TaskTracker,
    tasks: JoinSet<()>,
}

impl Fixture {
    pub(super) async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind guests");
        let guest = listener.local_addr().expect("guest address");
        let local = TcpListener::bind("127.0.0.1:0").await.expect("bind host");
        let host = local.local_addr().expect("host address");
        let shutdown = CancellationToken::new();
        let connections = TaskTracker::new();
        let (actor, receiver) = mpsc::channel(actor::MAILBOX_CAPACITY);
        let (requests, _scans) = mpsc::channel(1);
        let (playback, desired) = watch::channel(Desired::default());
        let mut tasks = JoinSet::new();
        let stop = shutdown.clone();
        tasks.spawn(async move {
            let volume = Volume::new(70).expect("valid volume");
            actor::run_with_library(receiver, stop, requests, playback, volume).await;
        });
        let mut player = FakePlayer::default();
        let mut songs = Vec::new();
        for path in SONGS {
            player.set_duration(path.into(), TRACK_TIME);
            songs.push(Song {
                id: SongId::new(path.to_owned()).expect("valid path"),
                title: path.trim_end_matches(".mp4").to_owned(),
            });
        }
        let mut store = FakeMediaStore::default();
        store.set_report(ScanReport {
            songs,
            warnings: Vec::new(),
        });
        actor
            .send(actor::Message::LibraryScanned(store.scan().map(Into::into)))
            .await
            .expect("install the offline catalog");
        let mut fixture = Self {
            guest,
            host,
            actor,
            desired,
            player,
            shutdown,
            connections,
            tasks,
        };
        fixture.serve(listener, guest, WireRole::Guest);
        fixture.serve(local, host, WireRole::Host);
        fixture
    }

    fn serve(&mut self, listener: TcpListener, bind: SocketAddr, role: WireRole) {
        let stop = self.shutdown.clone();
        let router = web::router(web::Listener {
            endpoint: Endpoint {
                bind,
                origin: format!("http://{bind}"),
                authority: bind.to_string(),
            },
            role,
            invitation: web::TEST_INVITATION,
            actor: self.actor.clone(),
            shutdown: stop.clone(),
            connections: self.connections.clone(),
            debug_state: false,
        });
        self.tasks.spawn(async move {
            axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(stop.cancelled_owned())
            .await
            .expect("listener shuts down");
        });
    }

    pub(super) async fn play(&mut self, path: &str, peers: &mut [&mut Peer]) {
        let track = self.desired.borrow().track.clone().expect("track selected");
        assert_eq!(track.mode, Mode::Loading, "actor schedules a load");
        assert_eq!(track.song.as_str(), path, "actor selected the right file");
        self.player
            .load(Path::new(path), track.token)
            .expect("load from fake media");
        let Some(PlayerEvent::Loaded(token)) = self.player.next_event() else {
            panic!("fake player must report readiness");
        };
        self.observe(PlaybackObservation::Loaded(token)).await;
        expect_event(peers, &[WireEvent::PlaybackStarted]).await;
        assert_eq!(
            self.desired.borrow().track.as_ref().map(|track| track.mode),
            Some(Mode::Playing),
            "actor authorizes playback after readiness"
        );
        self.player.play().expect("fake starts the loaded song");
    }

    pub(super) async fn finish_track(&mut self) {
        self.player.advance(TRACK_TIME);
        let Some(PlayerEvent::Ended(token)) = self.player.next_event() else {
            panic!("virtual time must finish the playing track");
        };
        self.observe(PlaybackObservation::Ended(token)).await;
    }

    async fn observe(&self, observation: PlaybackObservation) {
        self.actor
            .send(actor::Message::PlayerObserved(observation))
            .await
            .expect("deliver fake player observation");
    }

    pub(super) fn assert_idle(&self) {
        assert!(
            self.desired.borrow().track.is_none(),
            "actor has no remaining track"
        );
    }

    pub(super) async fn stop(self) {
        self.shutdown.cancel();
        timeout(TIMEOUT, self.tasks.join_all())
            .await
            .expect("owned tasks shut down");
        self.connections.close();
        timeout(TIMEOUT, self.connections.wait())
            .await
            .expect("upgraded connections shut down");
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Snapshot {
    pub(super) revision: u64,
    pub(super) state: PublicState,
}

pub(super) struct Peer {
    socket: Socket,
    pub(super) id: u64,
    pub(super) token: SessionToken,
    pub(super) revision: u64,
}

impl Peer {
    pub(super) async fn join(
        bind: SocketAddr,
        role: WireRole,
        saved: Option<SessionToken>,
        last_revision: Option<u64>,
    ) -> (Self, Snapshot) {
        let mut request = format!("ws://{bind}/ws")
            .into_client_request()
            .expect("valid upgrade request");
        request.headers_mut().insert(
            "origin",
            format!("http://{bind}").parse().expect("valid origin"),
        );
        let (mut socket, _) = timeout(TIMEOUT, connect_async(request))
            .await
            .expect("upgrade responds")
            .expect("upgrade succeeds");
        send(
            &mut socket,
            &ClientMessage::Hello {
                protocol_version: VERSION,
                token: saved,
                invitation: saved.is_none().then_some(web::TEST_INVITATION),
                last_revision,
            },
        )
        .await;
        let ServerMessage::Welcome {
            client_id,
            role: actual,
            token,
            ..
        } = receive(&mut socket).await
        else {
            panic!("welcome must be the first frame");
        };
        assert_eq!(actual, role, "the listener assigns authority");
        assert_eq!(
            token.is_some(),
            saved.is_none(),
            "only new sessions receive tokens"
        );
        let token = token.or(saved).expect("issued or saved token");
        let ServerMessage::Snapshot {
            revision, state, ..
        } = receive(&mut socket).await
        else {
            panic!("snapshot must precede live events");
        };
        (
            Self {
                socket,
                id: client_id,
                token,
                revision,
            },
            Snapshot { revision, state },
        )
    }

    pub(super) async fn rejoin(self, bind: SocketAddr, role: WireRole) -> (Self, Snapshot) {
        let token = self.token;
        let revision = self.revision;
        self.close().await;
        Self::join(bind, role, Some(token), Some(revision)).await
    }

    pub(super) async fn close(mut self) {
        self.socket.close(None).await.expect("close client");
    }

    pub(super) async fn command(&mut self, command_id: u64, command: Intent) {
        send(
            &mut self.socket,
            &ClientMessage::Command {
                protocol_version: VERSION,
                command_id,
                expected_revision: Some(self.revision),
                command,
            },
        )
        .await;
    }

    pub(super) async fn reject(&mut self, command_id: u64, command: Intent, reason: WireRejection) {
        self.command(command_id, command).await;
        assert_eq!(
            receive(&mut self.socket).await,
            ServerMessage::Rejected {
                protocol_version: VERSION,
                command_id,
                reason
            },
            "the origin receives the expected private rejection"
        );
    }

    pub(super) async fn change(
        &mut self,
        followers: &mut [&mut Self],
        command_id: u64,
        command: Intent,
    ) -> Vec<WireEvent> {
        self.command(command_id, command).await;
        let events = self.event().await;
        assert_eq!(
            receive(&mut self.socket).await,
            ServerMessage::Accepted {
                protocol_version: VERSION,
                command_id,
                revision: self.revision
            },
            "receipt follows the accepted revision"
        );
        assert!(
            followers
                .iter()
                .all(|peer| peer.revision.checked_add(1) == Some(self.revision)),
            "all clients advance from the same base revision"
        );
        expect_event(followers, &events).await;
        events
    }

    pub(super) async fn through(&mut self, revision: u64) {
        while self.revision < revision {
            self.event().await;
        }
    }

    pub(super) async fn event(&mut self) -> Vec<WireEvent> {
        let ServerMessage::Event {
            revision, events, ..
        } = receive(&mut self.socket).await
        else {
            panic!("expected the next event batch");
        };
        assert_eq!(
            revision,
            self.revision
                .checked_add(1)
                .expect("bounded scenario revision"),
            "event revisions are contiguous"
        );
        self.revision = revision;
        events
    }

    pub(super) async fn receipt(&mut self) -> ServerMessage {
        receive(&mut self.socket).await
    }
}

pub(super) async fn expect_event(peers: &mut [&mut Peer], expected: &[WireEvent]) {
    for peer in peers {
        assert_eq!(
            peer.event().await,
            expected,
            "all clients receive the same ordered event batch"
        );
    }
}

pub(super) async fn add(
    peer: &mut Peer,
    followers: &mut [&mut Peer],
    command_id: u64,
    song_id: &str,
) -> EntryView {
    let events = peer
        .change(
            followers,
            command_id,
            Intent::AddToQueue {
                song_id: song_id.to_owned(),
            },
        )
        .await;
    let Some(WireEvent::EntryAdded { entry }) = events.first() else {
        panic!("queue changes start with the yielded entry");
    };
    assert_eq!(entry.song_id, song_id, "queue preserves the selected song");
    entry.clone()
}

async fn send(socket: &mut Socket, payload: &ClientMessage) {
    let text = encode_client(payload).expect("encode client message");
    timeout(TIMEOUT, socket.send(Message::Text(text.into())))
        .await
        .expect("send does not block")
        .expect("send frame");
}

async fn receive(socket: &mut Socket) -> ServerMessage {
    let text = timeout(TIMEOUT, socket.next())
        .await
        .expect("server replies")
        .expect("socket remains open")
        .expect("valid frame")
        .into_text()
        .expect("text frame");
    decode_server(text.as_str()).expect("valid server message")
}
