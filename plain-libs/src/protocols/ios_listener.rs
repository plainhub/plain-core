//! An iOS accept loop owns its configured address until the service is stopped.
//! Suspension can close the kernel listener without ending that loop.
use std::{ffi::c_void, io, net::SocketAddr, os::fd::AsRawFd, ptr, sync::OnceLock};
use tokio::{net::TcpListener, sync::watch};

type Pointer = *const c_void;
type Notification = unsafe extern "C" fn(Pointer, Pointer, Pointer, Pointer, Pointer);

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFNotificationCenterGetLocalCenter() -> Pointer;
    fn CFNotificationCenterAddObserver(
        center: Pointer,
        observer: Pointer,
        callback: Notification,
        name: Pointer,
        object: Pointer,
        suspension_behavior: isize,
    );
}

#[cfg(target_os = "ios")]
#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    static UIApplicationWillEnterForegroundNotification: Pointer;
}

fn foreground(name: Pointer) -> watch::Receiver<()> {
    static EVENTS: OnceLock<watch::Sender<()>> = OnceLock::new();
    unsafe extern "C" fn notify(_: Pointer, observer: Pointer, _: Pointer, _: Pointer, _: Pointer) {
        // The observer points to the sender in process-lifetime storage.
        unsafe { &*observer.cast::<watch::Sender<()>>() }.send_replace(());
    }
    let sender = EVENTS.get_or_init(|| watch::channel(()).0);
    let receiver = sender.subscribe();
    static REGISTER: std::sync::Once = std::sync::Once::new();
    REGISTER.call_once(|| unsafe {
        CFNotificationCenterAddObserver(
            CFNotificationCenterGetLocalCenter(),
            ptr::from_ref(sender).cast(),
            notify,
            name,
            ptr::null(),
            4, // kCFNotificationSuspensionBehaviorDeliverImmediately
        );
    });
    receiver
}

pub(crate) struct Listener {
    socket: Option<TcpListener>,
    address: SocketAddr,
    foreground: watch::Receiver<()>,
}

impl Listener {
    #[cfg(target_os = "ios")]
    pub(crate) fn new(socket: TcpListener) -> io::Result<Self> {
        let events = foreground(unsafe { UIApplicationWillEnterForegroundNotification });
        Self::with_events(socket, events)
    }

    fn with_events(socket: TcpListener, foreground: watch::Receiver<()>) -> io::Result<Self> {
        Ok(Self {
            address: socket.local_addr()?,
            socket: Some(socket),
            foreground,
        })
    }

    fn restore(&mut self) -> io::Result<()> {
        let socket = self.socket.as_ref().expect("accept loop owns its listener");
        // TCP_CONNECTION_INFO is a public Darwin socket option. Query our own
        // descriptor: an unrelated process could have bound the same port.
        let mut info = std::mem::MaybeUninit::<libc::tcp_connection_info>::zeroed();
        let mut len = size_of::<libc::tcp_connection_info>() as libc::socklen_t;
        let rc = unsafe {
            libc::getsockopt(
                socket.as_raw_fd(),
                libc::IPPROTO_TCP,
                libc::TCP_CONNECTION_INFO,
                info.as_mut_ptr().cast(),
                &mut len,
            )
        };
        if rc == 0 {
            // Darwin TCPS_LISTEN. A bound socket can outlive its TCP control block.
            if unsafe { info.assume_init() }.tcpi_state == 1 {
                return Ok(());
            }
        } else {
            let error = io::Error::last_os_error();
            if !matches!(
                error.raw_os_error(),
                Some(libc::ECONNRESET | libc::EBADF | libc::ENOTCONN)
            ) {
                return Err(error);
            }
        }
        drop(self.socket.take());
        let socket = std::net::TcpListener::bind(self.address)?;
        socket.set_nonblocking(true)?;
        self.socket = Some(TcpListener::from_std(socket)?);
        log::info!(
            "Restored TCP listener on port {} after foreground",
            self.address.port()
        );
        Ok(())
    }

    pub(crate) async fn accept_with<T>(
        &mut self,
        accept: impl AsyncFn(&TcpListener) -> T,
    ) -> io::Result<T> {
        loop {
            let socket = self.socket.as_ref().expect("accept loop owns its listener");
            tokio::select! {
                biased;
                changed = self.foreground.changed() => {
                    changed.map_err(io::Error::other)?;
                    self.restore()?;
                }
                connection = accept(socket) => return Ok(connection),
            }
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
#[path = "../../../tests/plain-libs/unit/protocols/ios_listener.rs"]
mod tests;
