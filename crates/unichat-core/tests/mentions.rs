use unichat_core::{ContactId, Member, Mention, matching, mention_query, rebase_mentions};

fn member(id: &str, name: &str, phone: Option<&str>) -> Member {
    Member {
        id: ContactId::new(id),
        name: name.into(),
        phone: phone.map(Into::into),
    }
}

fn names(found: Vec<&Member>) -> Vec<&str> {
    found
        .into_iter()
        .map(|member| member.name.as_str())
        .collect()
}

fn mention(start: usize, end: usize) -> Mention {
    Mention {
        user: ContactId::new("@a"),
        range: start..end,
    }
}

#[test]
fn members_are_filtered_by_name_or_phone_number() {
    let members = [
        member("@a", "María Sample", Some("34600111222")),
        member("@b", "Sam Specimen", None),
        member("@c", "Ana Example", Some("34611999888")),
    ];
    let found = |query| names(matching(&members, query));
    assert_eq!(found(""), ["Ana Example", "María Sample", "Sam Specimen"]);
    assert_eq!(found("maria"), ["María Sample"]);
    assert_eq!(found("SPEC"), ["Sam Specimen"]);
    assert_eq!(found("sam"), ["Sam Specimen", "María Sample"]);
    assert_eq!(found("600 111"), ["María Sample"]);
    assert_eq!(found("+34611"), ["Ana Example"]);
    assert!(found("nobody").is_empty());
}

#[test]
fn only_an_at_that_starts_a_word_asks_for_a_member() {
    // (text before the cursor, where the `@` is and what follows it)
    for (text, expected) in [
        ("@", Some((0, ""))),
        ("hi @ma", Some((3, "ma"))),
        ("hi\n@Sam Spec", Some((3, "Sam Spec"))),
        ("(@x", Some((1, "x"))),
        ("¿@x", Some((2, "x"))),
        ("me@example", None),
        ("a.@x", None),
        ("@ then", None),
        ("@x\ny", None),
        ("nothing", None),
    ] {
        assert_eq!(mention_query(text), expected, "{text:?}");
    }
}

#[test]
fn mentions_follow_their_text_and_an_edit_of_it_drops_them() {
    let rebased = |before: &str, after: &str| {
        let mut mentions = vec![mention(3, 7)];
        rebase_mentions(&mut mentions, before, after);
        mentions.pop().map(|mention| mention.range)
    };
    let before = "hi @Ann bye";
    assert_eq!(rebased(before, "oh, hi @Ann bye"), Some(7..11));
    assert_eq!(rebased(before, "hi @Ann bye now"), Some(3..7));
    assert_eq!(rebased(before, "@Ann bye"), Some(0..4));
    // Deleted, shortened or changed inside.
    assert_eq!(rebased(before, "hi  bye"), None);
    assert_eq!(rebased(before, "hi @An bye"), None);
    assert_eq!(rebased(before, "hi @Anxn bye"), None);
    assert_eq!(rebased(before, ""), None);
}
