use crate::{Result, SayukiError};
use std::collections::BTreeSet;

// 1-based frame lists such as `1,3,5-7`, as users write them for `[run] frames`,
// `--frames`, and isostat exports. The error text names `--frames` because that
// is where the syntax was first offered; other callers share it unchanged.
pub fn parse_frame_list(raw: &str) -> Result<Vec<usize>> {
    let mut frames = BTreeSet::new();
    for token in raw
        .split(|ch: char| ch == ',' || ch.is_whitespace())
        .filter(|item| !item.trim().is_empty())
    {
        let token = token.trim();
        if let Some((start, end)) = token.split_once('-') {
            if start.trim().is_empty() || end.trim().is_empty() || end.contains('-') {
                return Err(SayukiError::new(format!(
                    "--frames contains invalid range '{}'",
                    token
                )));
            }
            let start = parse_frame_index(start, token)?;
            let end = parse_frame_index(end, token)?;
            if end < start {
                return Err(SayukiError::new(format!(
                    "--frames range '{}' is reversed",
                    token
                )));
            }
            frames.extend(start..=end);
        } else {
            frames.insert(parse_frame_index(token, token)?);
        }
    }
    if frames.is_empty() {
        return Err(SayukiError::new("--frames must select at least one frame"));
    }
    Ok(frames.into_iter().collect())
}

fn parse_frame_index(raw: &str, context: &str) -> Result<usize> {
    let value = raw.trim().parse::<usize>().map_err(|_| {
        SayukiError::new(format!(
            "--frames contains invalid frame index '{}'",
            context
        ))
    })?;
    if value == 0 {
        return Err(SayukiError::new("--frames uses 1-based frame numbers"));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frame_lists_with_ranges_and_deduplication() {
        assert_eq!(
            parse_frame_list("1,5,9-12").unwrap(),
            vec![1, 5, 9, 10, 11, 12]
        );
        assert_eq!(parse_frame_list("4 2,3-4").unwrap(), vec![2, 3, 4]);
    }
}
