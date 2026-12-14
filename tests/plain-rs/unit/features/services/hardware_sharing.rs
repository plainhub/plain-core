use super::*;

fn ready(now: Instant) -> Sessions {
    let mut sessions = Sessions::new(HardwareKind::Speaker);
    assert_eq!(sessions.set_enabled(true), None);
    assert_eq!(
        sessions
            .start("first".into(), "paired".into(), now)
            .unwrap()
            .status,
        Status::Ready
    );
    sessions
}

#[test]
fn access_setting_is_off_by_default_and_disabling_revokes_playback() {
    let now = Instant::now();
    let mut sessions = Sessions::new(HardwareKind::Speaker);
    assert_eq!(
        sessions.start("first".into(), "paired".into(), now),
        Err(Error::PermissionDisabled)
    );
    let mut sessions = ready(now);
    sessions.claim("first", "paired", now).unwrap();
    assert_eq!(
        sessions.set_enabled(false).unwrap().status,
        Status::Closed(CloseReason::Revoked)
    );
    assert_eq!(sessions.snapshot(None), None);
    assert_eq!(
        sessions.claim("first", "paired", now),
        Err(Error::Unavailable)
    );
    assert_eq!(
        sessions.start("second".into(), "paired".into(), now),
        Err(Error::PermissionDisabled)
    );
}

#[test]
fn only_the_same_authenticated_peer_can_claim_a_grant_once() {
    let now = Instant::now();
    let mut sessions = ready(now);
    assert_eq!(
        sessions.start("second".into(), "other".into(), now),
        Err(Error::Busy)
    );
    assert_eq!(
        sessions.claim("first", "other", now),
        Err(Error::Unavailable)
    );
    assert_eq!(
        sessions.claim("first", "paired", now).unwrap().status,
        Status::Active
    );
    assert_eq!(
        sessions.claim("first", "paired", now),
        Err(Error::Unavailable)
    );
    assert_eq!(sessions.expire(now + CONNECT_TIMEOUT), None);
    assert_eq!(sessions.snapshot(Some("other")), None);
    assert_eq!(sessions.stop("first", Some("other")), None);
    assert_eq!(
        sessions.stop("first", None).unwrap().status,
        Status::Closed(CloseReason::Stopped)
    );
    assert_eq!(sessions.stop("first", None), None);
}

#[test]
fn expired_grants_cannot_open_media() {
    let now = Instant::now();
    let mut sessions = ready(now);
    assert_eq!(
        sessions.claim("first", "paired", now + CONNECT_TIMEOUT),
        Err(Error::Unavailable)
    );
    assert_eq!(
        sessions.expire(now + CONNECT_TIMEOUT).unwrap().status,
        Status::Closed(CloseReason::Timeout)
    );
}

#[test]
fn stale_disconnect_cannot_close_a_new_session() {
    let now = Instant::now();
    let mut sessions = ready(now);
    sessions.claim("first", "paired", now).unwrap();
    assert_eq!(
        sessions.disconnected("first", "paired").unwrap().status,
        Status::Closed(CloseReason::Disconnected)
    );
    sessions
        .start("second".into(), "paired".into(), now)
        .unwrap();
    sessions.claim("second", "paired", now).unwrap();
    assert_eq!(sessions.disconnected("first", "paired"), None);
    assert_eq!(sessions.revoke("other"), None);
    assert_eq!(
        sessions.revoke("paired").unwrap().status,
        Status::Closed(CloseReason::Revoked)
    );
    assert_eq!(sessions.snapshot(None), None);
}
