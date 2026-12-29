use super::*;

const TASK: &str = "01a2b756-5613-7636-8968-716bcfddc544";
const APPROVAL: &str = "01a2b756-5615-76c6-a2b3-527fd961626a";

fn ids() -> (MimlysId, MimlysId) {
    (
        MimlysId::parse(TASK).unwrap(),
        MimlysId::parse(APPROVAL).unwrap(),
    )
}

#[test]
fn the_commands_are_as_ordered() {
    let (task, approval) = ids();
    let bare = CommandPrefix::new(Path::new("/home/u/.local/bin/mimlys"), None);
    assert_eq!(
        bare.approve(&task, &approval).text(),
        format!("/home/u/.local/bin/mimlys approve {TASK} --approval {APPROVAL}")
    );
    assert_eq!(
        bare.reject(&task, &approval).text(),
        format!("/home/u/.local/bin/mimlys reject {TASK} --approval {APPROVAL}")
    );
    let configured = CommandPrefix::new(
        Path::new("/usr/bin/mimlys"),
        Some("/home/u/.config/mimlys/config.toml"),
    );
    assert_eq!(
        configured.approve_plan(&task, 2).text(),
        format!(
            "/usr/bin/mimlys --config /home/u/.config/mimlys/config.toml approve {TASK} --plan 2"
        )
    );
    assert_eq!(
        configured.reject_plan(&task, 2).text(),
        format!(
            "/usr/bin/mimlys --config /home/u/.config/mimlys/config.toml reject {TASK} --plan 2"
        )
    );
    assert_eq!(
        configured.answer(&task).text(),
        format!(
            "/usr/bin/mimlys --config /home/u/.config/mimlys/config.toml answer {TASK} '<your answer>'"
        )
    );
    assert_eq!(
        bare.task_show(&task).text(),
        format!("/home/u/.local/bin/mimlys task show {TASK}")
    );
}

#[test]
fn a_path_with_a_space_or_a_shell_character_is_single_quoted() {
    let (task, approval) = ids();
    for (path, quoted) in [
        ("/home/my user/mimlys", "'/home/my user/mimlys'"),
        ("/home/u/m;rm -rf ~/mimlys", "'/home/u/m;rm -rf ~/mimlys'"),
        ("/home/u/$(id)/mimlys", "'/home/u/$(id)/mimlys'"),
        ("/home/u/`id`/mimlys", "'/home/u/`id`/mimlys'"),
        ("/home/u/it's/mimlys", "'/home/u/it'\\''s/mimlys'"),
        ("/home/u/a&b/mimlys", "'/home/u/a&b/mimlys'"),
        ("/home/u/a|b/mimlys", "'/home/u/a|b/mimlys'"),
        ("/home/u/a*b/mimlys", "'/home/u/a*b/mimlys'"),
        ("/home/u/mim~lys", "'/home/u/mim~lys'"),
        ("/home/u/a\"b/mimlys", "'/home/u/a\"b/mimlys'"),
        ("/home/u/a>b/mimlys", "'/home/u/a>b/mimlys'"),
        ("/home/u/a#b/mimlys", "'/home/u/a#b/mimlys'"),
        ("/home/u/a!b/mimlys", "'/home/u/a!b/mimlys'"),
        ("/usr/local/bin/mimlys", "/usr/local/bin/mimlys"),
        ("/opt/m-1.2_x+y@z/mimlys", "/opt/m-1.2_x+y@z/mimlys"),
    ] {
        let command = CommandPrefix::new(Path::new(path), None).approve(&task, &approval);
        assert!(
            command.text().starts_with(&format!("{quoted} approve ")),
            "{path:?} -> {}",
            command.text()
        );
    }
    let with_config = CommandPrefix::new(Path::new("/usr/bin/mimlys"), Some("/c d/m.toml"));
    assert!(
        with_config
            .task_show(&ids().0)
            .text()
            .starts_with("/usr/bin/mimlys --config '/c d/m.toml' task show ")
    );
}

#[test]
fn a_command_with_a_control_character_is_shown_but_not_offered_for_copying() {
    let (task, approval) = ids();
    let plain = CommandPrefix::new(Path::new("/usr/bin/mimlys"), None).approve(&task, &approval);
    assert!(plain.copy().is_some());
    for path in [
        "/home/u/a\nb/mimlys",
        "/home/u/a\rb/mimlys",
        "/home/u/a\u{1b}[2Jb/mimlys",
        "/home/u/a\tb",
    ] {
        let command = CommandPrefix::new(Path::new(path), None).approve(&task, &approval);
        assert_eq!(command.copy(), None, "{path:?}");
        assert!(command.text().contains("approve"), "still shown");
    }
    let config = CommandPrefix::new(Path::new("/usr/bin/mimlys"), Some("/c\nd.toml"))
        .approve(&task, &approval);
    assert_eq!(config.copy(), None);
}

#[test]
fn shell_word_of_nothing_is_an_empty_pair_of_quotes() {
    assert_eq!(shell_word(""), "''");
}
