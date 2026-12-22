use std::time::{Duration, Instant};

use super::*;

/// The spans written compactly: the styles of each, its text, and its link.
fn parsed(html: &str) -> Vec<String> {
    spans(html)
        .iter()
        .map(|span| {
            let style = span.style;
            let mut shown = String::new();
            for (on, flag) in [
                (style.bold, 'b'),
                (style.italic, 'i'),
                (style.strikethrough, 's'),
                (style.code, 'c'),
            ] {
                if on {
                    shown.push(flag);
                }
            }
            shown.push(':');
            shown.push_str(&span.text);
            if let Some(link) = &span.link {
                shown.push_str(&format!(" <{link}>"));
            }
            shown
        })
        .collect()
}

fn text(html: &str) -> String {
    spans(html).iter().map(|span| span.text.as_str()).collect()
}

#[test]
fn styles_the_supported_inline_tags() {
    assert_eq!(
        parsed("a <b>b <i>bi</i></b> <strong>s</strong> <em>e</em>"),
        [":a ", "b:b ", "bi:bi ", "b:s ", "i:e"]
    );
    assert_eq!(
        parsed("<del>d</del> <s>s</s> <strike>k</strike> <code>c</code>"),
        ["s:d s k ", "c:c"]
    );
}

#[test]
fn blocks_become_lines() {
    assert_eq!(
        text("<p>One</p>\n<p>Two<br/>Three</p>"),
        "One\n\nTwo\nThree"
    );
    assert_eq!(text("<div>a</div><div>b</div>"), "a\nb");
    assert_eq!(parsed("<h2>Title</h2>body"), ["b:Title\n\n", ":body"]);
    assert_eq!(
        text("Said:<blockquote>one<br>two</blockquote>done"),
        "Said:\n> one\n> two\ndone"
    );
    assert_eq!(
        text("<ul>\n <li>a</li>\n <li>b</li>\n</ul><ol><li>c</li><li>d</li></ol>"),
        "• a\n• b\n1. c\n2. d"
    );
}

#[test]
fn preformatted_text_keeps_its_spacing() {
    assert_eq!(
        parsed("<pre><code class=\"language-rust\">\nfn a() {\n    b();\n}\n</code></pre>"),
        ["c:fn a() {\n    b();\n}"]
    );
}

#[test]
fn other_tags_disappear_and_replies_are_dropped() {
    assert_eq!(
        text(
            "<mx-reply><blockquote>quoted <a href=\"https://a.test\">x</a></blockquote></mx-reply><span data-x=\"a>b\">Yes</span><!-- <b> --> <img src=x>ok"
        ),
        "Yes ok"
    );
}

#[test]
fn decodes_entities_and_leaves_broken_ones() {
    assert_eq!(
        text("&lt;b&gt; &amp; &quot;&apos; &#233;&#x1F600;&nbsp;."),
        "<b> & \"' é\u{1F600}\u{a0}."
    );
    assert_eq!(
        text("& &amp &unknown; &#; &#x110000; &#99999999999; &#0; &#27;"),
        "& &amp &unknown; &#; \u{fffd} &#99999999999; \u{fffd} \u{fffd}"
    );
}

#[test]
fn links_keep_only_web_and_mail_addresses() {
    assert_eq!(
        parsed(
            "<a href=\"https://a.test/?q=1&amp;r=2\">web</a> <a href='mailto:sam@a.test'>mail</a> <a href=HTTP://A.test>caps</a>"
        ),
        [
            ":web <https://a.test/?q=1&r=2>",
            ": ",
            ":mail <mailto:sam@a.test>",
            ": ",
            ":caps <HTTP://A.test>",
        ]
    );
    for hostile in [
        "javascript:alert(1)",
        "JaVaScRiPt:alert(1)",
        "&#106;avascript:alert(1)",
        " data:text/html,x",
        "file:///etc/passwd",
        "https://a.test/\nb",
        "//a.test",
        "",
    ] {
        let html = format!("<a href=\"{hostile}\">x</a>");
        assert_eq!(parsed(&html), [":x"], "{hostile:?}");
    }
    let long = format!("<a href=\"https://a.test/{}\">x</a>", "a".repeat(3000));
    assert_eq!(parsed(&long), [":x"]);
}

#[test]
fn survives_malformed_input() {
    assert_eq!(parsed("<b>bold <i>both"), ["b:bold ", "bi:both"]);
    assert_eq!(text("</b></p></ul></blockquote></mx-reply>a</pre>"), "a");
    assert_eq!(text("1 < 2 > 0 <"), "1 < 2 > 0 <");
    assert_eq!(text("a <b title=\"x>y"), "a <b title=\"x>y");
    assert_eq!(text("a<!-- never closed"), "a");
    assert_eq!(text("<mx-reply>never closed"), "");
    assert_eq!(text("<é>€<ü/>"), "<é>€<ü/>");
    assert_eq!(spans("<p> </p><br>"), []);
}

#[test]
fn takes_deep_nesting_and_huge_input_quickly() {
    let inputs = [
        "<b><blockquote><ul><li>".repeat(50_000),
        "</p>x<br>".repeat(100_000),
        "<a ".repeat(400_000),
        "<a href=\"".repeat(100_000),
        "&#".repeat(500_000),
        format!("x{}{}", "<br>".repeat(100_000), "<p><br>".repeat(100_000)),
        "<!--".repeat(250_000),
        format!(
            "<a href=\"https://a.test/{}\">{}",
            "a".repeat(2000),
            "<b>x</b>y".repeat(100_000)
        ),
    ];
    let started = Instant::now();
    for input in &inputs {
        spans(input);
    }
    assert!(started.elapsed() < Duration::from_secs(5));
}
