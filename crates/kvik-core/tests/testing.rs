//! The test helpers give each call its own folder, and remove the folders of ended test processes.
#![cfg(feature = "testing")]

#[test]
fn the_sweep_removes_the_folders_of_ended_processes_and_keeps_its_own() {
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let ended = std::env::temp_dir().join(format!("kvik-tests-{}", child.id()));
    child.wait().unwrap();
    std::fs::create_dir_all(ended.join("left")).unwrap();

    let own = kvik_core::testing::folder("sweep");
    kvik_core::testing::remove_folders_of_ended_processes();

    assert!(!ended.exists());
    assert!(own.exists());
}

#[test]
fn a_repeated_name_gives_a_new_empty_folder_and_keeps_the_first() {
    let first = kvik_core::testing::folder("repeated");
    std::fs::write(first.join("mark"), "first").unwrap();

    let second = kvik_core::testing::folder("repeated");

    assert_ne!(first, second);
    assert_eq!(std::fs::read_to_string(first.join("mark")).unwrap(), "first");
    assert!(second.read_dir().unwrap().next().is_none());
}
