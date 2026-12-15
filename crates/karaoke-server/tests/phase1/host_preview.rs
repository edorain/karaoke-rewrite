use std::{net::SocketAddr, time::Duration};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

use super::fixture::Fixture;

#[tokio::test]
async fn host_preview_preserves_controls_on_the_loopback_listener() {
    let fixture = Fixture::start().await;
    let preview = get(fixture.host, "/admin-preview").await;
    assert!(preview.starts_with("HTTP/1.0 200"), "{preview}");
    for control in [
        r#"href="/tv""#,
        r#"href="/assets/admin-preview.css""#,
        r#"src="/assets/phone.mjs""#,
        r#"id="current-title""#,
        r#"id="queue""#,
        r#"id="rescan""#,
        r#"id="download-jobs""#,
    ] {
        assert!(preview.contains(control), "missing {control}");
    }
    let legacy = get(fixture.host, "/").await;
    assert!(legacy.contains(r#"href="/admin-preview""#));
    assert!(legacy.contains(r#"href="/assets/karaoke.css""#));
    let css = get(fixture.host, "/assets/admin-preview.css").await;
    assert!(css.contains("content-type: text/css"));

    for path in ["/admin-preview", "/assets/admin-preview.css"] {
        let guest = get(fixture.guest, path).await;
        assert!(guest.starts_with("HTTP/1.0 404"), "{guest}");
    }
    assert!(
        !get(fixture.guest, "/")
            .await
            .contains(r#"href="/admin-preview""#)
    );
    fixture.stop().await;
}

async fn get(address: SocketAddr, path: &str) -> String {
    timeout(Duration::from_secs(3), async {
        let mut connection = TcpStream::connect(address).await.expect("HTTP connection");
        let request = format!("GET {path} HTTP/1.0\r\nHost: {address}\r\n\r\n");
        connection
            .write_all(request.as_bytes())
            .await
            .expect("HTTP request");
        let mut response = String::new();
        connection
            .read_to_string(&mut response)
            .await
            .expect("complete HTTP response");
        response
    })
    .await
    .expect("HTTP request finishes promptly")
}
