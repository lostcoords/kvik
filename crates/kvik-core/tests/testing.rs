//! The test helpers give each call its own folder.
#![cfg(feature = "testing")]

#[test]
fn a_repeated_name_gives_a_new_empty_folder_and_keeps_the_first() {
    let first = kvik_core::testing::folder("repeated");
    std::fs::write(first.join("mark"), "first").unwrap();

    let second = kvik_core::testing::folder("repeated");

    assert_ne!(first, second);
    assert_eq!(std::fs::read_to_string(first.join("mark")).unwrap(), "first");
    assert!(second.read_dir().unwrap().next().is_none());
}
