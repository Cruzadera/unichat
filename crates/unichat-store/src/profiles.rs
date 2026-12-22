//! The profiles, in a file of UniChat's own:
//!
//! ```text
//! active=Work
//! [Work]
//! network=whatsapp
//! conversation=!room:server
//! ```

use std::{fs, io, path::Path};

use unichat_core::{ConversationId, Network, Profile, Profiles};

/// Reads the profiles. A missing file is no profiles. A file that cannot be
/// understood is an error, so that it is never saved over.
pub fn load_profiles(path: &Path) -> io::Result<Profiles> {
    match fs::read_to_string(path) {
        Ok(text) => parse(&text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Profiles::default()),
        Err(error) => Err(error),
    }
}

/// Replaces the file as a whole: a cut write is never read.
pub fn save_profiles(path: &Path, profiles: &Profiles) -> io::Result<()> {
    let text = format(profiles);
    // What would not read back the same is not written.
    if parse(&text).ok().as_ref() != Some(profiles) {
        return Err(invalid("a name or a conversation cannot be saved"));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = path.with_extension("partial");
    fs::write(&partial, text)?;
    fs::rename(partial, path)
}

fn format(profiles: &Profiles) -> String {
    let mut text = String::new();
    if let Some(active) = &profiles.active {
        text.push_str(&format!("active={active}\n"));
    }
    for profile in &profiles.list {
        text.push_str(&format!("[{}]\n", profile.name));
        for network in &profile.networks {
            let network = match network {
                Network::WhatsApp => "whatsapp",
                Network::Telegram => "telegram",
                Network::Unknown => "unknown",
            };
            text.push_str(&format!("network={network}\n"));
        }
        for id in &profile.conversations {
            text.push_str(&format!("conversation={id}\n"));
        }
    }
    text
}

fn parse(text: &str) -> io::Result<Profiles> {
    let mut profiles = Profiles::default();
    for line in text.lines().filter(|line| !line.is_empty()) {
        if let Some(name) = line.strip_prefix('[') {
            let name = name
                .strip_suffix(']')
                .filter(|name| !name.trim().is_empty())
                .ok_or_else(|| invalid("a profile needs a name"))?;
            if profiles.list.iter().any(|profile| profile.name == name) {
                return Err(invalid("two profiles have the same name"));
            }
            profiles.list.push(Profile {
                name: name.into(),
                ..Profile::default()
            });
            continue;
        }
        let entry = line.split_once('=');
        match (entry, profiles.list.last_mut()) {
            (Some(("active", name)), None) => profiles.active = Some(name.into()),
            (Some(("network", network)), Some(profile)) => {
                profile.networks.push(match network {
                    "whatsapp" => Network::WhatsApp,
                    "telegram" => Network::Telegram,
                    _ => return Err(invalid("an unknown network")),
                });
            }
            (Some(("conversation", id)), Some(profile)) => {
                profile.conversations.push(ConversationId::new(id));
            }
            _ => return Err(invalid("an unexpected line")),
        }
    }
    Ok(profiles)
}

fn invalid(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file in an empty directory of its own.
    fn file(name: &str) -> std::path::PathBuf {
        let directory =
            std::env::temp_dir().join(format!("unichat-profiles-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        directory.join("profiles.conf")
    }

    fn remove(path: &Path) {
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    fn work() -> Profiles {
        Profiles {
            list: vec![
                Profile {
                    name: "Work".into(),
                    networks: vec![Network::WhatsApp, Network::Telegram],
                    conversations: vec![ConversationId::new("!a=b:synthetic.test")],
                },
                Profile {
                    name: "Home".into(),
                    ..Profile::default()
                },
            ],
            active: Some("Work".into()),
        }
    }

    #[test]
    fn saved_profiles_are_read_back() {
        let path = file("round-trip");
        assert_eq!(load_profiles(&path).unwrap(), Profiles::default());
        save_profiles(&path, &work()).unwrap();
        assert_eq!(load_profiles(&path).unwrap(), work());
        remove(&path);
    }

    #[test]
    fn a_damaged_file_is_an_error() {
        let path = file("damaged");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        for text in [
            "network=telegram\n",
            "[Work\n",
            "[ ]\n",
            "[Work]\n[Work]\n",
            "[Work]\nnetwork=signal\n",
            "[Work]\nactive=Work\n",
            "[Work]\nsomething\n",
        ] {
            fs::write(&path, text).unwrap();
            let error = load_profiles(&path).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{text:?}");
        }
        remove(&path);
    }

    #[test]
    fn what_would_not_read_back_leaves_the_file_as_it_was() {
        let path = file("unsaveable");
        save_profiles(&path, &work()).unwrap();
        let mut broken = work();
        broken.list[1].name = "Two\nlines".into();
        assert!(save_profiles(&path, &broken).is_err());
        assert_eq!(load_profiles(&path).unwrap(), work());
        remove(&path);
    }
}
