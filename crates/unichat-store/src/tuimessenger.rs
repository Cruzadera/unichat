//! Reads the profiles of TuiMessenger's `tuimessenger.yaml`, to copy them into
//! UniChat's own file. The source is only read.
//!
//! ```yaml
//! profiles:
//!   Work:
//!     networks: [telegram]
//!     chats: ['!room:server']
//! ```

use std::{fs, io, path::Path};

use unichat_core::{ConversationId, Network, Profile};
use yaml_rust2::{Yaml, YamlLoader};

/// What the file holds, in UniChat's terms.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub profiles: Vec<Profile>,
    /// What UniChat could not take over, for the owner to read.
    pub left_out: Vec<String>,
}

pub fn read_profiles(path: &Path) -> io::Result<Imported> {
    let text = fs::read_to_string(path)?;
    let documents = YamlLoader::load_from_str(&text)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let mut imported = Imported::default();
    let Some(profiles) = documents
        .first()
        .and_then(|file| file["profiles"].as_hash())
    else {
        return Ok(imported);
    };
    for (name, settings) in profiles {
        let Some(name) = name.as_str().map(str::trim).filter(|name| !name.is_empty()) else {
            continue;
        };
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

fn profile(name: &str, settings: &Yaml, left_out: &mut Vec<String>) -> Profile {
    let mut profile = Profile {
        name: name.into(),
        ..Profile::default()
    };
    let list = |key: &str| {
        let items = settings[key].as_vec().into_iter().flatten();
        items.filter_map(Yaml::as_str)
    };
    for network in list("networks") {
        let network = match network {
            "whatsapp" => Network::WhatsApp,
            "telegram" => Network::Telegram,
            other => {
                left_out.push(format!("{name}: the {other} network"));
                continue;
            }
        };
        if !profile.networks.contains(&network) {
            profile.networks.push(network);
        }
    }
    // Room IDs start with `!`; TuiMessenger ignores anything else too.
    for id in list("chats").filter(|id| id.starts_with('!')) {
        let id = ConversationId::new(id);
        if !profile.conversations.contains(&id) {
            profile.conversations.push(id);
        }
    }
    if settings["mute_others"].as_bool() == Some(true) {
        left_out.push(format!("{name}: muting the chats outside it"));
    }
    profile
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
                "Work: the slack network",
                "Work: muting the chats outside it",
                "Elsewhere: the signal network",
                "Elsewhere: it has no chats UniChat can show",
            ]
        );
    }

    #[test]
    fn a_file_without_profiles_gives_none_and_a_broken_one_an_error() {
        for text in ["", "theme: x\n", "profiles: 3\n"] {
            assert_eq!(read("none", text).0.unwrap(), Imported::default());
        }
        assert!(read("broken", "profiles: [\n").0.is_err());
    }
}
