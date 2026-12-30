use serde_json::json;

use super::*;

struct Values;

impl Scope for Values {
    fn value(&mut self, attribute: &str) -> Result<Value, Error> {
        Ok(match attribute {
            "method" => json!("VocabularyTree"),
            "a.b" => json!(2),
            "input" => json!("/x/.hidden/file.tar.sfm"),
            _ => return Err(Error::Value(format!("no {attribute}"))),
        })
    }
    fn enabled(&mut self, attribute: &str) -> Result<bool, Error> {
        Ok(attribute == "a")
    }
}

fn evaluate(text: &str) -> Value {
    Expr::parse(text).unwrap().evaluate(&mut Values).unwrap()
}

#[test]
fn python_rules() {
    assert_eq!(
        evaluate("'Tree' in method and not (a.b != 2.0)"),
        json!(true)
    );
    assert_eq!(
        evaluate("method not in ['Exhaustive', 'Sequential']"),
        json!(true)
    );
    assert_eq!(evaluate("'' or 'sfmData'"), json!("sfmData"));
    assert_eq!(
        evaluate("'x' if enabled(a) and a.b > 1 else none"),
        json!("x")
    );
    assert_eq!(evaluate("name(input)"), json!("file.tar.sfm"));
    assert_eq!(evaluate("extension(input)"), json!(".sfm"));
    assert_eq!(
        evaluate("withoutExtension(name(input)) + '.usda'"),
        json!("file.tar.usda")
    );
    assert_eq!(evaluate("extension('/a/.hidden')"), json!(""));
    assert!(Expr::parse("a b").is_err());
    assert!(Expr::parse("open('x')").is_err());
}
