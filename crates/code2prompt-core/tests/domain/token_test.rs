#[cfg(not(feature = "token_map"))]
use code2prompt_core::domain::token::{count_tokens, TokenizerChoice};

#[test]
#[cfg(not(feature = "token_map"))]
fn test_stub_token_count() {
    let choice = TokenizerChoice::default();
    assert_eq!(count_tokens("", choice).unwrap(), 0);
    assert_eq!(count_tokens("a", choice).unwrap(), 1);
    assert_eq!(count_tokens("abcde", choice).unwrap(), 2);
}
