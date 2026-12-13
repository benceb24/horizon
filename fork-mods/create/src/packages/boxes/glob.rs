//! Create's address wildcards (`net.createmod.catnip.data.Glob.toRegexPattern`), matched
//! directly instead of through a regex: `*` any run, `?` one character, `[abc]`, `[a-z]` and
//! `[!a]` sets, `{a,b}` alternatives, `\` escapes. A pattern Glob refuses (an unclosed set or
//! group, a nested group, a trailing `\`) becomes Create's fallback pattern `""`, which matches
//! only the empty string. `{!a,b}` (a negative lookaround in Glob's regex) is not ported: it
//! matches nothing.

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Lit(char),
    Any,
    Star,
    /// A set: negated, its single characters and ranges.
    Set(bool, Vec<(char, char)>),
    /// A group of alternatives, each a sequence.
    Group(Vec<Vec<Tok>>),
}

/// Parsed pattern; None when Glob would throw.
fn parse(glob: &str) -> Option<Vec<Tok>> {
    let chars: Vec<char> = glob.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    // Inside a group: the alternatives so far and the current one.
    let mut group: Option<(Vec<Vec<Tok>>, Vec<Tok>)> = None;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        let tok = match c {
            '*' => Tok::Star,
            '?' => Tok::Any,
            ',' => {
                if let Some((alts, cur)) = group.as_mut() {
                    alts.push(std::mem::take(cur));
                    continue;
                }
                Tok::Lit(',')
            }
            '[' => {
                let next = chars.get(i).copied();
                if next == Some(']') || (next == Some('!') && chars.get(i + 1) == Some(&']')) {
                    return None;
                }
                let mut negated = false;
                let mut items: Vec<(char, char)> = Vec::new();
                if next == Some('^') {
                    items.push(('^', '^'));
                    i += 1;
                } else {
                    if next == Some('!') {
                        negated = true;
                        i += 1;
                    }
                    if chars.get(i) == Some(&'-') {
                        items.push(('-', '-'));
                        i += 1;
                    }
                }
                let mut closed = false;
                while i < chars.len() {
                    let c = chars[i];
                    i += 1;
                    match c {
                        ']' => {
                            closed = true;
                            break;
                        }
                        '\\' => {
                            let e = *chars.get(i)?;
                            i += 1;
                            items.push((e, e));
                        }
                        '-' => {
                            let start = items.last()?.1;
                            let end = *chars.get(i)?;
                            i += 1;
                            if end == ']' {
                                return None;
                            }
                            if end < start {
                                return None;
                            }
                            let last = items.last_mut()?;
                            *last = (start, end);
                        }
                        c => items.push((c, c)),
                    }
                }
                if !closed {
                    return None;
                }
                Tok::Set(negated, items)
            }
            '\\' => {
                let e = *chars.get(i)?;
                i += 1;
                Tok::Lit(e)
            }
            '{' => {
                if group.is_some() {
                    return None;
                }
                if chars.get(i) == Some(&'!') {
                    // A negative lookaround: not ported, the pattern matches nothing.
                    return Some(vec![Tok::Set(false, Vec::new())]);
                }
                group = Some((Vec::new(), Vec::new()));
                continue;
            }
            '}' => match group.take() {
                Some((mut alts, cur)) => {
                    alts.push(cur);
                    Tok::Group(alts)
                }
                None => Tok::Lit('}'),
            },
            c => Tok::Lit(c),
        };
        match group.as_mut() {
            Some((_, cur)) => cur.push(tok),
            None => out.push(tok),
        }
    }
    if group.is_some() {
        return None;
    }
    Some(out)
}

fn matches_at(toks: &[Tok], s: &[char]) -> bool {
    let Some((first, rest)) = toks.split_first() else {
        return s.is_empty();
    };
    match first {
        Tok::Lit(c) => s.first() == Some(c) && matches_at(rest, &s[1..]),
        Tok::Any => !s.is_empty() && matches_at(rest, &s[1..]),
        Tok::Set(negated, items) => {
            let Some(c) = s.first() else { return false };
            let inside = items.iter().any(|(a, b)| a <= c && c <= b);
            inside != *negated && matches_at(rest, &s[1..])
        }
        Tok::Star => (0..=s.len()).any(|n| matches_at(rest, &s[n..])),
        Tok::Group(alts) => alts.iter().any(|alt| {
            let mut seq = alt.clone();
            seq.extend_from_slice(rest);
            matches_at(&seq, s)
        }),
    }
}

/// `text.matches(Glob.toRegexPattern(glob, ""))`.
pub fn matches(text: &str, glob: &str) -> bool {
    let s: Vec<char> = text.chars().collect();
    match parse(glob) {
        Some(toks) => matches_at(&toks, &s),
        None => s.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn wildcards_match_like_globs() {
        assert!(matches("Warehouse", "Ware*"));
        assert!(matches("Warehouse", "W?rehouse"));
        assert!(!matches("Warehouse", "Ware"));
        assert!(matches("Peter", "{Peter,Albert}"));
        assert!(matches("b1", "[a-c][0-9]"));
        assert!(!matches("d1", "[a-c][0-9]"));
        assert!(matches("x", "[!a]"));
        assert!(matches("a.b", "a.b"));
        assert!(!matches("axb", "a.b"));
        // Glob refuses an unclosed set: the fallback "" only matches nothing.
        assert!(!matches("a", "[a"));
    }
}
