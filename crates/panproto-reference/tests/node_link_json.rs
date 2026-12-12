//! The node-link-json reference on the examples and refusals the page
//! states, and the counts of its scopes.

use panproto_reference::enumerate::node_link_json::{
    FINITE_FLOATS, documents, documents_count, graphs, graphs_count, graphs_outside_the_schema,
    mutations, mutations_count, schema, values, values_count,
};
use panproto_reference::pages::node_link_json::{
    Expected, Refusal, Val, canonical_text, float_literal, read, string_literal, write,
};

fn refusal(text: &str) -> Refusal {
    match read(text.as_bytes(), &schema()) {
        Err(refusal) => refusal,
        Ok(graph) => panic!("{text} read as {graph:?}"),
    }
}

fn node(members: &str) -> String {
    format!(
        "{{\"nodes\":[{{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{{}}{members}}}],\"edges\":[]}}"
    )
}

#[test]
fn node_link_refusals_follow_the_order_the_page_states() {
    document_refusals();
    node_and_graph_refusals();
}

/// The refusals of the document object and its members.
fn document_refusals() {
    assert_eq!(refusal("{"), Refusal::Json);
    assert_eq!(
        refusal("{\"nodes\":[],\"edges\":[],\"nodes\":[]}"),
        Refusal::DuplicateMember("nodes".into())
    );
    // A repeated name is found where it repeats in the text, inside a
    // nested object before a later repeat outside it.
    assert_eq!(
        refusal("{\"nodes\":[{\"id\":0,\"id\":1}],\"edges\":[],\"edges\":[]}"),
        Refusal::DuplicateMember("id".into())
    );
    // A repeated name comes before a number out of range.
    assert_eq!(
        refusal("{\"nodes\":1e400,\"edges\":[],\"edges\":[]}"),
        Refusal::DuplicateMember("edges".into())
    );
    assert_eq!(refusal("{\"nodes\":1e400,\"edges\":[]}"), Refusal::Json);
    // The least unknown name comes before a missing member.
    assert_eq!(
        refusal("{\"z\":1,\"b\":2}"),
        Refusal::UnknownMember("$.b".into())
    );
    assert_eq!(
        refusal("{\"nodes\":[]}"),
        Refusal::MissingMember("$.edges".into())
    );
    // `edges` is checked before `nodes`.
    assert_eq!(
        refusal("{\"nodes\":{},\"edges\":{}}"),
        Refusal::Form("$.edges".into(), Expected::Array)
    );
}

/// The refusals of a node's members, of the node and edge ids, and of a
/// graph outside the schema.
fn node_and_graph_refusals() {
    assert_eq!(
        refusal(&node(",\"value\":{\"Present\":{\"Int\":1.0}}")),
        Refusal::Form("$.nodes[0].value.Present.Int".into(), Expected::Integer)
    );
    assert_eq!(
        refusal(&node(",\"value\":{\"Present\":{\"Int\":-0}}")),
        Refusal::Form("$.nodes[0].value.Present.Int".into(), Expected::Integer)
    );
    assert_eq!(
        refusal(&node(",\"value\":{\"Null\":null}")),
        Refusal::Form("$.nodes[0].value".into(), Expected::Presence)
    );
    assert_eq!(
        refusal(&node(",\"value\":{\"Present\":{\"Null\":null}}")),
        Refusal::Form("$.nodes[0].value.Present".into(), Expected::Value)
    );
    assert_eq!(
        refusal(&node(",\"shape\":{\"tag\":\"t\"}")),
        Refusal::MissingMember("$.nodes[0].shape.kind".into())
    );
    assert_eq!(
        refusal(&node(",\"shape\":{\"kind\":\"plain\",\"tag\":\"t\"}")),
        Refusal::UnknownMember("$.nodes[0].shape.tag".into())
    );
    assert_eq!(
        refusal(&node(",\"shape\":{\"kind\":\"Plain\",\"z\":1}")),
        Refusal::Form("$.nodes[0].shape.kind".into(), Expected::ShapeKind)
    );
    assert_eq!(
        refusal(&node(",\"position\":4294967296")),
        Refusal::Form("$.nodes[0].position".into(), Expected::OptionalId)
    );
    assert_eq!(
        refusal(&node(",\"value\":{\"Present\":{\"Bytes\":[1,256]}}")),
        Refusal::Form("$.nodes[0].value.Present.Bytes[1]".into(), Expected::Byte)
    );
    assert_eq!(
        refusal(&node(
            ",\"value\":{\"Present\":{\"Float\":\"NaN:0x7ff8000000000000\"}}"
        )),
        Refusal::Form("$.nodes[0].value.Present.Float".into(), Expected::Float)
    );
    assert_eq!(
        refusal(&node(",\"value\":{\"Present\":{\"Decimal\":{}}}")),
        Refusal::OutsideDomain
    );
    assert_eq!(
        refusal(
            "{\"nodes\":[{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{}},{\"id\":0,\"anchor\":\"b\",\"extra_fields\":{}}],\"edges\":[]}"
        ),
        Refusal::DuplicateNode(0)
    );
    assert_eq!(
        refusal(
            "{\"nodes\":[{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{}}],\"edges\":[{\"id\":1,\"src\":0,\"tgt\":5,\"edge\":{\"src\":\"a\",\"tgt\":\"a\",\"kind\":\"item\"}}]}"
        ),
        Refusal::DanglingEdge(1, 5)
    );
    for graph in graphs_outside_the_schema() {
        let Err(refused) = read(canonical_text(&graph).as_bytes(), &schema()) else {
            panic!("a graph outside the schema read");
        };
        assert!(
            matches!(
                refused,
                Refusal::UnknownAnchor(_) | Refusal::UnknownEdge(_) | Refusal::EndpointMismatch(_)
            ),
            "{refused:?}"
        );
        assert_eq!(write(&graph, &schema()), Err(refused));
    }
    // Nodes come before edges.
    let Some(both) = graphs_outside_the_schema().pop() else {
        panic!("the scope has graphs outside the schema");
    };
    assert_eq!(write(&both, &schema()), Err(Refusal::UnknownAnchor(1)));
}

