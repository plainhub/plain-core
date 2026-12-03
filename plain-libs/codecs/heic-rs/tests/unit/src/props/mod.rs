use super::*;
use crate::{Error, boxes::BoxHeader, meta::iprp::Association};

thread_local! {
    pub(crate) static BYTE_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn gather_one<'a>(boxtype: [u8; 4], payload: &'a [u8]) -> Result<ItemProps<'a>> {
    let properties = Properties {
        boxes: vec![BoxHeader {
            boxtype,
            payload,
            uuid: None,
            offset: 0,
        }],
        assoc: vec![(
            1,
            vec![Association {
                index: 1,
                essential: false,
            }],
        )],
    };
    gather(&properties, 1)
}

#[test]
fn channel_count_is_checked_without_reading_each_unused_depth() {
    BYTE_READS.set(0);
    gather_one(*b"pixi", &[0, 0, 0, 0, 0]).unwrap();
    let header_reads = BYTE_READS.get();
    BYTE_READS.set(0);
    gather_one(*b"pixi", &[0, 0, 0, 0, 4, 12, 12, 12, 12]).unwrap();
    assert_eq!(BYTE_READS.get(), header_reads);
}

#[test]
fn unused_properties_still_reject_malformed_payloads() {
    assert!(matches!(
        gather_one(*b"pixi", &[0, 0, 0, 0, 2, 8]),
        Err(Error::Malformed(_))
    ));
    assert!(matches!(
        gather_one(*b"pasp", &[0; 7]),
        Err(Error::Truncated("pasp vSpacing"))
    ));
    assert!(matches!(
        gather_one(*b"colr", b"zzzz"),
        Err(Error::Malformed(_))
    ));
    assert!(matches!(
        gather_one(*b"colr", b"nclc"),
        Err(Error::Unsupported(_))
    ));
    for profile in [b"rICC", b"prof"] {
        assert!(gather_one(*b"colr", profile).unwrap().nclx.is_none());
    }
}
