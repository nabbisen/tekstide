use super::*;

fn settings(command: &str) -> MimlysSettings {
    MimlysSettings {
        command: command.to_owned(),
        config: None,
    }
}

#[test]
fn an_absolute_path_is_taken_as_written_and_a_bare_name_is_looked_for_in_three_places() {
    assert_eq!(
        ProgramRequest::from_settings(&settings("/opt/x/mimlys")),
        ProgramRequest::Absolute(PathBuf::from("/opt/x/mimlys"))
    );
    let ProgramRequest::Lookup { command, searched } =
        ProgramRequest::from_settings(&settings("mimlys"))
    else {
        panic!("a bare name is a lookup");
    };
    assert_eq!(command, "mimlys");
    assert_eq!(
        searched,
        vec![
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/usr/bin")
        ],
        "and never `PATH`"
    );
}

#[test]
fn a_missing_file_and_a_file_that_is_not_executable_are_refused_with_the_path() {
    let directory =
        std::env::temp_dir().join(format!("tekstide-mimlys-program-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let plain = directory.join("plain");
    std::fs::write(&plain, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o644)).unwrap();
    let runnable_file = directory.join("runnable");
    std::fs::write(&runnable_file, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&runnable_file, std::fs::Permissions::from_mode(0o755)).unwrap();
    let link = directory.join("link");
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(&runnable_file, &link).unwrap();

    for refused in [&plain, &directory.join("missing"), &directory] {
        assert_eq!(
            resolve(&ProgramRequest::Absolute(refused.clone())),
            Err(ProgramError::NotRunnableAt {
                path: refused.clone()
            }),
            "{refused:?}"
        );
    }
    assert_eq!(
        resolve(&ProgramRequest::Absolute(runnable_file.clone())).unwrap(),
        runnable_file.canonicalize().unwrap()
    );
    assert_eq!(
        resolve(&ProgramRequest::Absolute(link)).unwrap(),
        runnable_file.canonicalize().unwrap(),
        "a link is followed: the program that runs is the one that was checked"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_bare_name_found_in_none_of_the_directories_names_them() {
    let request = ProgramRequest::from_settings(&settings("tekstide-no-such-mimlys-xyz"));
    let Err(ProgramError::NotFoundInDirectories { command, searched }) = resolve(&request) else {
        panic!("not found");
    };
    assert_eq!(command, "tekstide-no-such-mimlys-xyz");
    assert_eq!(searched.len(), 3);
}

#[test]
fn a_bare_name_is_found_in_a_reviewed_directory_only() {
    // `sh` is in /usr/bin or /bin; /usr/bin is reviewed.
    let request = ProgramRequest::Lookup {
        command: "sh".to_owned(),
        searched: vec![PathBuf::from("/nonexistent-dir"), PathBuf::from("/usr/bin")],
    };
    if Path::new("/usr/bin/sh").exists() {
        assert!(resolve(&request).is_ok());
    }
}

// Linux only: macOS's file systems refuse to create a name that is not valid UTF-8 (EILSEQ), so no
// such path can exist there; the check itself does not depend on the system.
#[cfg(target_os = "linux")]
#[test]
fn a_program_whose_resolved_path_is_not_utf8_is_refused_even_through_a_utf8_symlink() {
    use std::os::unix::ffi::OsStrExt;
    let directory =
        std::env::temp_dir().join(format!("tekstide-mimlys-utf8-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let target = directory.join(std::ffi::OsStr::from_bytes(b"prog\xff"));
    std::fs::write(&target, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
    let link = directory.join("mimlys-link");
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(&target, &link).unwrap();

    // The name given is plain UTF-8; the file it leads to is not.
    let Err(ProgramError::NotUtf8 { lossy }) = resolve(&ProgramRequest::Absolute(link.clone()))
    else {
        panic!("a program whose canonical path is not UTF-8 is refused");
    };
    assert!(lossy.contains("prog\u{fffd}"), "{lossy}");
    // A plain program is still resolved, and `utf8_path` hands back the very same text.
    let plain = directory.join("plain");
    std::fs::write(&plain, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o755)).unwrap();
    let resolved = resolve(&ProgramRequest::Absolute(plain)).unwrap();
    assert_eq!(utf8_path(&resolved).unwrap(), resolved.to_str().unwrap());
    // And a path that is not UTF-8 is named, not converted.
    let not = utf8_path(&target).unwrap_err();
    assert!(not.lossy.contains('\u{fffd}'));
    let _ = std::fs::remove_dir_all(&directory);
}
