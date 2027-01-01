//! Shared locations, as Matrix and the bridges write them. Only the position
//! and the map picture have fields of their own: the rest is read from the text.

use serde_json::{Value, json};
use unichat_core::{AttachmentId, Location, Position};

use crate::room::picture;

/// How the bridges start their line about a place, when they do not also say
/// what it is in a field of its own.
const BRIDGE_STARTS: [&str; 3] = ["Location: ", "Live location: ", "Live Location ("];

/// What mautrix-whatsapp ends a live location's text with.
const WHATSAPP_LIVE_NOTE: &str = "Live updates are only visible in the WhatsApp app.";

/// The place an `m.location` content shares, and the text to show with it: what
/// its sender wrote, and what the bridges put above it.
pub(crate) fn read(content: &Value) -> (Location, String) {
    let body = content["body"].as_str().unwrap_or_default();
    let extended = &content["org.matrix.msc3488.location"];
    let (above, author, own) = sections(content, body, extended["description"].as_str());
    let (first, rest) = own.split_once('\n').unwrap_or((&own, ""));
    let uri = content["geo_uri"]
        .as_str()
        .or_else(|| extended["uri"].as_str());
    let mut location = Location {
        position: uri.and_then(position),
        preview: picture(&content["info"], "thumbnail_url").map(AttachmentId::new),
        ..Location::default()
    };
    let mut caption = String::new();
    // mautrix-telegram describes a place by its name, or by what it is.
    if let Some(note) = extended["description"].as_str() {
        location.live = note.starts_with("Live Location");
        if !location.live && note != "Location" {
            location.name = note.trim().into();
            let address = first
                .strip_prefix(note)
                .and_then(|after| after.strip_prefix(": "))
                .and_then(|after| after.rsplit_once(" ("));
            if let Some((address, _coordinates)) = address {
                location.address = address.trim().into();
            }
        }
    } else if let Some(name) = first.strip_prefix("Location: ") {
        // mautrix-whatsapp: the name, then the address, then a link.
        if !has_coordinates(name) {
            location.name = name.trim().into();
        }
        let mut lines: Vec<&str> = rest.lines().collect();
        if lines.last().is_some_and(|line| line.starts_with("http")) {
            lines.pop();
        }
        location.address = lines.join(" ").trim().into();
    } else if first.starts_with("Live location: ") {
        location.live = true;
        // The link, what the sender wrote, and the bridge's note.
        let said = rest.split_once('\n').map_or("", |(_link, said)| said);
        let said = said.strip_suffix(WHATSAPP_LIVE_NOTE).unwrap_or(said);
        caption = said.trim().into();
    } else if first.starts_with("Live Location (") {
        location.live = true;
    } else if rest.is_empty() && !has_coordinates(first) {
        location.name = first.trim().into();
    }
    // As in a text, the headers and the author stay in sight.
    let caption = match author {
        Some(author) if caption.is_empty() => author.into(),
        Some(author) => format!("{author}: {caption}"),
        None => caption,
    };
    let text: Vec<&str> = [above.as_str(), caption.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    (location, text.join("\n"))
}

/// `body` as the headers above the bridge's line about the place, the author's
/// name taken from that line, and the text from that line on.
///
/// mautrix-telegram says above it that a message was forwarded, quoting it
/// then, or what it answers. Channels and shared history start it with their
/// author's name.
fn sections<'a>(
    content: &'a Value,
    body: &str,
    description: Option<&str>,
) -> (String, Option<&'a str>, String) {
    let profile = &content["com.beeper.per_message_profile"];
    let name = profile["displayname"]
        .as_str()
        .filter(|_| profile["has_fallback"] == true);
    let authored = |line: &str| -> Option<String> {
        let after = line.strip_prefix(name?)?.strip_prefix(": ")?;
        Some(after.into())
    };
    let unquoted = |line: &str| -> String {
        let after = line.strip_prefix('>');
        after
            .map_or(line, |l| l.strip_prefix(' ').unwrap_or(l))
            .into()
    };
    let starts = |line: &str| match description {
        Some(note) => line.starts_with(&format!("{note}: ")),
        None => BRIDGE_STARTS.iter().any(|start| line.starts_with(start)),
    };
    let lines: Vec<&str> = body.lines().collect();
    let at = lines.iter().position(|line| {
        let line = unquoted(line);
        starts(authored(&line).as_deref().unwrap_or(&line))
    });
    let (above, own) = lines.split_at(at.unwrap_or(0));
    let quoted = own.first().is_some_and(|line| line.starts_with('>'));
    let mut own: Vec<String> = own
        .iter()
        .map(|&line| if quoted { unquoted(line) } else { line.into() })
        .collect();
    let mut author = None;
    if let Some(first) = own.first_mut()
        && let Some(after) = authored(first)
    {
        *first = after;
        author = name;
    }
    let above: Vec<&str> = above
        .iter()
        .copied()
        .filter(|line| !line.is_empty())
        .collect();
    (above.join("\n"), author, own.join("\n"))
}