#[test]
fn node_link_floats_and_strings_print_by_the_page_rule() {
    for (x, text) in [
        (0.0, "0.0"),
        (-0.0, "-0.0"),
        (1.0, "1.0"),
        (0.1, "0.1"),
        (-1.5, "-1.5"),
        (100.0, "100.0"),
        (1234.5678, "1234.5678"),
        (1e15, "1000000000000000.0"),
        (1.5e15, "1500000000000000.0"),
        (1e16, "1e+16"),
        (1.234_567_890_123_456_6e17, "1.2345678901234566e+17"),
        (1e-4, "0.0001"),
        (1e-5, "0.00001"),
        (1.25e-5, "0.0000125"),
        (1e-6, "1e-6"),
        (2.5e-7, "2.5e-7"),
        (5e-324, "5e-324"),
        (f64::MAX, "1.7976931348623157e+308"),
    ] {
        assert_eq!(float_literal(x), text, "{x:e}");
    }
    for x in FINITE_FLOATS {
        let Ok(back) = float_literal(*x).parse::<f64>() else {
            panic!("{x:e} printed as no float literal");
        };
        assert_eq!(back.to_bits(), x.to_bits(), "{x:e}");
    }
    assert_eq!(
        string_literal("\"\\\u{8}\t\n\u{c}\r\u{0}\u{1f}\u{7f}\u{e9}/"),
        "\"\\\"\\\\\\b\\t\\n\\f\\r\\u0000\\u001f\u{7f}\u{e9}/\""
    );
}

#[test]
fn canonical_node_link_text_reads_back_as_its_graph_on_every_bounded_graph() {
    let model = schema();
    for graph in graphs() {
        let Ok(text) = write(&graph, &model) else {
            panic!("a graph of the schema is refused: {graph:?}");
        };
        assert_eq!(text, canonical_text(&graph));
        assert_eq!(read(text.as_bytes(), &model), Ok(graph), "{text}");
    }
    // Member order, entry order, whitespace, omitted optional members and
    // number spellings do not change the graph read.
    let spelled = "\u{feff} {\"nodes\" : [ {\"extra_fields\":{},\"anchor\":\"b\",\"id\":1E0},{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{\"f\":{\"Float\":1}},\"position\":null,\"discriminator\":null}] , \"edges\":[{\"tgt\":1,\"src\":0,\"id\":2,\"edge\":{\"tgt\":\"b\",\"src\":\"a\",\"kind\":\"prop\",\"name\":\"x\"}}]}";
    assert_eq!(
        read(spelled.as_bytes(), &model).map_err(|e| format!("{e:?}")),
        Err("Form(\"$.nodes[0].id\", Id)".to_owned())
    );
    let spelled = spelled.replace("1E0", "1");
    let Ok(graph) = read(spelled.as_bytes(), &model) else {
        panic!("a document of the vocabulary is refused");
    };
    assert_eq!(
        graph.nodes[&0].extra_fields["f"],
        Val::Float(1.0_f64.to_bits())
    );
    assert_eq!(
        canonical_text(&graph),
        "{\"edges\":[{\"edge\":{\"kind\":\"prop\",\"name\":\"x\",\"src\":\"a\",\"tgt\":\"b\"},\"id\":2,\"position\":null,\"src\":0,\"tgt\":1}],\"nodes\":[{\"anchor\":\"a\",\"annotations\":{},\"discriminator\":null,\"extra_fields\":{\"f\":{\"Float\":1.0}},\"id\":0,\"position\":null,\"shape\":{\"kind\":\"plain\"},\"value\":null},{\"anchor\":\"b\",\"annotations\":{},\"discriminator\":null,\"extra_fields\":{},\"id\":1,\"position\":null,\"shape\":{\"kind\":\"plain\"},\"value\":null}]}"
    );
}

#[test]
fn the_node_link_scopes_have_their_closed_form_counts() {
    assert_eq!(values().len(), values_count());
    assert_eq!(graphs().len(), graphs_count());
    for graph in graphs().iter().take(6) {
        let text = canonical_text(graph);
        assert_eq!(mutations(&text).len(), mutations_count(&text));
    }
    assert_eq!(documents(3).len(), documents_count(3));
}
