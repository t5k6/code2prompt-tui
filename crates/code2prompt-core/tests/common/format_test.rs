use code2prompt_core::common::format::{TokenFormatStyle, display_tokens};

#[test]
fn test_format_tokens_compact() {
    assert_eq!(
        display_tokens(999, TokenFormatStyle::Compact).to_string(),
        "999"
    );
    assert_eq!(
        display_tokens(1_000, TokenFormatStyle::Compact).to_string(),
        "1.0k"
    );
    assert_eq!(
        display_tokens(1_499, TokenFormatStyle::Compact).to_string(),
        "1.5k"
    );
    assert_eq!(
        display_tokens(1_500, TokenFormatStyle::Compact).to_string(),
        "1.5k"
    );
    assert_eq!(
        display_tokens(9_999, TokenFormatStyle::Compact).to_string(),
        "10.0k"
    );
    assert_eq!(
        display_tokens(10_000, TokenFormatStyle::Compact).to_string(),
        "10k"
    );
    assert_eq!(
        display_tokens(123_456, TokenFormatStyle::Compact).to_string(),
        "123k"
    );
}

#[test]
fn test_format_tokens_map() {
    assert_eq!(
        display_tokens(999, TokenFormatStyle::Map).to_string(),
        "999"
    );
    assert_eq!(
        display_tokens(1_000, TokenFormatStyle::Map).to_string(),
        "1K"
    );
    assert_eq!(
        display_tokens(1_499, TokenFormatStyle::Map).to_string(),
        "1K"
    );
    assert_eq!(
        display_tokens(1_500, TokenFormatStyle::Map).to_string(),
        "2K"
    );
    assert_eq!(
        display_tokens(999_999, TokenFormatStyle::Map).to_string(),
        "1000K"
    );
    assert_eq!(
        display_tokens(1_000_000, TokenFormatStyle::Map).to_string(),
        "1M"
    );
    assert_eq!(
        display_tokens(2_499_999, TokenFormatStyle::Map).to_string(),
        "2M"
    );
    assert_eq!(
        display_tokens(2_500_000, TokenFormatStyle::Map).to_string(),
        "3M"
    );
}
