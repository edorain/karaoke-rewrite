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
    while let Some(message) = tokio::select! {
        biased;
        () = shutdown.cancelled() => None,
        message = receiver.recv() => message,
    } {
        dispatch(&mut session, message);
    }
    for (_, connection) in session.connections {
        connection.cancelled.cancel();
    }
}

pub(super) fn dispatch(session: &mut Session, message: Message) {
    match message {
        Message::Join {
            role,
            token,
            outbound,
            cancelled,
            response,
        } => {
            let joined = session.join(role, token, outbound, cancelled);
            if response.send(joined).is_err()
                && let Some(connection) = joined
            {
                session.disconnect(connection);
            }
        }
        Message::Command {
            connection,
            request,
        } => session.command(connection, request),
        Message::Disconnect(connection) => session.disconnect(connection),
        Message::Authenticate(token, reply) => session.authenticate(token, reply),
        Message::Inspect(reply) => {
            if reply.send(session.diagnostics()).is_err() {
                debug!("diagnostic requester disconnected");
            }
        }
        #[cfg(test)]
        Message::LibraryScanned(scan) => session.library_scanned(scan),
        Message::LibraryScannedAt(generation, scan) => {
            if session.accepts_scan(generation) {
                session.library_scanned(scan);
            }
        }
        Message::RenameFinished(result) => session.rename_finished(result),
        Message::DeleteFinished(result) => session.delete_finished(result),
        Message::DownloadFinished(id, result) => match result {
            Ok(song) => session.download_installed(id, song),
            Err(status) => session.download_finished(id, status),
        },
        Message::InstrumentalFinished(song, ready) => {
            session.instrumental_finished(song, ready);
        }
        Message::InstrumentalsReconciled(result) => session.instrumentals_reconciled(result),
        Message::PlayerObserved(observation) => session.player_observed(observation),
        Message::StartupAudioLoaded(token, mode) => session.startup_audio_loaded(token, mode),
        Message::AudioFinished(token, mode, success) => {
            session.audio_finished(token, mode, success);
        }
        Message::SeekDuration(token, duration) => session.media_length(token, duration),
        Message::SeekFailed(request) => session.seek_failed(request),
        Message::Loudness(message) => session.loudness_message(message),
        Message::TuningFinished(request, success) => session.tuning_finished(request, success),
        Message::TuningSource(token, source, reply) => session.source_reply(token, source, reply),
        Message::StartupTuningFinished(token, settings) => session.started_tuning(token, settings),
        Message::Subtitles(message) => session.subtitle_message(message),
        Message::LyricsFound(request, result) => session.lyrics_found(&request, result),
        Message::LyricsInstalled(result) => session.lyrics_installed(result),
        Message::BrowseLibrary { query, reply } => session.browse_reply(&query, reply),
    }
}
