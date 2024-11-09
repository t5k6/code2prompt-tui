use std::fmt::Write;

/// Wraps code in a markdown block, optionally with language extension and line numbers.
pub fn wrap(code: &str, ext: &str, line_numbers: bool, no_block: bool) -> String {
    if no_block {
        return code.to_string();
    }

    // Estimate capacity more accurately
    let mut result = String::with_capacity(code.len() + code.lines().count() * 7 + 10);
    let _ = writeln!(result, "```{ext}"); // Writing to a String can't fail

    if line_numbers {
        for (i, line) in code.lines().enumerate() {
            let _ = write!(result, "{:4} | ", i + 1);
            let _ = result.write_str(line);
            let _ = result.write_char('\n');
        }
    } else {
        result.push_str(code);
    }

    if !result.ends_with('\n') {
        result.push('\n');
    }
    result.push_str("```");
    result
}
