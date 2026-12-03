//! The command line written back for a person to copy, as a shell takes it: a mistyped word
//! corrected, the rest as it was typed.

/// `tool` and the words after it, with `args[at]` replaced by `with`, and the `taken` words after
/// it left out, as a shell takes them, set in by two spaces.
pub fn line(tool: &str, args: &[String], at: usize, with: &str, taken: usize) -> String {
    let words: Vec<String> = args
        .iter()
        .enumerate()
        .filter(|(index, _)| !(at + 1..=at + taken).contains(index))
        .map(|(index, word)| if index == at { with } else { word })
        .map(shell)
        .collect();
    format!("  {tool} {}", words.join(" "))
}

/// A word as a shell takes it: in double quotes when it has a space or a quote.
pub fn shell(word: &str) -> String {
    match word.split_once('=') {
        Some((flag, value)) if value.contains([' ', '\'', '"']) => {
            format!("{flag}=\"{}\"", value.replace('"', "\\\""))
        }
        _ if word.contains([' ', '\'', '"']) => format!("\"{}\"", word.replace('"', "\\\"")),
        _ => word.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_string).collect()
    }

    #[test]
    fn the_line_is_given_back_with_one_word_changed() {
        assert_eq!(
            line("tool", &words("rnu . --format=agent"), 0, "run", 0),
            "  tool run . --format=agent"
        );
        assert_eq!(
            line(
                "tool",
                &words("run --format agent ."),
                1,
                "--format=agent",
                1
            ),
            "  tool run --format=agent ."
        );
    }

    #[test]
    fn a_word_with_a_space_or_a_quote_is_quoted() {
        assert_eq!(shell("plain"), "plain");
        assert_eq!(shell("my dir"), "\"my dir\"");
        assert_eq!(shell("--reason=it's so"), "--reason=\"it's so\"");
        assert_eq!(shell("say \"hi\""), "\"say \\\"hi\\\"\"");
    }
}
