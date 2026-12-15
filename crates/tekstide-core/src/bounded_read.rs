//! Reading a small state file whole, up to a bound (745 round 2).
//!
//! `fs::read_to_string` allocates whatever is on disk. Tekstide's state files
//! are written only by the same user, but an agent Tekstide started is that
//! user, and a start that cannot finish is the result.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

/// The whole of `path` as UTF-8, or an error if it is not a regular file or
/// holds more than `max_bytes`.
///
/// The type and size are checked **before** the file is opened: opening a FIFO
/// blocks until somebody writes to it. A symlink is followed, as
/// `fs::read_to_string` follows it. A missing file keeps
/// [`io::ErrorKind::NotFound`], which callers treat as "nothing saved yet".
///
/// The read itself stops one byte past the bound, for a file that is larger
/// than its metadata said.
pub(crate) fn read_to_string_bounded(path: &Path, max_bytes: u64) -> io::Result<String> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    if metadata.len() > max_bytes {
        return Err(too_large(max_bytes));
    }

    let mut content = String::new();
    File::open(path)?
        .take(max_bytes.saturating_add(1))
        .read_to_string(&mut content)?;
    if content.len() as u64 > max_bytes {
        return Err(too_large(max_bytes));
    }
    Ok(content)
}

fn too_large(max_bytes: u64) -> io::Error {
    io::Error::other(format!("file is larger than {max_bytes} bytes"))
}

#[cfg(test)]
mod tests;
