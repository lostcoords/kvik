//! A failure of `node:fs` throws the error of Node: the code, the text of libuv, the system call, and the paths in the
//! message, and the fields `errno`, `code`, `syscall`, `path`, and `dest`. The sync form throws it, and the promise form
//! rejects with it. A bad argument throws from the sync and the callback forms, and rejects from `node:fs/promises`.

use crate::common;

#[tokio::test(flavor = "local")]
async fn a_failure_gives_the_message_and_the_fields_of_node() {
    let (result, node) = common::run_script("failures").await;
    assert_eq!(result, node);
}

#[tokio::test(flavor = "local")]
async fn a_bad_argument_throws_from_the_sync_and_callback_forms_and_rejects_from_promises() {
    let (result, node) = common::run_script("arguments").await;
    assert_eq!(result, node);
}
