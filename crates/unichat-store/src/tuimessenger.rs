//! Reads the profiles of TuiMessenger's `tuimessenger.yaml`, to copy them into
//! UniChat's own file. The source is only read.
//!
//! ```yaml
//! profiles:
//!   Work:
//!     networks: [telegram]
//!     chats: ['!room:server']
//! ```

use std::{collections::HashSet, fs, io, path::Path};

use unichat_core::{ConversationId, Network, Profile};
use yaml_rust2::parser::{Event, Parser};

/// Deeper than any profile needs; past it the file is refused.
const DEPTH: usize = 32;

/// What the file holds, in UniChat's terms.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub profiles: Vec<Profile>,
    /// What UniChat could not take over, for the owner to read.
    pub left_out: Vec<String>,
}

pub fn read_profiles(path: &Path) -> io::Result<Imported> {
    let file = parse(&fs::read_to_string(path)?)?;
    let mut imported = Imported::default();
    let mut seen = HashSet::new();
    let profiles = file.get("profiles").map(Node::entries).unwrap_or_default();
    for (name, settings) in profiles {
        let name = name.text().map(str::trim).unwrap_or_default();
        // UniChat's file keeps one line for each.
        if name.is_empty() || name.chars().any(char::is_control) {
            imported
                .left_out
                .push("A profile without a usable name".into());
            continue;
        }
        // As TuiMessenger does: "all" is its own, and the first of two wins.
        if name == "all" || !seen.insert(name) {
            imported
                .left_out
                .push(format!("{name}: TuiMessenger ignores it too"));
            continue;
        }
        let profile = profile(name, settings, &mut imported.left_out);
        // With nothing in it, UniChat's profile would show every chat.
        if profile.networks.is_empty() && profile.conversations.is_empty() {
            imported
                .left_out
                .push(format!("{name}: it has no chats UniChat can show"));
        } else {
            imported.profiles.push(profile);
        }
    }
    Ok(imported)
}

fn profile(name: &str, settings: &Node, left_out: &mut Vec<String>) -> Profile {
    let mut profile = Profile {
        name: name.into(),
        ..Profile::default()
    };
    let list = |key: &str| {
        let items = settings.get(key).map(Node::items).unwrap_or_default();
        items.iter().filter_map(Node::text)
    };
    for network in list("networks") {
        let network = match network {
            "whatsapp" => Network::WhatsApp,
            "telegram" => Network::Telegram,
            other => {
                left_out.push(format!("{name}: the {other:?} network"));
                continue;
            }
        };
        if !profile.networks.contains(&network) {
            profile.networks.push(network);
        }
    }
    // Room IDs start with `!`; TuiMessenger ignores anything else too.
    for id in list("chats").filter(|id| id.starts_with('!') && !id.chars().any(char::is_control)) {
        let id = ConversationId::new(id);
        if !profile.conversations.contains(&id) {
            profile.conversations.push(id);
        }
    }
    let mutes = settings.get("mute_others").and_then(Node::text);
    if mutes.is_some_and(|on| ["true", "yes", "on"].contains(&on.to_lowercase().as_str())) {
        left_out.push(format!("{name}: muting the chats outside it"));
    }
    profile
}

/// The file as written: every entry of a map, repeated or not, and every
/// scalar as its text. Aliases are not followed, so nothing can grow.
enum Node {
    Text(String),
    List(Vec<Node>),
    Map(Vec<(Node, Node)>),
    Alias,
}

impl Node {
    fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    fn items(&self) -> &[Node] {
        match self {
            Self::List(items) => items,
            _ => &[],
        }
    }

    fn entries(&self) -> &[(Node, Node)] {
        match self {
            Self::Map(entries) => entries,
            _ => &[],
        }
    }

    fn get(&self, key: &str) -> Option<&Node> {
        let mut entries = self.entries().iter();
        entries
            .find(|(name, _)| name.text() == Some(key))
            .map(|(_, value)| value)
    }
}

