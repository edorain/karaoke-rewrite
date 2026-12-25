use std::{net::SocketAddr, time::Duration};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

use super::fixture::Fixture;

#[tokio::test]
async fn redesigned_host_controls_are_the_loopback_default() {
    let fixture = Fixture::start().await;
    let host = get(fixture.host, "/").await;
    assert!(host.starts_with("HTTP/1.0 200"), "{host}");
    for control in [
        r#"class="local-host""#,
        r#"data-role="guest""#,
        r#"href="/tv""#,
        r#"href="/assets/host.css""#,
        r#"src="/assets/phone.mjs""#,
        r#"id="current-title""#,
        r#"id="queue-entries""#,
        r#"id="rescan""#,
        r#"id="download-jobs""#,
    ] {
        assert!(host.contains(control), "missing {control}");
    }
    assert!(!host.contains("Classic controls"));
    let bookmark = get(fixture.host, "/admin-preview").await;
    assert!(bookmark.starts_with("HTTP/1.0 308"), "{bookmark}");
    assert!(bookmark.contains("\r\nlocation: /\r\n"), "{bookmark}");
    let css = get(fixture.host, "/assets/host.css").await;
    assert!(css.contains("content-type: text/css"));
    assert!(
        css.contains("body:not([data-role=host]) [data-host]"),
        "host-only components stay hidden until the connection is granted Host"
    );
    for path in ["/assets/admin-preview.css", "/assets/karaoke.css"] {
        let retired = get(fixture.host, path).await;
        assert!(retired.starts_with("HTTP/1.0 404"), "{retired}");
    }

    for path in [
        "/admin-preview",
        "/assets/host.css",
        "/assets/admin-preview.css",
    ] {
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
