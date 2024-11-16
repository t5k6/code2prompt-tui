use code2prompt_core::domain::config::Code2PromptConfigBuilder;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builder_defaults_zero_max_file_size() {
        // derive_builder leaves numerics at 0; build() maps 0 to the
        // 1 MiB default instead of failing.
        let config = Code2PromptConfigBuilder::default()
            .max_file_size(0u64)
            .build()
            .expect("zero max_file_size falls back to the default");
        assert_eq!(config.max_file_size, 1_048_576);
    }

    #[test]
    fn test_builder_accepts_valid_max_file_size() {
        let result = Code2PromptConfigBuilder::default()
            .max_file_size(1024u64)
            .build();
        assert!(result.is_ok());
    }
}
