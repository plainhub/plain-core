//! Register the HTTP hostname with Bonjour as an IPv4-only unique alias.
//! The daemon probes for conflicts and supplies RFC 6762 negative answers.
//! Discovery PTR/SRV/TXT records remain with the shared responder.

use super::{DNSServiceProcessResult, DNSServiceRefSockFD, DnsRef, ServiceRef};
use crate::infrastructure::protocols::mdns::host_responder::MdnsIface;
use block2::RcBlock;
use objc2::{class, msg_send, runtime::AnyObject};
use objc2_foundation::NSString;
use plain_libs::protocols::mdns::packet_codec::{DNS_CLASS_IN, TTL_SECONDS, TYPE_A};
use std::ffi::{CString, c_char, c_void};
use std::net::Ipv4Addr;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::ptr;
use std::sync::{Mutex, Once};
use std::thread::JoinHandle;

const UNIQUE: u32 = 0x20;

type RegisterReply = unsafe extern "C" fn(DnsRef, DnsRef, u32, i32, *mut c_void);

unsafe extern "C" {
    fn DNSServiceCreateConnection(connection: *mut DnsRef) -> i32;
    fn DNSServiceRegisterRecord(
        connection: DnsRef,
        record: *mut DnsRef,
        flags: u32,
        interface_index: u32,
        name: *const c_char,
        rrtype: u16,
        rrclass: u16,
        rdlen: u16,
        rdata: *const c_void,
        ttl: u32,
        callback: RegisterReply,
        context: *mut c_void,
    ) -> i32;
}

#[derive(Clone, PartialEq)]
struct Alias {
    name: CString,
    addresses: Vec<(u32, Ipv4Addr)>,
}

struct Worker {
    alias: Alias,
    stop: UnixStream,
    task: JoinHandle<()>,
}

static WORKER: Mutex<Option<Worker>> = Mutex::new(None);

#[cfg(target_os = "ios")]
#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    static UIApplicationWillEnterForegroundNotification: &'static NSString;
}

fn foreground_notification() -> &'static NSString {
    #[cfg(target_os = "ios")]
    unsafe {
        UIApplicationWillEnterForegroundNotification
    }
    #[cfg(target_os = "macos")]
    objc2_foundation::ns_string!("PlainAppTestWillEnterForeground")
}

fn observe_foreground() {
    static OBSERVER: Once = Once::new();
    OBSERVER.call_once(|| {
        objc2::rc::autoreleasepool(|_| unsafe {
            let center: *mut AnyObject = msg_send![class!(NSNotificationCenter), defaultCenter];
            let callback = RcBlock::new(|_: *mut AnyObject| {
                // A suspended app can retain its client thread after Bonjour loses the record.
                // Reconnect away from the UIKit thread; closing the old connection joins it.
                if let Err(error) = std::thread::Builder::new()
                    .name("plain-bonjour-resume".into())
                    .spawn(|| {
                        let mut current = WORKER.lock().unwrap();
                        if let Some(alias) = current.as_ref().map(|worker| worker.alias.clone()) {
                            replace_worker(&mut current, Some(alias));
                        }
                    })
                {
                    log::warn!("Could not refresh Bonjour HTTP hostname: {error}");
                }
            });
            // NotificationCenter retains the observer for the life of the process.
            let _: *mut AnyObject = msg_send![
                center,
                addObserverForName: foreground_notification(),
                object: ptr::null::<AnyObject>(),
                queue: ptr::null::<AnyObject>(),
                usingBlock: &*callback,
            ];
        });
    });
}

pub(crate) fn update_host_alias(hostname: &str, interfaces: &[MdnsIface]) {
    let mut addresses: Vec<_> = interfaces
        .iter()
        .filter_map(|interface| {
            let name = CString::new(interface.name.as_str()).ok()?;
            let index = unsafe { libc::if_nametoindex(name.as_ptr()) };
            (index != 0).then_some((index, interface.ip))
        })
        .collect();
    addresses.sort_unstable();
    addresses.dedup();

    let desired = if hostname.is_empty() || addresses.is_empty() {
        None
    } else {
        CString::new(format!("{}.", hostname.trim_end_matches('.')))
            .ok()
            .map(|name| Alias { name, addresses })
    };
    if desired.is_some() {
        observe_foreground();
    }
    let mut current = WORKER.lock().unwrap();
    if current
        .as_ref()
        .is_some_and(|worker| !worker.task.is_finished() && Some(&worker.alias) == desired.as_ref())
    {
        return;
    }
    replace_worker(&mut current, desired);
}

fn replace_worker(current: &mut Option<Worker>, desired: Option<Alias>) {
    if let Some(worker) = current.take() {
        drop(worker.stop);
        let _ = worker.task.join();
    }
    let Some(alias) = desired else { return };
    let name = alias.name.clone();
    let addresses = alias.addresses.clone();
    let (stop, stopped) = match UnixStream::pair() {
        Ok(pair) => pair,
        Err(error) => {
            log::warn!("Could not open Bonjour shutdown signal: {error}");
            return;
        }
    };
    match std::thread::Builder::new()
        .name("plain-bonjour-host".into())
        .spawn(move || {
            if let Err(error) = register_host(&name, &addresses, stopped) {
                log::warn!("Bonjour HTTP hostname registration ended: {error}");
            }
        }) {
        Ok(task) => *current = Some(Worker { alias, stop, task }),
        Err(error) => log::warn!("Could not start Bonjour HTTP hostname registration: {error}"),
    }
}

fn register_host(
    name: &std::ffi::CStr,
    addresses: &[(u32, Ipv4Addr)],
    stop: UnixStream,
) -> Result<(), i32> {
    let mut reference = ServiceRef(ptr::null_mut());
    let result = unsafe { DNSServiceCreateConnection(&mut reference.0) };
    if result != 0 {
        return Err(result);
    }
    for &(interface_index, ip) in addresses {
        let mut record = ptr::null_mut();
        let address = ip.octets();
        let result = unsafe {
            DNSServiceRegisterRecord(
                reference.0,
                &mut record,
                UNIQUE,
                interface_index,
                name.as_ptr(),
                TYPE_A,
                DNS_CLASS_IN,
                address.len() as u16,
                address.as_ptr().cast(),
                TTL_SECONDS,
                registered,
                ptr::null_mut(),
            )
        };
        if result != 0 {
            return Err(result);
        }
    }
    let fd = unsafe { DNSServiceRefSockFD(reference.0) };
    if fd < 0 {
        return Err(fd);
    }
    let mut fds = [
        libc::pollfd {
            fd: stop.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
        libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    loop {
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, -1) };
        if ready < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error.raw_os_error().unwrap_or(ready));
        }
        if fds[0].revents != 0 {
            // Deallocation withdraws all interface-specific records.
            return Ok(());
        }
        if fds[1].revents & libc::POLLIN == 0 {
            return Err(libc::EPIPE);
        }
        let result = unsafe { DNSServiceProcessResult(reference.0) };
        if result != 0 {
            return Err(result);
        }
    }
}

unsafe extern "C" fn registered(_: DnsRef, _: DnsRef, _: u32, error: i32, _: *mut c_void) {
    if error != 0 {
        log::warn!("Bonjour could not claim HTTP hostname: {error}");
    }
}

#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/platform/discovery/apple_host_alias.rs"]
mod tests;
