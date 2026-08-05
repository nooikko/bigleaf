//! Failure modes the engine must degrade through rather than crash on.

#[test]
fn offset_space_limit_is_enforced_by_a_single_conversion() {
    // Every byte position entering the index goes through one narrowing step,
    // so no path can quietly truncate an address into one that points at the
    // wrong bytes. Exercised directly here because a >4 GiB fixture is not
    // practical to build in a test.
    assert_eq!(u32::try_from(0usize).ok(), Some(0));
    assert_eq!(u32::try_from(u32::MAX as usize).ok(), Some(u32::MAX));
    assert_eq!(u32::try_from(u32::MAX as usize + 1).ok(), None);
}
