use super::*;

#[test]
fn command_lines_split_as_shlex() {
    let words = split_command(r#"prog  --a "x y" --b 'q "r"' c\ d "e\"f\g""#).unwrap();
    assert_eq!(
        words,
        ["prog", "--a", "x y", "--b", "q \"r\"", "c d", "e\"f\\g"]
    );
    assert_eq!(split_command(r#"--weights """#).unwrap(), ["--weights", ""]);
    assert!(split_command("\"open").is_err());
}

#[test]
fn identifiers() {
    let id = unique_id();
    assert_eq!(id.len(), 36);
    assert_eq!(&id[14..15], "1");
    assert_ne!(unique_id(), id);
    assert_eq!(now_text().len(), 26);
}
