//! Shape rows for the generic text protocols (`csv`, `tsv`, `yaml`, `toml` and node-link JSON).

use panproto_schema::InstanceShapeKind;

use super::ShapeRow;

/// The rows of this family, one per declaration.
///
/// A CSV or TSV file is a table and stays one; a TOML document is a tree and stays
/// one; a node-link JSON document lists a graph's nodes and edges and is that
/// graph. A YAML document is read as a tree and stays one: the route refuses an
/// alias, the one construct that would make it a graph.
pub(super) const ROWS: &[ShapeRow] = &[
    ShapeRow {
        protocol: "csv",
        syntactic: InstanceShapeKind::Table,
        semantic: InstanceShapeKind::Table,
    },
    ShapeRow {
        protocol: "nodelink",
        syntactic: InstanceShapeKind::Graph,
        semantic: InstanceShapeKind::Graph,
    },
    ShapeRow {
        protocol: "toml",
        syntactic: InstanceShapeKind::Tree,
        semantic: InstanceShapeKind::Tree,
    },
    ShapeRow {
        protocol: "tsv",
        syntactic: InstanceShapeKind::Table,
        semantic: InstanceShapeKind::Table,
    },
    ShapeRow {
        protocol: "yaml",
        syntactic: InstanceShapeKind::Tree,
        semantic: InstanceShapeKind::Tree,
    },
];
