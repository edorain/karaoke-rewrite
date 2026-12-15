use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::debug;

use super::{Message, Session};

pub(super) async fn drive(
    receiver: &mut mpsc::Receiver<Message>,
    shutdown: &CancellationToken,
    mut session: Session,
) {
    // mpsc::Receiver::recv and cancellation are both cancel safe.
    loop {
        let message = tokio::select! {
            biased;
            () = shutdown.cancelled() => break,
            message = receiver.recv() => message,
        };
        match message {
            Some(Message::Join {
                role,
                token,
                outbound,
                cancelled,
                response,
            }) => {
                let joined = session.join(role, token, outbound, cancelled);
                if response.send(joined).is_err()
                    && let Some(connection) = joined
                {
                    session.disconnect(connection);
                }
            }
            Some(Message::Command {
                connection,
                request,
            }) => session.command(connection, request),
            Some(Message::Disconnect(connection)) => session.disconnect(connection),
            Some(Message::Inspect(reply)) => {
                if reply.send(session.diagnostics()).is_err() {
                    debug!("diagnostic requester disconnected");
                }
            }
            #[cfg(test)]
            Some(Message::LibraryScanned(scan)) => session.library_scanned(scan),
            Some(Message::LibraryScannedAt(generation, scan)) => {
                if session.accepts_scan(generation) {
                    session.library_scanned(scan);
                }
            }
            Some(Message::RenameFinished(result)) => session.rename_finished(result),
            Some(Message::DeleteFinished(result)) => session.delete_finished(result),
            Some(Message::DownloadFinished(id, result)) => match result {
                Ok(song) => session.download_installed(id, song),
                Err(status) => session.download_finished(id, status),
            },
            Some(Message::PlayerObserved(observation)) => session.player_observed(observation),
            Some(Message::BrowseLibrary { query, reply }) => {
                if reply.send(session.library_page(&query)).is_err() {
                    debug!("library requester disconnected");
                }
            }
            None => break,
        }
    }
    for (_, connection) in session.connections {
        connection.cancelled.cancel();
    }
}
