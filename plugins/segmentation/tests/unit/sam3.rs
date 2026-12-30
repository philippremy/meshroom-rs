use super::*;

#[test]
fn prompts_are_fit_to_the_model() {
    let (words, mask) = fit(vec![1, 5, 9]).unwrap();
    assert_eq!((words.len(), mask.len()), (WORDS, WORDS));
    assert_eq!(words[..4], [1, 5, 9, 9]);
    assert_eq!(mask[..4], [1, 1, 1, 0]);
    let (words, mask) = fit((0..50).collect()).unwrap();
    assert_eq!(words[WORDS - 2..], [30, 49]);
    assert_eq!(mask, [1; WORDS]);
    assert!(fit(Vec::new()).is_none());
}

/// Needs the model: set `SAM3_MODEL` to its folder. The numbers are those of Hugging Face's
/// Python library.
#[test]
#[ignore]
fn prompts_become_the_reference_words() {
    let folder = std::env::var_os("SAM3_MODEL").expect("SAM3_MODEL is not set");
    let tokenizer = tokenizers::from_file(Path::new(&folder).join(TOKENIZER)).unwrap();
    let cases = include_str!("../../src/sam3/words.txt").lines();
    for line in cases {
        let (text, expected) = line.split_once('\t').unwrap();
        let expected: Vec<i64> = expected.split(' ').map(|n| n.parse().unwrap()).collect();
        let (got, mask) = words(&tokenizer, text).unwrap();
        let count = mask.iter().sum::<i64>() as usize;
        assert_eq!(got[..count], expected, "{text}");
        assert!(got[count..].iter().all(|&n| n == 49407), "{text}");
    }
}
