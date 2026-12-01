use super::*;
use crate::infrastructure::protocols::mdns::host_responder::candidate_interfaces;
use plain_libs::protocols::mdns::packet_codec::TYPE_AAAA;
use std::time::{Duration, Instant};

type QueryReply = unsafe extern "C" fn(
    DnsRef,
    u32,
    u32,
    i32,
    *const c_char,
    u16,
    u16,
    u16,
    *const c_void,
    u32,
    *mut c_void,
);

unsafe extern "C" {
    fn DNSServiceQueryRecord(
        reference: *mut DnsRef,
        flags: u32,
        interface: u32,
        name: *const c_char,
        rrtype: u16,
        rrclass: u16,
        callback: QueryReply,
        context: *mut c_void,
    ) -> i32;
}

unsafe extern "C" fn query_reply(
    _: DnsRef,
    _: u32,
    _: u32,
    error: i32,
    _: *const c_char,
    _: u16,
    _: u16,
    length: u16,
    record: *const c_void,
    _: u32,
    context: *mut c_void,
) {
    let out = unsafe { &mut *context.cast::<Option<(i32, Option<[u8; 4]>)>>() };
    let address = if error == 0 && length == 4 && !record.is_null() {
        Some(unsafe { *record.cast::<[u8; 4]>() })
    } else {
        None
    };
    *out = Some((error, address));
}

fn query(name: &std::ffi::CStr, interface: u32, kind: u16) -> (i32, Option<[u8; 4]>) {
    const RETURN_INTERMEDIATES: u32 = 0x1000;
    let mut out: Option<(i32, Option<[u8; 4]>)> = None;
    let mut query = ServiceRef(ptr::null_mut());
    assert_eq!(
        unsafe {
            DNSServiceQueryRecord(
                &mut query.0,
                RETURN_INTERMEDIATES,
                interface,
                name.as_ptr(),
                kind,
                DNS_CLASS_IN,
                query_reply,
                (&raw mut out).cast(),
            )
        },
        0
    );
    let deadline = Instant::now() + Duration::from_secs(4);
    while out.is_none() && Instant::now() < deadline {
        super::super::process_one(&query, 100).unwrap();
    }
    out.expect("Bonjour never replied")
}

#[test]
#[ignore = "requires a connected macOS LAN and the system Bonjour daemon"]
fn unique_ipv4_alias_answers_aaaa_with_explicit_no_such_record() {
    let interface = candidate_interfaces()
        .into_iter()
        .find(|iface| iface.name == "en0")
        .expect("en0 LAN interface");
    let ifname = CString::new(interface.name.as_str()).unwrap();
    let index = unsafe { libc::if_nametoindex(ifname.as_ptr()) };
    assert_ne!(index, 0);
    let host = plain_libs::utils::uuid::Uuid::new_v4().into_string();
    let name = CString::new(format!("plainapp-test-{host}.local.")).unwrap();
    struct Registration;
    impl Drop for Registration {
        fn drop(&mut self) {
            update_host_alias("", &[]);
        }
    }
    let cleaned_up = Registration;
    let address = interface.ip.octets();
    update_host_alias(name.to_str().unwrap(), &[interface]);
    assert_eq!(query(&name, index, TYPE_A), (0, Some(address)));
    assert_eq!(query(&name, index, TYPE_AAAA), (-65554, None));
    drop(cleaned_up);
}
