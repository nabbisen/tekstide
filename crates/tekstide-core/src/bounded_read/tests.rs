use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use super::*;

fn scratch_dir(label: &str) -> std::path::PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "bounded-read-{label}-{}-{sequence}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the scratch dir should be creatable");
    root
}

#[test]
fn a_file_of_exactly_the_bound_is_read_and_one_byte_more_is_not() {
    let dir = scratch_dir("boundary");
    let path = dir.join("state");

    fs::write(&path, "12345678").unwrap();
    assert_eq!(read_to_string_bounded(&path, 8).unwrap(), "12345678");

    fs::write(&path, "123456789").unwrap();
    let error = read_to_string_bounded(&path, 8).expect_err("over the bound");
    assert_eq!(error.to_string(), "file is larger than 8 bytes");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_file_is_still_reported_as_not_found() {
    let dir = scratch_dir("missing");
    let error = read_to_string_bounded(&dir.join("nothing"), 8).expect_err("no file");
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    let _ = fs::remove_dir_all(&dir);
}

/// Opening a FIFO with no writer blocks, so the type is checked before the
/// open. The read runs on its own thread so that a regression fails this test
/// instead of hanging the suite.
#[test]
fn a_fifo_is_refused_without_being_opened() {
    let dir = scratch_dir("fifo");
    let path = dir.join("state");
    let c_path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: `c_path` is a NUL-terminated string that outlives the call.
    let result = unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) };
    assert_eq!(result, 0, "mkfifo: {}", io::Error::last_os_error());

    let (sender, receiver) = mpsc::channel();
    let reading = path.clone();
    std::thread::spawn(move || {
        let _ = sender.send(read_to_string_bounded(&reading, 8));
    });

    let outcome = receiver
        .recv_timeout(Duration::from_secs(10))
        .expect("the read blocked on a FIFO");
    assert_eq!(
        outcome.expect_err("a FIFO").to_string(),
        "not a regular file"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// `/proc` files are regular files whose metadata says they are empty, which
/// makes one a file larger than its metadata said.
#[cfg(target_os = "linux")]
#[test]
fn a_file_larger_than_its_metadata_says_is_still_bounded() {
    let path = Path::new("/proc/self/status");
    assert_eq!(fs::metadata(path).unwrap().len(), 0);

    let error = read_to_string_bounded(path, 8).expect_err("over the bound");
    assert_eq!(error.to_string(), "file is larger than 8 bytes");
}
