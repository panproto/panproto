//! The cddl reference on the page's own examples and scope.

use panproto_reference::enumerate::cddl::{
    GENERICS, GROUPS, MAPS, READ, TRAILERS, TYPES, accepted_count, document_count, documents,
};
use panproto_reference::pages::cddl::{Class, Refusal, canonical_text, read};

fn refused(text: &str) -> Refusal {
    match read(text) {
        Ok(reading) => panic!("{text} reads as {reading:?}"),
        Err(refusal) => refusal,
    }
}

fn edge(kind: &str, target: &str, name: Option<&str>) -> (String, String, Option<String>) {
    (kind.to_owned(), target.to_owned(), name.map(str::to_owned))
}

#[test]
fn the_cddl_document_scope_has_its_closed_form_count() {
    assert_eq!(
        [
            TYPES.len(),
            MAPS.len(),
            GROUPS.len(),
            GENERICS.len(),
            TRAILERS.len()
        ],
        [9, 7, 6, 4, 4]
    );
    assert_eq!(READ, [6, 5, 4, 3, 3]);
    let all = documents();
    assert_eq!(all.len(), document_count());
    assert_eq!(document_count(), 6048);
    let read_count = all.iter().filter(|d| read(d).is_ok()).count();
    assert_eq!(read_count, accepted_count());
    assert_eq!(accepted_count(), 1080);
}

#[test]
fn a_document_reads_as_its_rules_vertices_edges_and_constraints() {
    let reading = read(
        "person = {name: tstr, ? age: 0..120, * tstr => any}\n\
         id = person\n\
         $$more //= (x: int)\n",
    )
    .unwrap_or_else(|r| panic!("{r:?}"));
    assert_eq!(reading.entries, ["person", "id", "$$more"]);
    let kinds: Vec<(&str, &str)> = reading
        .vertices
        .iter()
        .map(|(id, kind)| (id.as_str(), kind.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("$$more", "group"),
            ("$$more[0]", "entry"),
            ("$$more[0]/value", "int"),
            ("id", "choice"),
            ("person", "map"),
            ("person[0]", "entry"),
            ("person[0]/value", "tstr"),
            ("person[1]", "entry"),
            ("person[1]/value", "range"),
            ("person[1]/value/max", "value"),
            ("person[1]/value/min", "value"),
            ("person[2]", "entry"),
            ("person[2]/key", "tstr"),
            ("person[2]/value", "any"),
        ]
    );
    assert_eq!(reading.edges["id"], [edge("variant", "person", Some("0"))]);
    assert_eq!(
        reading.edges["person"],
        [
            edge("entry", "person[0]", Some("0")),
            edge("entry", "person[1]", Some("1")),
            edge("entry", "person[2]", Some("2")),
        ]
    );
    assert_eq!(
        reading.edges["person[2]"],
        [
            edge("key", "person[2]/key", None),
            edge("value", "person[2]/value", None)
        ]
    );
    let notes = |id: &str| -> Vec<(String, String)> {
        reading.constraints.get(id).cloned().unwrap_or_default()
    };
    assert_eq!(notes("person[0]"), [("key".into(), "name".into())]);
    assert_eq!(
        notes("person[1]"),
        [
            ("occurrence".into(), "?".into()),
            ("key".into(), "age".into())
        ]
    );
    assert_eq!(notes("person[1]/value"), [("range".into(), "..".into())]);
    assert_eq!(
        notes("person[1]/value/max"),
        [("value".into(), "120".into())]
    );
}

#[test]
fn every_breaking_form_is_refused_by_its_rule() {
    let base = [TYPES[0], MAPS[0], GROUPS[0], GENERICS[0], TRAILERS[0]];
    let cases: [(usize, &str, &str, Class); 10] = [
        (0, TYPES[6], "a", Class::Lexical("number")),
        (0, TYPES[7], "a", Class::ControlOperator),
        (0, TYPES[8], "a", Class::Lexical("tag")),
        (1, MAPS[5], "b", Class::Undefined),
        (1, MAPS[6], "b", Class::Lexical("cut")),
        (2, GROUPS[4], "c", Class::Extension),
        (2, GROUPS[5], "c", Class::Redefined),
        (3, GENERICS[3], "d", Class::Arity),
        (4, TRAILERS[3], "", Class::Lexical("space")),
        (0, "uint = int\n", "uint", Class::Prelude),
    ];
    for (part, form, rule, class) in cases {
        let mut parts = base;
        parts[part] = form;
        let text = parts.concat();
        assert_eq!(
            refused(&text),
            Refusal {
                rule: rule.to_owned(),
                class
            },
            "{text}"
        );
    }
}

#[test]
fn lexical_refusals_follow_the_abnf() {
    let cases: [(&str, Class); 16] = [
        ("a = 0X1\n", Class::NotRead("upper-case")),
        ("a = B64'AA'\n", Class::NotRead("upper-case")),
        ("a = #6.0x1(int)\n", Class::NotRead("tag-number-base")),
        ("a = [// int]\n", Class::NotRead("empty-group-choice")),
        ("a = 0x1.8\n", Class::Lexical("number")),
        ("a = [01* int]\n", Class::Lexical("number")),
        ("a = \"\\uD800\"\n", Class::Lexical("text")),
        ("a = \"\\u{110000}\"\n", Class::Lexical("text")),
        ("a = h'abc'\n", Class::Lexical("bytes")),
        ("a = b64'AB-/'\n", Class::Lexical("bytes")),
        ("a = int ;\u{7f}\n", Class::Lexical("space")),
        ("a = int\r", Class::Lexical("space")),
        ("a = #7.<int>(int)\n", Class::Lexical("tag")),
        ("a = #0(int)\n", Class::Lexical("tag")),
        ("a = b <int>\nb<t> = [t]\n", Class::Lexical("generic")),
        ("a = 1 ..\n", Class::Syntax),
    ];
    for (text, class) in cases {
        assert_eq!(refused(text).class, class, "{text:?}");
    }
    for text in [
        "a = \"\\u{1F073}\\uD83C\\uDC73\\u2318\"\n",
        "a = h'0a 0B ; c\n'\n",
        "a = b64'AQ=='\n",
        "a = 0x1.8p-1 / -0b101 / 1e3\n",
        "a = #6.<uint>(int) / #7.<uint> / #6(int) / #6.32(int)\n",
        "a = int\r\n\n",
    ] {
        assert!(read(text).is_ok(), "{text:?}: {:?}", read(text));
    }
}

#[test]
fn the_canonical_text_of_every_read_document_reads_as_it() {
    for text in documents() {
        let (Ok(reading), Some(canonical)) = (read(&text), canonical_text(&text)) else {
            continue;
        };
        assert_eq!(
            read(&canonical).as_ref(),
            Ok(&reading),
            "{text}\n{canonical}"
        );
        assert_eq!(
            canonical_text(&canonical).as_deref(),
            Some(canonical.as_str())
        );
    }
    assert_eq!(
        canonical_text("a = ((int / tstr)) .size (1..3)\nb = {(x: int)}\nc //= (y: a)\n")
            .as_deref(),
        Some("a = (int / tstr) .size (1 .. 3)\nb = {(x: int)}\nc = (y: a)\n")
    );
}
