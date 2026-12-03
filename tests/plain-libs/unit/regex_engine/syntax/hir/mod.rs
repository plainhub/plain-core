use super::*;

#[test]
fn flat_alternation_keeps_its_input_buffer() {
    let branches = vec![
        Hir::literal("alpha".as_bytes()),
        Hir::literal("beta".as_bytes()),
    ];
    let ptr = branches.as_ptr();
    let hir = Hir::alternation(branches);
    let HirKind::Alternation(branches) = hir.kind() else {
        panic!()
    };
    assert_eq!(branches.as_ptr(), ptr);
}

#[test]
fn concatenation_flattens_and_preserves_unmerged_literal_storage() {
    let bytes = Box::<[u8]>::from(&b"prefix"[..]);
    let ptr = bytes.as_ptr();
    let nested = Hir::concat(vec![
        Hir::look(Look::Start),
        Hir::literal(bytes),
        Hir::look(Look::End),
    ]);
    let hir = Hir::concat(vec![
        Hir::empty(),
        nested,
        Hir::literal(&b"ab"[..]),
        Hir::empty(),
        Hir::literal(&b"cd"[..]),
    ]);
    let HirKind::Concat(parts) = hir.kind() else {
        panic!()
    };
    assert_eq!(parts.len(), 4);
    assert_eq!(parts[0], Hir::look(Look::Start));
    assert_eq!(parts[2], Hir::look(Look::End));
    assert_eq!(parts[3], Hir::literal(&b"abcd"[..]));
    let HirKind::Literal(Literal(bytes)) = parts[1].kind() else {
        panic!()
    };
    assert_eq!(bytes.as_ptr(), ptr);
}

#[test]
fn dropping_deep_capture_trees_does_not_recurse() {
    let mut hir = Hir::literal(&b"x"[..]);
    for index in 1..=10000 {
        hir = Hir::capture(Capture {
            index,
            name: None,
            sub: Box::new(hir),
        });
    }
    drop(hir);
}
