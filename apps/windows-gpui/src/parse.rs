//! Parse `meshlinkd` output into state changes.
//!
//! The daemon prints human lines to stdout and tracing lines to stderr. The
//! pairing command also prints an ASCII QR code; that block is noise in the
//! activity view and is dropped.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Target,
    Pairing,
    PairClient,
    Edge,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Self::Target => "target",
            Self::Pairing => "pair",
            Self::PairClient => "pair-client",
            Self::Edge => "edge",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Link(String),
    Sas(String),
    Paired(Option<String>),
    PairFailed(String),
    PeerOnline(String),
    PeerOffline,
}

/// Remove terminal color codes, blank lines, and QR block art.
pub fn clean(line: &str) -> Option<String> {
    let stripped = strip_ansi(line);
    let trimmed = stripped.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed
        .chars()
        .any(|character| matches!(character, '█' | '▀' | '▄' | '░' | '▒' | '▓' | '▌' | '▐'))
    {
        return None;
    }
    Some(trimmed.chars().take(1000).collect())
}

pub fn classify(source: Source, line: &str) -> Option<Event> {
    match source {
        Source::Pairing | Source::PairClient => classify_pairing(source, line),
        Source::Target => classify_target(line),
        Source::Edge => None,
    }
}

fn classify_pairing(source: Source, line: &str) -> Option<Event> {
    if source == Source::Pairing {
        if let Some(rest) = line.split_once("link:").map(|(_, rest)| rest.trim()) {
            if rest.starts_with("meshlink://pair") {
                return Some(Event::Link(rest.to_owned()));
            }
        }
    }

    if let Some(rest) = line.split_once("SAS:").map(|(_, rest)| rest.trim()) {
        let digits: String = rest
            .chars()
            .take_while(|character| character.is_ascii_digit())
            .collect();
        if digits.len() == 6 {
            return Some(Event::Sas(digits));
        }
    }

    if let Some(rest) = line.strip_prefix("paired with ") {
        return Some(Event::Paired(parse_name(rest)));
    }

    if let Some(rest) = line.strip_prefix("pairing failed:") {
        return Some(Event::PairFailed(rest.trim().to_owned()));
    }

    if line.starts_with("Error:") || line.starts_with("target error:") {
        return Some(Event::PairFailed(line.to_owned()));
    }

    None
}

fn classify_target(line: &str) -> Option<Event> {
    if let Some(rest) = line.strip_prefix("authenticated ") {
        return Some(Event::PeerOnline(parse_peer_id(rest).unwrap_or_default()));
    }
    if line == "input channel cleared"
        || line.starts_with("session with ") && line.contains("ended")
    {
        return Some(Event::PeerOffline);
    }
    None
}

/// Parse `Name (device-id)` and return the name.
fn parse_name(value: &str) -> Option<String> {
    let (name, id) = value.rsplit_once(" (")?;
    if id.ends_with(')') {
        Some(name.trim().to_owned())
    } else {
        None
    }
}

/// Parse `Name (device-id)` and return the id.
fn parse_peer_id(value: &str) -> Option<String> {
    let (_, id) = value.rsplit_once(" (")?;
    Some(id.trim_end_matches(')').trim().to_owned())
}

fn strip_ansi(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut characters = input.chars().peekable();
    while let Some(character) = characters.next() {
        if character == '\u{1b}' && characters.peek() == Some(&'[') {
            characters.next();
            for next in characters.by_ref() {
                if ('@'..='~').contains(&next) {
                    break;
                }
            }
            continue;
        }
        if character != '\r' {
            output.push(character);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_qr_and_ansi() {
        assert_eq!(
            clean("\u{1b}[32m  waiting\u{1b}[0m"),
            Some("waiting".to_owned())
        );
        assert_eq!(clean("  ▄▄▄▄▄  "), None);
        assert_eq!(clean("   "), None);
    }

    #[test]
    fn reads_pairing_link() {
        assert_eq!(
            classify(
                Source::Pairing,
                "  link:        meshlink://pair?v=1&h=192.168.1.2&p=47802&tp=47800&d=abc"
            ),
            Some(Event::Link(
                "meshlink://pair?v=1&h=192.168.1.2&p=47802&tp=47800&d=abc".to_owned()
            ))
        );
        assert_eq!(classify(Source::PairClient, "meshlink://pair?v=1"), None,);
    }

    #[test]
    fn reads_sas() {
        assert_eq!(
            classify(
                Source::Pairing,
                "  SAS: 123456  (compare with the controller)"
            ),
            Some(Event::Sas("123456".to_owned()))
        );
        assert_eq!(
            classify(Source::PairClient, "SAS: 654321"),
            Some(Event::Sas("654321".to_owned()))
        );
    }

    #[test]
    fn reads_paired_names() {
        assert_eq!(
            classify(Source::Pairing, "paired with Studio Mac (ab12)"),
            Some(Event::Paired(Some("Studio Mac".to_owned())))
        );
        assert_eq!(
            classify(
                Source::PairClient,
                "paired with ab12; target stored in C:\\Users\\me\\AppData"
            ),
            Some(Event::Paired(None))
        );
    }

    #[test]
    fn reads_target_sessions() {
        assert_eq!(
            classify(Source::Target, "authenticated Studio Mac (ab12)"),
            Some(Event::PeerOnline("ab12".to_owned()))
        );
        assert_eq!(
            classify(
                Source::Target,
                "session with Studio Mac ended: connection closed"
            ),
            Some(Event::PeerOffline)
        );
        assert_eq!(
            classify(Source::Target, "input channel cleared"),
            Some(Event::PeerOffline)
        );
    }

    #[test]
    fn reads_failures() {
        assert_eq!(
            classify(Source::Pairing, "pairing failed: bad signature"),
            Some(Event::PairFailed("bad signature".to_owned()))
        );
        assert_eq!(
            classify(Source::PairClient, "Error: connect ws://10.0.0.2:47802"),
            Some(Event::PairFailed(
                "Error: connect ws://10.0.0.2:47802".to_owned()
            ))
        );
    }
}