/// The first document, built without recursion.
fn parse(text: &str) -> io::Result<Node> {
    let invalid = |reason: String| io::Error::new(io::ErrorKind::InvalidData, reason);
    let mut parser = Parser::new_from_str(text);
    // Each open list or map, with what it holds so far.
    let mut open: Vec<(bool, Vec<Node>)> = Vec::new();
    loop {
        let (event, _) = parser
            .next_token()
            .map_err(|error| invalid(error.to_string()))?;
        let node = match event {
            Event::Scalar(text, ..) => Node::Text(text),
            Event::Alias(_) => Node::Alias,
            Event::SequenceStart(..) | Event::MappingStart(..) => {
                if open.len() == DEPTH {
                    return Err(invalid("it is nested too deeply".into()));
                }
                open.push((matches!(event, Event::MappingStart(..)), Vec::new()));
                continue;
            }
            Event::SequenceEnd => match open.pop() {
                Some((_, items)) => Node::List(items),
                None => return Err(invalid("a list ends before it starts".into())),
            },
            Event::MappingEnd => match open.pop() {
                Some((_, items)) => {
                    let mut items = items.into_iter();
                    let mut entries = Vec::new();
                    while let (Some(key), Some(value)) = (items.next(), items.next()) {
                        entries.push((key, value));
                    }
                    Node::Map(entries)
                }
                None => return Err(invalid("a map ends before it starts".into())),
            },
            Event::StreamEnd => return Ok(Node::Map(Vec::new())),
            _ => continue,
        };
        match open.last_mut() {
            Some((_, items)) => items.push(node),
            None => return Ok(node),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = "\
# synthetic
theme: tuimessenger
profiles:
  Work:
    networks: [telegram, slack, telegram]
    chats:
      - '!wa:synthetic.test'   # a comment
      - not-a-room
    mute_others: true
  Chat only:
    chats: ['!one:synthetic.test']
  Elsewhere:
    networks: [signal]
";

    fn read(name: &str, text: &str) -> (io::Result<Imported>, Vec<u8>) {
        let path =
            std::env::temp_dir().join(format!("unichat-import-{}-{name}", std::process::id()));
        fs::write(&path, text).unwrap();
        let imported = read_profiles(&path);
        let after = fs::read(&path).unwrap();
        fs::remove_file(path).unwrap();
        (imported, after)
    }

    #[test]
    fn profiles_are_read_and_the_source_stays_as_it_was() {
        let (imported, after) = read("fixture", FIXTURE);
        let imported = imported.unwrap();
        assert_eq!(after, FIXTURE.as_bytes());
        let room = |id: &str| ConversationId::new(id);
        assert_eq!(
            imported.profiles,
            [
                Profile {
                    name: "Work".into(),
                    networks: vec![Network::Telegram],
                    conversations: vec![room("!wa:synthetic.test")],
                },
                Profile {
                    name: "Chat only".into(),
                    networks: vec![],
                    conversations: vec![room("!one:synthetic.test")],
                },
            ]
        );
        assert_eq!(
            imported.left_out,
            [
                "Work: the \"slack\" network",
                "Work: muting the chats outside it",
                "Elsewhere: the \"signal\" network",
                "Elsewhere: it has no chats UniChat can show",
            ]
        );
    }

    #[test]
    fn one_odd_profile_does_not_lose_the_others() {
        let text = "\
profiles:
  2024:
    networks: [telegram]
  true:
    networks: [whatsapp]
  2024:
    networks: [whatsapp]
  \"two\\nlines\":
    networks: [telegram]
  Odd chat:
    chats: [\"!a\\nb\", '!ok:synthetic.test']
    mute_others: yes
  Alias: &a
    chats: *a
";
        let imported = read("odd", text).0.unwrap();
        let names: Vec<&str> = imported.profiles.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["2024", "true", "Odd chat"]);
        assert_eq!(imported.profiles[0].networks, [Network::Telegram]);
        assert_eq!(imported.profiles[2].conversations.len(), 1);
        assert_eq!(imported.left_out.len(), 4, "{:?}", imported.left_out);
    }

    #[test]
    fn a_file_built_to_exhaust_the_reader_is_refused() {
        for text in ["- ".repeat(100_000), "[".repeat(100_000)] {
            assert!(read("deep", &text).0.is_err());
        }
    }

    #[test]
    fn a_file_without_profiles_gives_none_and_a_broken_one_an_error() {
        for text in ["", "theme: x\n", "profiles: 3\n"] {
            assert_eq!(read("none", text).0.unwrap(), Imported::default());
        }
        assert!(read("broken", "profiles: [\n").0.is_err());
    }
}
