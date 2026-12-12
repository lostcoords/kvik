//! The test helpers give each call its own folder, and remove the folders of ended test processes.
#![cfg(feature = "testing")]

#[test]
fn the_sweep_removes_the_folders_of_ended_processes_and_keeps_those_of_running_ones() {
    let mut ended = std::process::Command::new("true").spawn().unwrap();
    let ended_folder = std::env::temp_dir().join(format!("kvik-tests-{}", ended.id()));
    ended.wait().unwrap();
    std::fs::create_dir_all(ended_folder.join("left")).unwrap();
    let mut running = std::process::Command::new("sleep").arg("30").spawn().unwrap();
    let running_folder = std::env::temp_dir().join(format!("kvik-tests-{}", running.id()));
    std::fs::create_dir_all(&running_folder).unwrap();

    kvik_core::testing::remove_folders_of_ended_processes();

    assert!(!ended_folder.exists());
    assert!(running_folder.exists());
    running.kill().unwrap();
    running.wait().unwrap();
    std::fs::remove_dir_all(running_folder).unwrap();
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
