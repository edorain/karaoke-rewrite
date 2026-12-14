//! Download admission and transition acceptance tests.

#[cfg(test)]
mod tests {

    use karaoke_core::{ClientId, Role};
    use karaoke_jobs::{DownloadError, JobStatus, Jobs, VideoId};

    fn video(number: u8) -> VideoId {
        VideoId::from_url(&format!("https://youtu.be/abcdefghij{number}")).unwrap()
    }

    #[test]
    fn two_guests_share_one_job_and_only_the_host_can_cancel_it() {
        let mut jobs = Jobs::default();
        let first = ClientId::new(1);
        let second = ClientId::new(2);
        let id = jobs.request(first, video(0)).unwrap();
        assert_eq!(
            jobs.request(second, video(0)),
            Ok(id),
            "duplicate video shares work"
        );
        assert_eq!(
            jobs.start_next(),
            Some((id, video(0))),
            "one worker claims the job"
        );
        assert_eq!(
            jobs.cancel(Role::Guest, id),
            Err(DownloadError::Forbidden),
            "guest cannot cancel shared work"
        );
        assert_eq!(
            jobs.latest(first).unwrap().status,
            JobStatus::Running,
            "rejected cancellation leaves job intact"
        );
        assert_eq!(
            jobs.cancel(Role::Host, id),
            Ok(true),
            "host can signal the running worker"
        );
        assert_eq!(jobs.start_next(), None, "wait for cancellation cleanup");
        assert!(
            jobs.finish(id, JobStatus::Cancelled),
            "worker confirms cleanup"
        );
        for client in [first, second] {
            assert_eq!(
                jobs.latest(client).unwrap().status,
                JobStatus::Cancelled,
                "each requester can recover the outcome"
            );
        }
    }

    #[test]
    fn admission_is_bounded_and_a_full_queue_can_still_coalesce() {
        let mut jobs = Jobs::default();
        for number in 0_u8..8 {
            jobs.request(ClientId::new(u64::from(number)), video(number))
                .unwrap();
        }
        assert_eq!(
            jobs.request(ClientId::new(1), video(8)),
            Err(DownloadError::ClientBusy),
            "client can hold only one request"
        );
        assert_eq!(
            jobs.request(ClientId::new(8), video(8)),
            Err(DownloadError::Full),
            "eight distinct jobs fill the queue"
        );
        let coalesced = jobs.request(ClientId::new(8), video(0)).unwrap();
        assert_eq!(
            jobs.start_next(),
            Some((coalesced, video(0))),
            "go in original request order"
        );
        assert_eq!(jobs.start_next(), None, "run one download at a time");
        assert!(
            jobs.finish(coalesced, JobStatus::TimedOut),
            "timeout releases the slot"
        );
        assert_eq!(
            jobs.latest(ClientId::new(8)).unwrap().status,
            JobStatus::TimedOut,
            "share timeout with a later requester"
        );
        assert!(
            jobs.request(ClientId::new(8), video(8)).is_ok(),
            "requester can retry after a terminal outcome"
        );
    }

    #[test]
    fn accepts_only_single_youtube_video_links() {
        assert_eq!(
            VideoId::from_url("https://www.youtube.com/watch?v=abcdefghij0&si=example"),
            Some(video(0)),
            "common share parameters do not change video identity",
        );
        for url in [
            "http://youtu.be/abcdefghij0",
            "https://youtube.com.evil.example/watch?v=abcdefghij0",
            "https://www.youtube.com/watch?v=abcdefghij0&list=example",
            "https://www.youtube.com/watch?v=abcdefghij0&v=abcdefghij1",
            "https://youtu.be/../../evil",
        ] {
            assert!(VideoId::from_url(url).is_none(), "reject {url}");
        }
    }

    #[test]
    fn pending_cancellation_and_stale_completion_do_not_affect_other_jobs() {
        let mut jobs = Jobs::default();
        let first = ClientId::new(1);
        let second = ClientId::new(2);
        let running = jobs.request(first, video(0)).unwrap();
        let pending = jobs.request(second, video(1)).unwrap();
        assert_eq!(
            jobs.start_next(),
            Some((running, video(0))),
            "start first job"
        );
        assert_eq!(
            jobs.cancel(Role::Host, pending),
            Ok(false),
            "cancel without starting pending work"
        );
        assert!(
            !jobs.finish(pending, JobStatus::Failed),
            "ignore unrelated worker callback"
        );
        assert!(
            !jobs.finish(running, JobStatus::Pending),
            "ignore nonterminal completion"
        );
        assert!(
            jobs.finish(running, JobStatus::Failed),
            "finish the running job"
        );
        assert_eq!(
            jobs.latest(first).unwrap().status,
            JobStatus::Failed,
            "retain worker outcome"
        );
        assert_eq!(
            jobs.latest(second).unwrap().status,
            JobStatus::Cancelled,
            "retain pending cancellation"
        );
        assert_eq!(jobs.start_next(), None, "cancelled job is never dispatched");
    }
}
