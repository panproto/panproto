// The value-level algebra of a migration specification: the self-map of a
// schema and the four field-level edits every binding offers as constructors.
//
// Specifications are not composed here: the composite of two migrations
// depends on their three schemas, and some pairs have none. `Panproto`
// composes two compiled migrations, or refuses.

// MARK: - The self-map

extension Migration {
    /// The self-map of `schema`: every vertex, every edge, and every
    /// hyper-edge to itself.
    ///
    /// This is the migration that leaves a schema where it stands.
    ///
    /// Because the map covers the whole schema in all three tables, the
    /// self-map is also the mapping
    /// `Migration.inverted(from:to:)` in `Panproto` accepts most readily:
    /// it is bijective and drops nothing.
    public static func identity(on schema: Schema) -> Migration {
        var vertexMap: [Name: Name] = [:]
        vertexMap.reserveCapacity(schema.vertices.count)
        for id in schema.vertices.keys {
            vertexMap[id] = id
        }

        var edgeMap: [Edge: Edge] = [:]
        edgeMap.reserveCapacity(schema.edges.count)
        for edge in schema.edges.keys {
            edgeMap[edge] = edge
        }

        var hyperEdgeMap: [Name: Name] = [:]
        hyperEdgeMap.reserveCapacity(schema.hyperEdges.count)
        for id in schema.hyperEdges.keys {
            hyperEdgeMap[id] = id
        }

        return Migration(vertexMap: vertexMap, edgeMap: edgeMap, hyperEdgeMap: hyperEdgeMap)
    }
}

// MARK: - Field-level edits

extension Migration {
    /// The edge kind a field-level edit works over, which is the
    /// property edge every protocol names the same way.
    public static let propertyEdgeKind: Name = "prop"

    /// A mapping that gives `parent` a new field vertex named `field`,
    /// carrying `kind`.
    ///
    /// The parent and the new field vertex each map to themselves, and
    /// the property edge joining them maps to itself, which is what
    /// makes the field present in the target. The field vertex exists
    /// only in the target schema; compiling this against a source that
    /// does not carry it is what introduces it.
    ///
    /// - Parameters:
    ///   - parent: The record vertex the field hangs from.
    ///   - field: The new field vertex's id, which is also its label.
    ///   - kind: The field vertex's kind.
    /// - Returns: The mapping that adds the field.
    public static func addingField(to parent: Name, named field: Name, kind: Name) -> Migration {
        let added = Edge(src: parent, tgt: field, kind: propertyEdgeKind, name: kind)
        return Migration(
            vertexMap: [parent: parent, field: field],
            edgeMap: [added: added]
        )
    }

    /// A mapping that removes `field` and every edge incident to it.
    ///
    /// A removal is stated by omission: the field vertex appears in no
    /// table, so the surviving-set computation drops it along with its
    /// edges. What comes back is therefore the empty mapping, to which a
    /// caller adds the vertices meant to survive.
    ///
    /// - Parameter field: The field vertex to drop.
    /// - Returns: The mapping that keeps nothing, which is what removal
    ///   is at this layer.
    public static func removingField(_ field: Name) -> Migration {
        Migration()
    }

    /// A mapping that relabels the property edge from `parent` to
    /// `field`, from `old` to `new`.
    ///
    /// Both endpoints carry through unchanged; only the label moves,
    /// which is the relabelling a lift applies as it re-resolves the
    /// edge against the target schema.
    ///
    /// - Parameters:
    ///   - parent: The record vertex the field hangs from.
    ///   - field: The field vertex the edge reaches.
    ///   - old: The label the edge carries now.
    ///   - new: The label it takes.
    /// - Returns: The mapping that renames the field.
    public static func renamingField(
        on parent: Name,
        field: Name,
        from old: Name,
        to new: Name
    ) -> Migration {
        Migration(
            vertexMap: [parent: parent, field: field],
            edgeMap: [
                Edge(src: parent, tgt: field, kind: propertyEdgeKind, name: old):
                    Edge(src: parent, tgt: field, kind: propertyEdgeKind, name: new)
            ]
        )
    }

    /// A mapping that lifts `child` out from under `intermediate` so
    /// that it hangs directly from `parent`.
    ///
    /// Three things have to line up for a hoist, and the third is the
    /// one that is easy to miss. The intermediate vertex is dropped by
    /// omission, the nested edge maps to the direct one, and the
    /// contracted pair is registered in the resolver: contraction leaves
    /// `parent` and `child` adjacent when they were not, and without an
    /// entry saying which target edge that adjacency resolves to, the
    /// lift fails.
    ///
    /// - Parameters:
    ///   - parent: The record vertex the child ends up under.
    ///   - intermediate: The vertex being contracted away.
    ///   - child: The vertex being lifted.
    /// - Returns: The mapping that hoists the field.
    public static func hoistingField(
        on parent: Name,
        through intermediate: Name,
        to child: Name
    ) -> Migration {
        let nested = Edge(src: intermediate, tgt: child, kind: propertyEdgeKind, name: child)
        let hoisted = Edge(src: parent, tgt: child, kind: propertyEdgeKind, name: child)
        return Migration(
            vertexMap: [parent: parent, child: child],
            edgeMap: [nested: hoisted],
            resolver: [WirePair(parent, child): hoisted]
        )
    }
}
