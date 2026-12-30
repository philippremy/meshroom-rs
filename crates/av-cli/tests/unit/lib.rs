use super::*;

fn command() -> Command {
    Command::new("test")
        .arg(Arg::new("input").long("input").short('i'))
        .arg(Arg::new("offsets").long("offsets").num_args(1..))
        .arg(boolean("flag", true))
}

fn parsed(args: &[&str]) -> Result<ArgMatches, clap::Error> {
    matches(command(), args.iter().map(OsString::from).collect())
}

#[test]
fn meshroom_booleans() {
    for (text, value) in [("True", true), ("False", false), ("1", true), ("0", false)] {
        let matches = parsed(&["--flag", text]).unwrap();
        assert_eq!(matches.get_one::<bool>("flag"), Some(&value));
    }
}

#[test]
fn negative_numbers_in_lists() {
    let matches = parsed(&["--offsets", "-1e-05", "-2.5", "--flag", "0"]).unwrap();
    let offsets: Vec<&String> = matches.get_many("offsets").unwrap().collect();
    assert_eq!(offsets, ["-0.00001", "-2.5"]);
}

#[test]
fn abbreviations_and_empty_values() {
    let matches = parsed(&["--inp=", "--maxCoresAvail", "4"]).unwrap();
    assert_eq!(matches.get_one::<String>("input"), Some(&String::new()));
    assert_eq!(matches.get_one::<u32>("maxCoresAvailable"), Some(&4));
}

#[test]
fn repeating_an_option_is_an_error() {
    assert!(parsed(&["-i", "a", "-i", "b"]).is_err());
}
