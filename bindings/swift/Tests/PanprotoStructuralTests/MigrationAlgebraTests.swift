import Foundation
import Testing

@testable import PanprotoStructural

// The value-level migration algebra: the self-map and the four field-level
// edits.

// MARK: - Helpers

/// A property edge, which is the shape every field-level edit works
/// over.
private func prop(_ src: Name, _ tgt: Name, _ label: Name) -> Edge {
    Edge(src: src, tgt: tgt, kind: "prop", name: label)
}

@Suite("field-level migration edits")
struct MigrationCombinatorTests {
    @Test("adding a field carries the parent and registers the new edge")
    func addingAField() {
        let added = Migration.addingField(to: "post", named: "title", kind: "string")

        #expect(added.vertexMap == ["post": "post", "title": "title"])
        let edge = prop("post", "title", "string")
        #expect(added.edgeMap[edge] == edge)
    }

    @Test("removing a field is stated by leaving it out")
    func removingAField() {
        #expect(Migration.removingField("title") == Migration())
    }

    @Test("renaming a field moves the label and leaves the endpoints alone")
    func renamingAField() {
        let renamed = Migration.renamingField(
            on: "post",
            field: "body",
            from: "text",
            to: "content"
        )

        #expect(renamed.vertexMap == ["post": "post", "body": "body"])
        #expect(renamed.edgeMap[prop("post", "body", "text")] == prop("post", "body", "content"))
        #expect(renamed.edgeMap.count == 1)
    }

    @Test("hoisting a field drops the intermediate and resolves the contraction")
    func hoistingAField() {
        let hoisted = Migration.hoistingField(on: "post", through: "meta", to: "author")
        let direct = prop("post", "author", "author")

        // The intermediate vertex appears nowhere, which is what drops
        // it.
        #expect(hoisted.vertexMap["meta"] == nil)
        #expect(hoisted.vertexMap == ["post": "post", "author": "author"])
        #expect(hoisted.edgeMap[prop("meta", "author", "author")] == direct)
        // Without the resolver entry the contraction has no edge to
        // land on, which is the part a builder caller would forget.
        #expect(hoisted.resolver[WirePair("post", "author")] == direct)
    }
}
