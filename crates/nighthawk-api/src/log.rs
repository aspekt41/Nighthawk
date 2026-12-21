//! The message log: the lines a player reads as things happen.

/// How many log lines to keep. A front-end shows as many as fit.
pub const LOG_LIMIT: usize = 100;

/// Adds `line` to `log`. The same line twice in a row becomes one line
/// with a count ("You wait. (×3)"), so picking up four pieces of scrap
/// doesn't push everything else off the screen.
pub fn push(log: &mut Vec<String>, line: String) {
    if let Some(last) = log.last_mut()
        && let Some(times) = repeats(last, &line)
    {
        *last = format!("{line} (×{})", times + 1);
        return;
    }
    log.push(line);
    if log.len() > LOG_LIMIT {
        log.remove(0);
    }
}

/// How many times `line` is already said by the log line `last`: 1 if
/// they're the same, `n` if `last` is `line` followed by " (×n)", and
/// `None` if `last` is something else.
fn repeats(last: &str, line: &str) -> Option<u32> {
    if last == line {
        return Some(1);
    }
    let count = last
        .strip_prefix(line)?
        .strip_prefix(" (×")?
        .strip_suffix(')')?;
    count.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeats_reads_its_own_counts() {
        assert_eq!(repeats("a", "a"), Some(1));
        assert_eq!(repeats("a (×4)", "a"), Some(4));
        assert_eq!(repeats("a (×x)", "a"), None);
        assert_eq!(repeats("b", "a"), None);
        assert_eq!(repeats("a (×4", "a"), None);
    }

    #[test]
    fn the_oldest_line_goes_when_the_log_is_full() {
        let mut log = Vec::new();
        for i in 0..=LOG_LIMIT {
            push(&mut log, format!("line {i}"));
        }
        assert_eq!(log.len(), LOG_LIMIT);
        assert_eq!(log[0], "line 1");
    }
}
