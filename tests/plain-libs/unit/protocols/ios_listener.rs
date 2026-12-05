use super::*;
use socket2::{Domain, Protocol, Socket, Type};
use std::net::Ipv4Addr;
use std::time::Duration;
use tokio::net::TcpStream;

#[tokio::test]
async fn foreground_recovers_closed_listener_and_preserves_healthy_or_stopped_service() {
    // A socket still owned by the process, bound to its original address, but no
    // longer listening. No task failure or network change accompanies the loss.
    let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP)).unwrap();
    socket
        .bind(&SocketAddr::from((Ipv4Addr::LOCALHOST, 0)).into())
        .unwrap();
    socket.set_nonblocking(true).unwrap();
    let socket = TcpListener::from_std(socket.into()).unwrap();
    let addr = socket.local_addr().unwrap();
    let (resumed, events) = watch::channel(());
    let mut listener = Listener::with_events(socket, events).unwrap();
    resumed.send_replace(());
    let mut accepting = Box::pin(listener.accept_with(TcpListener::accept));
    // Poll the resume and let the next accept register with the reactor.
    std::future::poll_fn(|cx| {
        let _ = accepting.as_mut().poll(cx);
        std::task::Poll::Ready(())
    })
    .await;
    let connection = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(500))
        .expect("original address must accept after foreground");
    accepting.await.unwrap().unwrap();
    drop(connection);

    // A connection queued before a healthy resume must survive that resume.
    let queued = TcpStream::connect(addr).await.unwrap();
    resumed.send_replace(());
    let (_, peer) = tokio::time::timeout(
        Duration::from_secs(2),
        listener.accept_with(TcpListener::accept),
    )
    .await
    .unwrap()
    .unwrap()
    .unwrap();
    assert_eq!(peer, queued.local_addr().unwrap());
    drop(listener);
    resumed.send_replace(());
    assert!(std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_err());
}
