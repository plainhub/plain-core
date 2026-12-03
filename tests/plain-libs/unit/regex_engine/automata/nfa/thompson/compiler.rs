use super::COMPILERS_CREATED;

#[test]
fn executors_reuse_the_forward_and_reverse_automata() {
    COMPILERS_CREATED.set(0);
    let re = crate::regex::compile(r"([a-z]+)[0-9]+").unwrap();
    assert!(re.is_match("测试 abc123"));
    assert!(!re.is_match("测试 123"));
    assert_eq!(COMPILERS_CREATED.get(), 2);
}
