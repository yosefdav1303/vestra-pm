use super::math_answer;

#[test]
fn plain_arithmetic() {
    assert_eq!(math_answer("25*18"), Some("450".to_owned()));
    assert_eq!(math_answer("2+3*4"), Some("14".to_owned()));
    assert_eq!(math_answer("(2+3)*4"), Some("20".to_owned()));
    assert_eq!(math_answer("100/4"), Some("25".to_owned()));
}

#[test]
fn powers_and_remainders() {
    assert_eq!(math_answer("2^10"), Some("1024".to_owned()));
    assert_eq!(math_answer("10%3"), Some("1".to_owned()));
}

#[test]
fn commas_x_and_trailing_equals() {
    assert_eq!(math_answer("1,5*2"), Some("3".to_owned()));
    assert_eq!(math_answer("6x7"), Some("42".to_owned()));
    assert_eq!(math_answer("25*4="), Some("100".to_owned()));
}

#[test]
fn decimals_and_negatives() {
    assert_eq!(math_answer("0.1+0.2"), Some("0.3".to_owned()));
    assert_eq!(math_answer("-5+3"), Some("-2".to_owned()));
    assert_eq!(math_answer("10/-4"), Some("-2.5".to_owned()));
}

#[test]
fn words_are_not_math() {
    assert_eq!(math_answer("what is 2+2"), None);
    assert_eq!(math_answer("2+2 apples"), None);
    assert_eq!(math_answer(""), None);
    assert_eq!(math_answer("++++"), None);
    assert_eq!(math_answer("1/0"), None);
    assert_eq!(math_answer("(2+3"), None);
}