/// What to show for a pinned message whose text is a location's: the backend
/// only says its text, coordinates and all.
pub(crate) fn pinned_text(body: &str) -> Option<String> {
    // Only the first line is shown, so only coordinates there are to be hidden.
    // The bridges follow them with a link: to the map, or to the place's own.
    let first = body.lines().next()?;
    let own_link = BRIDGE_STARTS.iter().any(|start| first.starts_with(start))
        && body.lines().any(|line| line.starts_with("http"));
    let map_link = body
        .lines()
        .any(|line| line.starts_with("https://maps.google.com/?q="));
    let bridged = has_coordinates(first) && (own_link || map_link);
    bridged.then(|| read(&json!({"body": body})).0.label())
}

/// The point of a `geo:` URI (RFC 5870).
fn position(uri: &str) -> Option<Position> {
    let point = uri.strip_prefix("geo:")?.split(';').next()?;
    let mut numbers = point.split(',');
    let latitude = numbers.next()?.parse().ok()?;
    let longitude = numbers.next()?.parse().ok()?;
    Position::new(latitude, longitude)
}

/// Whether `text` is, or holds, coordinates as the bridges write them.
fn has_coordinates(text: &str) -> bool {
    ["geo:", "° N ", "° S ", "° N,", "° S,"]
        .iter()
        .any(|mark| text.contains(mark))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use unichat_core::{ChangeKind, Location, Message, Position};

    use crate::room::{Room, history};

    const OWNER: &str = "@owner:synthetic.test";
    const THUMB: &str = "mxc://synthetic.test/map";

    fn event(id: &str, content: Value) -> Value {
        json!({"type": "m.room.message", "event_id": id, "sender": "@a", "origin_server_ts": 1,
               "content": content})
    }

    /// The message `content` arrives as, and what the list says of it.
    fn received(content: Value) -> (Message, String) {
        let update = json!({"timeline": {"events": [event("$1", content)]}});
        let mut room = Room::default();
        let update = serde_json::from_value(update).unwrap();
        let mut messages = room.receive("!r", update, OWNER).messages;
        let preview = room.conversation("!r").unwrap().last_message.unwrap().text;
        (messages.remove(0), preview)
    }

    fn content(body: &str, geo: &str) -> Value {
        json!({"msgtype": "m.location", "body": body, "geo_uri": geo})
    }

    /// As mautrix-whatsapp writes a place.
    fn whatsapp(name: &str, address: &str) -> Value {
        let url = "https://maps.google.com/?q=40.416800,-3.703800";
        let mut content = content(
            &format!("Location: {name}\n{address}\n{url}"),
            "geo:40.416800,-3.703800",
        );
        content["format"] = "org.matrix.custom.html".into();
        content["formatted_body"] = format!("Location: <a href=\"{url}\">{name}</a>").into();
        content
    }

    /// As mautrix-telegram writes one.
    fn telegram(note: &str, place: &str) -> Value {
        let mut content = content(
            &format!("{note}: {place}\nhttps://maps.google.com/?q=40.416800,-3.703800"),
            "geo:40.416800,-3.703800",
        );
        content["org.matrix.msc3488.location"] =
            json!({"uri": "geo:40.416800,-3.703800", "description": note});
        content
    }

    const COORDINATES: &str = "40.4168° N, -3.7038° W";

    fn here() -> Option<Position> {
        Position::new(40.4168, -3.7038)
    }

    #[test]
    fn a_whatsapp_place_keeps_its_name_address_and_map_picture() {
        let mut content = whatsapp("Synthetic Café", "1 Example Street");
        content["info"] = json!({"thumbnail_url": THUMB});
        let (message, preview) = received(content);
        let location = message.location.unwrap();
        assert_eq!(location.position, here());
        assert_eq!(location.name, "Synthetic Café");
        assert_eq!(location.address, "1 Example Street");
        assert!(!location.live);
        assert_eq!(location.preview.unwrap().as_str(), THUMB);
        assert_eq!(message.body, "");
        assert!(message.spans.is_empty() && message.attachments.is_empty() && !message.is_text);
        assert_eq!(preview, "Location: Synthetic Café");
    }

    #[test]
    fn a_location_without_a_name_shows_no_coordinates_for_one() {
        for content in [
            whatsapp("40.4168° N 3.7038° W", ""),
            telegram("Location", COORDINATES),
        ] {
            let (message, preview) = received(content);
            let location = message.location.unwrap();
            assert_eq!(location.position, here());
            assert_eq!(
                (location.name.as_str(), location.address.as_str()),
                ("", "")
            );
            assert_eq!(location.preview, None);
            assert_eq!(message.body, "");
            assert_eq!(preview, "Location");
        }
    }

    #[test]
    fn a_telegram_venue_has_a_name_and_an_address() {
        let place = format!("1 Example Street ({COORDINATES})");
        let (message, preview) = received(telegram("Synthetic Café", &place));
        let location = message.location.unwrap();
        assert_eq!(location.name, "Synthetic Café");
        assert_eq!(location.address, "1 Example Street");
        assert_eq!(message.body, "");
        assert_eq!(preview, "Location: Synthetic Café");
    }

    #[test]
    fn live_locations_say_so_and_keep_only_what_their_sender_wrote() {
        let note = "Live updates are only visible in the WhatsApp app.";
        let url = "https://maps.google.com/?q=40.416800,-3.703800";
        let geo = "geo:40.416800,-3.703800";
        for (body, caption) in [
            (
                format!("Live location: 40.4168° N 3.7038° W\n{url}\n\n{note}"),
                "",
            ),
            (
                format!("Live location: 40.4168° N 3.7038° W\n{url}\nOn my way\nSee you\n\n{note}"),
                "On my way\nSee you",
            ),
        ] {
            let (message, preview) = received(content(&body, geo));
            let location = message.location.unwrap();
            assert!(location.live && location.name.is_empty() && location.address.is_empty());
            assert_eq!(message.body, caption);
            assert_eq!(preview, "Live location");
        }
        let telegram = telegram(
            "Live Location (see your Telegram client for live updates)",
            COORDINATES,
        );
        let (message, preview) = received(telegram);
        let location = message.location.unwrap();
        assert!(location.live && location.name.is_empty() && location.address.is_empty());
        assert_eq!(
            (message.body.as_str(), preview.as_str()),
            ("", "Live location")
        );
    }

    #[test]
    fn invalid_or_missing_data_is_still_a_readable_location() {
        let broken = [
            None,
            Some("40.4168,-3.7038"),
            Some("geo:"),
            Some("geo:40.4168"),
            Some("geo:north,west"),
            Some("geo:91,0"),
            Some("geo:0,181"),
            Some("geo:NaN,0"),
            Some("geo:inf,0"),
        ];
        for geo in broken {
            let mut content = whatsapp("Synthetic Café", "1 Example Street");
            content["geo_uri"] = geo.into();
            content["info"] = json!({"thumbnail_url": "https://elsewhere.synthetic.test/map"});
            let (message, preview) = received(content);
            let location = message.location.unwrap();
            assert_eq!(location.position, None, "{geo:?}");
            assert_eq!(location.name, "Synthetic Café");
            // Only the backend's own pictures are ever fetched.
            assert_eq!(location.preview, None);
            assert_eq!(preview, "Location: Synthetic Café");
        }
        for content in [
            json!({"msgtype": "m.location"}),
            content("geo:somewhere", "geo:somewhere"),
            content("40.4168° N, -3.7038° W", "nowhere"),
        ] {
            let (message, preview) = received(content);
            assert_eq!(message.location, Some(Location::default()));
            assert_eq!((message.body.as_str(), preview.as_str()), ("", "Location"));
        }
    }

    #[test]
    fn another_clients_location_is_read_from_what_it_says() {
        let (message, _) = received(content("Meet at the station", "geo:40.4168,-3.7038;u=35"));
        let location = message.location.unwrap();
        assert_eq!(location.position, here());
        assert_eq!(location.name, "Meet at the station");
    }

    #[test]
    fn an_edited_location_is_a_new_place_not_a_new_text() {
        let note = "Live Location (see your Telegram client for live updates)";
        let mut moved = telegram(note, "41.0000° N, 2.0000° E");
        moved["geo_uri"] = "geo:41.000000,2.000000".into();
        let edit = json!({"msgtype": "m.location", "body": "* moved", "m.new_content": moved,
            "m.relates_to": {"rel_type": "m.replace", "event_id": "$1"}});
        let (_, changes) = history("!r", vec![event("$2", edit.clone())], Vec::new(), OWNER);
        let ChangeKind::Edit {
            body,
            spans,
            location,
            ..
        } = &changes[0].kind
        else {
            panic!("an edit: {:?}", changes[0].kind);
        };
        assert!(body.is_empty() && spans.is_empty());
        let position = location.as_ref().unwrap().position;
        assert_eq!(position, Position::new(41.0, 2.0));

        let update = json!({"timeline": {"events": [
            event("$1", telegram(note, COORDINATES)),
            event("$2", edit),
        ]}});
        let mut room = Room::default();
        room.receive("!r", serde_json::from_value(update).unwrap(), OWNER);
        let preview = room.conversation("!r").unwrap().last_message.unwrap().text;
        assert_eq!(preview, "Live location");
    }

    #[test]
    fn a_pinned_location_shows_no_coordinates() {
        let venue = format!(
            "Synthetic Café: 1 Example Street ({COORDINATES})\n\
             https://maps.google.com/?q=40.416800,-3.703800"
        );
        for (body, shown) in [
            (
                whatsapp("Synthetic Café", "")["body"].clone(),
                "Location: Synthetic Café",
            ),
            (
                telegram("Location", COORDINATES)["body"].clone(),
                "Location",
            ),
            (venue.into(), "Location"),
            (
                "Location: the usual place".into(),
                "Location: the usual place",
            ),
        ] {
            let state = json!([{"type": "m.room.pinned_events", "state_key": "", "content": {
                "pinned": ["$1"],
                "com.tuimessenger.pinned": [{"event_id": "$1", "body": body}],
            }}]);
            let update = serde_json::from_value(json!({"state": {"events": state}})).unwrap();
            let mut room = Room::default();
            room.receive("!r", update, OWNER);
            let text = room.conversation("!r").unwrap().pinned[0].text.clone();
            assert_eq!(text.lines().next(), Some(shown));
        }
    }

    #[test]
    fn a_pinned_text_that_only_looks_like_a_location_is_left_alone() {
        for body in [
            "Location: Central Hall\nDoors 19:00\nhttps://tickets.synthetic.test/x",
            "Live location: ask Bob\nhttp://synthetic.test",
        ] {
            assert_eq!(super::pinned_text(body), None, "{body}");
        }
    }

    /// Channels and shared history put their author's name before the text.
    fn authored(mut content: Value) -> Value {
        let body = format!("News: {}", content["body"].as_str().unwrap());
        content["body"] = body.into();
        content["com.beeper.per_message_profile"] =
            json!({"displayname": "News", "has_fallback": true});
        content
    }

    #[test]
    fn an_authors_name_before_a_location_hides_nothing_of_it() {
        let place = format!("1 Example Street ({COORDINATES})");
        for content in [
            whatsapp("Synthetic Café", "1 Example Street"),
            telegram("Synthetic Café", &place),
        ] {
            let (message, preview) = received(authored(content));
            let location = message.location.unwrap();
            assert_eq!(location.name, "Synthetic Café");
            assert_eq!(location.address, "1 Example Street");
            // As in a text, the author stays in sight.
            assert_eq!(message.body, "News");
            assert_eq!(preview, "Location: Synthetic Café");
        }
        let body = "Live location: 40.4168° N 3.7038° W\n\
                    https://maps.google.com/?q=40.416800,-3.703800\nOn my way\n\n\
                    Live updates are only visible in the WhatsApp app.";
        let (message, _) = received(authored(content(body, "geo:40.416800,-3.703800")));
        assert!(message.location.unwrap().live);
        assert_eq!(message.body, "News: On my way");
    }

    #[test]
    fn a_bridges_headers_keep_the_place_and_stay_in_sight() {
        let forwarded = |body: &str| {
            let quoted = body.replace('\n', "\n> ");
            format!("Forwarded message from Bob\n\n> {quoted}")
        };
        let replying = |body: &str| format!("In reply to Bob\n\n{body}");
        let place = format!("1 Example Street ({COORDINATES})");
        let venue = telegram("Synthetic Café", &place);
        let text = venue["body"].as_str().unwrap().to_owned();
        let of_channel = format!("News: {text}");
        for (body, above) in [
            (forwarded(&text), "Forwarded message from Bob"),
            (replying(&text), "In reply to Bob"),
            (
                replying(&forwarded(&text)),
                "In reply to Bob\nForwarded message from Bob",
            ),
            (forwarded(&of_channel), "Forwarded message from Bob\nNews"),
            (replying(&of_channel), "In reply to Bob\nNews"),
        ] {
            let mut content = venue.clone();
            if body.contains("News: ") {
                content["com.beeper.per_message_profile"] =
                    json!({"displayname": "News", "has_fallback": true});
            }
            content["body"] = body.into();
            let (message, preview) = received(content);
            let location = message.location.unwrap();
            assert_eq!(location.name, "Synthetic Café");
            assert_eq!(location.address, "1 Example Street");
            assert_eq!(message.body, above);
            assert_eq!(preview, "Location: Synthetic Café");
        }
        for note in [
            "Location",
            "Live Location (see your Telegram client for live updates)",
        ] {
            let mut content = telegram(note, COORDINATES);
            content["body"] = forwarded(content["body"].as_str().unwrap()).into();
            let (message, _) = received(content);
            assert_eq!(message.body, "Forwarded message from Bob");
            assert_eq!(message.location.unwrap().name, "");
        }
    }

    #[test]
    fn a_pin_of_a_nameless_place_with_its_own_link_shows_no_coordinates() {
        let body = "Location: 40.4168° N 3.7038° W\n\nhttps://place.synthetic.test";
        assert_eq!(super::pinned_text(body).as_deref(), Some("Location"));
    }
}
