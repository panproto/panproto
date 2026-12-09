//! Complete finite scopes for the lens-law page.

use std::collections::{BTreeMap, BTreeSet};

use crate::migration::Migration;
use crate::model::{GEdge, Graph, Node, NodeShape, SEdge, Table, Tree};
use crate::path::{FusionCondition, FusionInputs, FusionSemantics};
use crate::schema::Schema;
use crate::value::Value;

/// Every two-object schema with at most one labelled edge.
#[must_use]
pub fn schemas() -> Vec<Schema> {
    super::schemas(2, &["k"], &["e"], 1)
}

/// Every vertex-only migration between the first and last bounded schemas.
#[must_use]
pub fn migrations() -> Vec<Migration> {
    let schemas = schemas();
    super::migrations(
        &schemas[0],
        &schemas[schemas.len() - 1],
        super::MigrationScope::VERTICES,
    )
}

/// Labelled graphs with at most two nodes and one edge.
#[must_use]
pub fn graphs() -> Vec<Graph> {
    let labels = [SEdge::new("a", "a", "e", None)];
    super::graphs(&super::GraphScope {
        anchors: &["a"],
        values: &[],
        shapes: &[NodeShape::Plain],
        labels: &labels,
        positions: &[None],
        max_nodes: 2,
        max_edges: 1,
    })
}

/// Labelled one-table instances with at most one row.
#[must_use]
pub fn tables() -> Vec<Table> {
    super::tables(
        &["t"],
        &BTreeMap::from([("t", vec!["c"])]),
        &[Value::Int(0)],
        &[],
        1,
    )
}

/// Labelled two-node rooted trees with no fans.
#[must_use]
pub fn trees() -> Vec<Tree> {
    super::trees(&super::TreeScope {
        nodes: 2,
        anchors: &["a"],
        values: &[],
        arc_names: &["e"],
        hyper_edges: &[],
        max_fans: 0,
    })
}

/// Number of source states in the finite partial-lens carrier.
pub const PARTIAL_LENS_SOURCES: usize = 2;
/// Number of view states in the finite partial-lens carrier.
pub const PARTIAL_LENS_VIEWS: usize = 2;
/// Number of complement states in the finite partial-lens carrier.
pub const PARTIAL_LENS_COMPLEMENTS: usize = 3;
/// Exact alphabet of one partial-put cell: undefined, source zero, source one.
pub const PARTIAL_PUT_ALPHABET: [Option<usize>; 3] = [None, Some(0), Some(1)];

/// One finite partial lens used by the bounded lens law census.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartialLens {
    get: [(usize, usize); PARTIAL_LENS_SOURCES],
    put: [Option<usize>; PARTIAL_LENS_VIEWS * PARTIAL_LENS_COMPLEMENTS],
}

impl PartialLens {
    const fn cell(view: usize, complement: usize) -> usize {
        view * PARTIAL_LENS_COMPLEMENTS + complement
    }

    /// The ordered injective total get table.
    #[must_use]
    pub const fn get_table(&self) -> &[(usize, usize); PARTIAL_LENS_SOURCES] {
        &self.get
    }

    /// The partial put table in view-major, then complement-major order.
    #[must_use]
    pub const fn put_table(
        &self,
    ) -> &[Option<usize>; PARTIAL_LENS_VIEWS * PARTIAL_LENS_COMPLEMENTS] {
        &self.put
    }

    /// Read one partial put cell.
    #[must_use]
    pub const fn put(&self, view: usize, complement: usize) -> Option<usize> {
        self.put[Self::cell(view, complement)]
    }

    /// Whether this finite lens satisfies `GetPut`.
    #[must_use]
    pub fn get_put(&self) -> bool {
        self.get
            .iter()
            .enumerate()
            .all(|(source, &(view, complement))| self.put(view, complement) == Some(source))
    }

    /// Whether this finite lens satisfies complement-form `WeakPutGet`.
    #[must_use]
    pub fn weak_put_get(&self) -> bool {
        (0..PARTIAL_LENS_VIEWS).all(|view| {
            (0..PARTIAL_LENS_COMPLEMENTS).all(|complement| {
                self.put(view, complement).is_none_or(|source| {
                    let (observed, _) = self.get[source];
                    self.put(observed, complement) == Some(source)
                })
            })
        })
    }

    /// Whether every defined put re-reads the supplied view exactly.
    #[must_use]
    pub fn exact_put_get(&self) -> bool {
        (0..PARTIAL_LENS_VIEWS).all(|view| {
            (0..PARTIAL_LENS_COMPLEMENTS).all(|complement| {
                self.put(view, complement)
                    .is_none_or(|source| self.get[source].0 == view)
            })
        })
    }

    /// Whether this finite lens satisfies raw `PutTwice`.
    #[must_use]
    pub fn put_twice(&self) -> bool {
        (0..PARTIAL_LENS_VIEWS).all(|view| {
            (0..PARTIAL_LENS_COMPLEMENTS).all(|complement| {
                self.put(view, complement).is_none_or(|source| {
                    let next_complement = self.get[source].1;
                    self.put(view, next_complement) == Some(source)
                })
            })
        })
    }
}

fn decode_partial_put(mut code: usize) -> [Option<usize>; 6] {
    let mut put = [None; 6];
    for cell in &mut put {
        *cell = PARTIAL_PUT_ALPHABET[code % PARTIAL_PUT_ALPHABET.len()];
        code /= PARTIAL_PUT_ALPHABET.len();
    }
    put
}

/// Stream all ordered-injective-get/partial-put lenses of the bounded lens carrier.
pub fn for_each_partial_lens(mut visit: impl FnMut(PartialLens)) {
    let get_cells = PARTIAL_LENS_VIEWS * PARTIAL_LENS_COMPLEMENTS;
    for first in 0..get_cells {
        for second in (0..get_cells).filter(|second| *second != first) {
            let get = [
                (
                    first / PARTIAL_LENS_COMPLEMENTS,
                    first % PARTIAL_LENS_COMPLEMENTS,
                ),
                (
                    second / PARTIAL_LENS_COMPLEMENTS,
                    second % PARTIAL_LENS_COMPLEMENTS,
                ),
            ];
            for code in 0..PARTIAL_PUT_ALPHABET.len().pow(6) {
                visit(PartialLens {
                    get,
                    put: decode_partial_put(code),
                });
            }
        }
    }
}

const fn power(mut base: usize, mut exponent: usize) -> usize {
    let mut result = 1;
    while exponent > 0 {
        if exponent & 1 == 1 {
            result *= base;
        }
        exponent >>= 1;
        base *= base;
    }
    result
}

const fn falling_factorial(n: usize, k: usize) -> usize {
    let mut result = 1;
    let mut offset = 0;
    while offset < k {
        result *= n - offset;
        offset += 1;
    }
    result
}

fn bounded_id(value: usize) -> u32 {
    let Ok(id) = u32::try_from(value) else {
        unreachable!("the finite reference bounds fit in a u32 identifier");
    };
    id
}

/// Independent closed-form count `P(2*3, 2) * 3^(2*3)`.
#[must_use]
pub const fn partial_lens_count_certificate() -> usize {
    let get_cells = PARTIAL_LENS_VIEWS * PARTIAL_LENS_COMPLEMENTS;
    falling_factorial(get_cells, PARTIAL_LENS_SOURCES)
        * power(
            PARTIAL_PUT_ALPHABET.len(),
            PARTIAL_LENS_VIEWS * PARTIAL_LENS_COMPLEMENTS,
        )
}

/// Exact law histogram of the bounded lens partial-lens carrier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PartialLensHistogram {
    /// Every lens.
    pub total: usize,
    /// Lenses satisfying `GetPut`.
    pub get_put: usize,
    /// Lenses satisfying `WeakPutGet`.
    pub weak_put_get: usize,
    /// Lenses satisfying exact-view `PutGet`.
    pub exact_put_get: usize,
    /// Lenses satisfying raw `PutTwice`.
    pub put_twice: usize,
    /// Lenses satisfying both `GetPut` and `WeakPutGet`.
    pub get_put_and_weak_put_get: usize,
    /// `GetPut` and `WeakPutGet` lenses failing `PutTwice`.
    pub get_put_and_weak_put_get_without_put_twice: usize,
    /// `GetPut` and exact `PutGet` lenses failing `PutTwice`.
    pub get_put_and_exact_put_get_without_put_twice: usize,
}

fn coded_put(code: usize, view: usize, complement: usize) -> Option<usize> {
    match (code / power(3, view * 3 + complement)) % 3 {
        0 => None,
        source @ 1..=2 => Some(source - 1),
        _ => unreachable!("a base-three digit is in 0..=2"),
    }
}

/// Independently walk the integer code space and derive the exact law
/// histogram without invoking [`for_each_partial_lens`] or its table decoder.
#[must_use]
pub fn partial_lens_histogram() -> PartialLensHistogram {
    let mut histogram = PartialLensHistogram::default();
    for first in 0..6 {
        for second in (0..6).filter(|second| *second != first) {
            let get = [(first / 3, first % 3), (second / 3, second % 3)];
            for code in 0..power(3, 6) {
                let gp = get.iter().enumerate().all(|(source, &(view, complement))| {
                    coded_put(code, view, complement) == Some(source)
                });
                let weak = (0..2).all(|view| {
                    (0..3).all(|complement| {
                        coded_put(code, view, complement).is_none_or(|source| {
                            let (observed, _) = get[source];
                            coded_put(code, observed, complement) == Some(source)
                        })
                    })
                });
                let exact = (0..2).all(|view| {
                    (0..3).all(|complement| {
                        coded_put(code, view, complement).is_none_or(|source| get[source].0 == view)
                    })
                });
                let twice = (0..2).all(|view| {
                    (0..3).all(|complement| {
                        coded_put(code, view, complement).is_none_or(|source| {
                            coded_put(code, view, get[source].1) == Some(source)
                        })
                    })
                });
                histogram.total += 1;
                histogram.get_put += usize::from(gp);
                histogram.weak_put_get += usize::from(weak);
                histogram.exact_put_get += usize::from(exact);
                histogram.put_twice += usize::from(twice);
                histogram.get_put_and_weak_put_get += usize::from(gp && weak);
                histogram.get_put_and_weak_put_get_without_put_twice +=
                    usize::from(gp && weak && !twice);
                histogram.get_put_and_exact_put_get_without_put_twice +=
                    usize::from(gp && exact && !twice);
            }
        }
    }
    histogram
}

/// The one refusal of a finite partial lens: put is undefined on a
/// view/complement pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartialPutUndefined {
    /// The view.
    pub view: usize,
    /// The complement.
    pub complement: usize,
}

/// The finite partial-lens law shape.
///
/// States are the sources and views of a [`PartialLens`], complements its complements, and the Single-Step Basis
/// of a view is the other view (one value edit), always admitted, so an
/// undefined put on it fails Totality.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PartialLensShape;

impl crate::lens::LensShape for PartialLensShape {
    type Instance = usize;
    type Complement = usize;

    fn identical(left: &usize, right: &usize) -> bool {
        left == right
    }

    fn complements_identical(left: &usize, right: &usize) -> bool {
        left == right
    }

    fn synth_index(_: &usize, _: &usize) -> crate::lens::SynthIndex {
        crate::lens::SynthIndex::default()
    }

    fn equivalent(
        left: &usize,
        _: &crate::lens::SynthIndex,
        right: &usize,
        _: &crate::lens::SynthIndex,
    ) -> bool {
        left == right
    }

    fn divergence(
        left: &usize,
        _: &crate::lens::SynthIndex,
        right: &usize,
        _: &crate::lens::SynthIndex,
    ) -> Option<crate::lens::Divergence> {
        (left != right).then_some(crate::lens::Divergence {
            kind: crate::lens::DivergenceKind::Instance,
            detail: "partial-lens states differ",
        })
    }

    fn complement_divergence(left: &usize, right: &usize) -> Option<crate::lens::Divergence> {
        (left != right).then_some(crate::lens::Divergence {
            kind: crate::lens::DivergenceKind::Complement,
            detail: "partial-lens complements differ",
        })
    }
}

impl crate::lens::LawShape<PartialLens> for PartialLensShape {
    type Refusal = PartialPutUndefined;
    type Context = ();

    fn get(
        lens: &PartialLens,
        source: &usize,
        (): &(),
    ) -> Result<(usize, usize), PartialPutUndefined> {
        Ok(lens.get[*source])
    }

    fn put(
        lens: &PartialLens,
        view: &usize,
        complement: &usize,
        (): &(),
    ) -> Result<usize, PartialPutUndefined> {
        lens.put(*view, *complement).ok_or(PartialPutUndefined {
            view: *view,
            complement: *complement,
        })
    }

    fn check_put_domain(
        _: &PartialLens,
        _: &usize,
        _: &usize,
        (): &(),
    ) -> Result<(), PartialPutUndefined> {
        Ok(())
    }

    fn single_step_basis(
        _: &PartialLens,
        _: &usize,
        view: &usize,
        _: &usize,
        (): &(),
    ) -> Vec<crate::lens::BasisCase<usize, PartialPutUndefined>> {
        vec![crate::lens::BasisCase {
            ordinal: 0,
            mutation: crate::lens::Mutation::ValueEdit,
            view: PARTIAL_LENS_VIEWS - 1 - view,
            domain: crate::lens::DomainExpectation::Admitted,
        }]
    }

    fn put_get_mode() -> crate::lens::PutGetMode {
        crate::lens::PutGetMode::Strict
    }

    fn rekey_complement(complement: &usize, _: &usize, _: &usize, _: &usize) -> usize {
        *complement
    }

    fn congruence_cases(
        _: &PartialLens,
        _: &usize,
        _: &usize,
        (): &(),
    ) -> Vec<crate::lens::CongruenceCase<usize, usize>> {
        Vec::new()
    }

    fn locality_divergence(
        _: &PartialLens,
        _: &usize,
        _: &usize,
        _: &usize,
        _: &usize,
        _: &usize,
        (): &(),
    ) -> Option<crate::lens::Divergence> {
        None
    }
}

/// The five-gate report of one finite partial lens at one source, by the
/// generic reference checker over [`PartialLensShape`].
#[must_use]
pub fn partial_lens_law_report(
    lens: &PartialLens,
    source: usize,
) -> crate::lens::LawReport<PartialPutUndefined> {
    crate::lens::check_laws_report::<PartialLensShape, PartialLens>(lens, &source, &())
}

/// Largest column and canonical-row cardinalities of the bounded lens table carrier.
pub const TABLE_FIXTURE_BOUND: usize = 2;

/// Exact table-cell alphabet: absence, Null, F, T, Int(0), Int(1), Str("").
#[must_use]
pub const fn table_cell_alphabet() -> [Option<Value>; 7] {
    [
        None,
        Some(Value::Null),
        Some(Value::Bool(false)),
        Some(Value::Bool(true)),
        Some(Value::Int(0)),
        Some(Value::Int(1)),
        Some(Value::Str(String::new())),
    ]
}

/// One labelled table source paired with one projection lens, represented by
/// its retained-column bit mask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableFixture {
    /// Number of source columns `c0..c{columns-1}`.
    pub columns: usize,
    /// Retained source-column bits.
    pub retained: usize,
    /// Canonical rows `0..rows`, all anchored at `row`.
    pub source: Table,
}

/// Value kind of every fixture column vertex.
pub const TABLE_FIXTURE_VALUE_KIND: &str = "any";
/// Kind of the one fixture table vertex.
pub const TABLE_FIXTURE_TABLE_KIND: &str = "record";

fn table_fixture_schema(columns: usize, retained: usize) -> Schema {
    let mut schema = Schema::default().vertex("row", TABLE_FIXTURE_TABLE_KIND);
    for column in 0..columns {
        if retained & (1 << column) == 0 {
            continue;
        }
        let name = format!("c{column}");
        let vertex = format!("row.{name}");
        schema = schema.vertex(&vertex, TABLE_FIXTURE_VALUE_KIND).edge(
            "row",
            &vertex,
            "prop",
            Some(&name),
        );
    }
    schema
}

impl TableFixture {
    /// The source schema: table `row` with columns `c0..c{columns-1}`, each
    /// a value vertex `row.c<i>` of kind `any` reached by the `prop` edge
    /// named `c<i>`.
    #[must_use]
    pub fn source_schema(&self) -> Schema {
        table_fixture_schema(self.columns, power(2, self.columns) - 1)
    }

    /// The target schema: the table and its retained columns.
    #[must_use]
    pub fn target_schema(&self) -> Schema {
        table_fixture_schema(self.columns, self.retained)
    }

    /// The projection migration: every target vertex and edge survives as
    /// itself.
    #[must_use]
    pub fn migration(&self) -> Migration {
        let target = self.target_schema();
        Migration {
            surviving_verts: target.vertices.keys().cloned().collect(),
            surviving_edges: target.edges,
            ..Migration::default()
        }
    }
}

/// Every one-step edit of a table-fixture view.
///
/// The edits are each cell of each view row
/// set to each other member of [`table_cell_alphabet`] (absence included),
/// each row removed, one fresh empty row at the least id not in the view and
/// not reserved, and one empty row at each reserved id. Rows are taken in
/// ascending id, columns in ascending name.
#[must_use]
pub fn table_view_edits(view: &Table, columns: &[String], reserved: &[u32]) -> Vec<Table> {
    let mut out = Vec::new();
    for (id, (table, cells)) in &view.rows {
        for column in columns {
            for value in table_cell_alphabet() {
                if cells.get(column) == value.as_ref() {
                    continue;
                }
                let mut edited = view.clone();
                let mut row = cells.clone();
                match value {
                    Some(value) => {
                        row.insert(column.clone(), value);
                    }
                    None => {
                        row.remove(column);
                    }
                }
                edited.rows.insert(*id, (table.clone(), row));
                out.push(edited);
            }
        }
    }
    for id in view.rows.keys() {
        let mut edited = view.clone();
        edited.rows.remove(id);
        edited.pairs.retain(|(_, s, t)| s != id && t != id);
        out.push(edited);
    }
    let fresh = (0..u32::MAX)
        .find(|id| !view.rows.contains_key(id) && !reserved.contains(id))
        .unwrap_or(u32::MAX);
    for id in std::iter::once(fresh).chain(reserved.iter().copied()) {
        let mut edited = view.clone();
        edited.rows.insert(id, ("row".to_owned(), BTreeMap::new()));
        out.push(edited);
    }
    out
}

/// The count of [`table_view_edits`].
///
/// For a view of `rows` rows over `columns` columns with `reserved` reserved
/// ids, every cell has `6` alternatives, each row one removal,
/// and `1 + reserved` row insertions.
#[must_use]
pub fn table_view_edits_count(rows: usize, columns: usize, reserved: usize) -> usize {
    rows * columns * (table_cell_alphabet().len() - 1) + rows + 1 + reserved
}

/// Source column names of the table-writer carrier.
pub const WRITER_SOURCES: [&str; 2] = ["x", "y"];
/// Image choices of one writer source column: dropped, `a` or `b`.
pub const WRITER_IMAGES: [Option<&str>; 3] = [None, Some("a"), Some("b")];
/// Source cell values of the writer carrier.
pub const WRITER_VALUES: [i64; 3] = [-1, 0, 1];
/// Edited view cell values of the writer carrier.
pub const WRITER_EDITS: [i64; 2] = [-2, 2];

/// One writer case: a column mapping, a one-row source and, when present,
/// one edited view cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriterFixture {
    /// Image of `x` and of `y`.
    pub images: [Option<&'static str>; 2],
    /// Source values of `x` and `y`.
    pub values: [i64; 2],
}

impl WriterFixture {
    /// The source schema: table `t` with int columns `t.x`, `t.y`.
    #[must_use]
    pub fn source_schema(&self) -> Schema {
        writer_schema(&WRITER_SOURCES)
    }

    /// The target columns, ascending and without repetition.
    #[must_use]
    pub fn target_columns(&self) -> Vec<&'static str> {
        let set: std::collections::BTreeSet<&'static str> =
            self.images.iter().flatten().copied().collect();
        set.into_iter().collect()
    }

    /// The target schema: table `t` with the image columns.
    #[must_use]
    pub fn target_schema(&self) -> Schema {
        writer_schema(&self.target_columns())
    }

    /// The column mapping: `t.<s>` to `t.<image>` and the column edge to the
    /// image column edge; a source column with no image is dropped.
    #[must_use]
    pub fn migration(&self) -> Migration {
        let target = self.target_schema();
        let mut migration = Migration {
            surviving_verts: target.vertices.keys().cloned().collect(),
            surviving_edges: target.edges,
            ..Migration::default()
        };
        for (source, image) in WRITER_SOURCES.iter().zip(self.images) {
            if let Some(image) = image
                && image != *source
            {
                migration
                    .vertex_remap
                    .insert(format!("t.{source}"), format!("t.{image}"));
                migration
                    .edge_remap
                    .insert(writer_edge(source), writer_edge(image));
            }
        }
        migration
    }

    /// The one-row source: row 0 of `t` with `x` and `y`.
    #[must_use]
    pub fn source(&self) -> Table {
        let mut table = Table::default();
        table.rows.insert(
            0,
            (
                "t".to_owned(),
                BTreeMap::from([
                    ("x".to_owned(), Value::Int(self.values[0])),
                    ("y".to_owned(), Value::Int(self.values[1])),
                ]),
            ),
        );
        table
    }

    /// The writer fixed by this fixture without consulting either table
    /// implementation: the last explicitly renamed source, else the
    /// undisplaced same-named source column.
    #[must_use]
    pub fn expected_writer(&self, target: &str) -> Option<&'static str> {
        let explicit = WRITER_SOURCES
            .iter()
            .zip(self.images)
            .filter(|(source, image)| {
                image.is_some_and(|image| image == target && image != **source)
            })
            .map(|(source, _)| *source)
            .next_back();
        explicit.or_else(|| {
            WRITER_SOURCES
                .iter()
                .zip(self.images)
                .find(|(source, _)| **source == target)
                .and_then(|(source, image)| (image == Some(*source)).then_some(*source))
        })
    }
}

/// Kind of the writer carrier's column vertices.
pub const WRITER_VALUE_KIND: &str = "int";

fn writer_edge(column: &str) -> SEdge {
    SEdge::new("t", &format!("t.{column}"), "prop", Some(column))
}

fn writer_schema(columns: &[&str]) -> Schema {
    let mut schema = Schema::default().vertex("t", TABLE_FIXTURE_TABLE_KIND);
    for column in columns {
        schema = schema
            .vertex(&format!("t.{column}"), WRITER_VALUE_KIND)
            .edge("t", &format!("t.{column}"), "prop", Some(column));
    }
    schema
}

/// Stream every writer mapping and source row.
pub fn for_each_writer_fixture(mut visit: impl FnMut(WriterFixture)) {
    for x in WRITER_IMAGES {
        for y in WRITER_IMAGES {
            for x_value in WRITER_VALUES {
                for y_value in WRITER_VALUES {
                    visit(WriterFixture {
                        images: [x, y],
                        values: [x_value, y_value],
                    });
                }
            }
        }
    }
}

/// Independent writer counts `(mappings, source rows, edited views)`.
///
/// There are `3^2`
/// mappings, `3^2` value pairs per mapping, and per mapping and source the
/// number of distinct image columns times `|WRITER_EDITS|`. Over the nine
/// mappings the distinct image columns number `0 + 4 + 2 + 2 * 2 = 10`, so
/// the edited views number `9 * 10 * 2 = 180`.
#[must_use]
pub const fn writer_count_certificate() -> (usize, usize, usize) {
    let mappings = WRITER_IMAGES.len() * WRITER_IMAGES.len();
    let values = WRITER_VALUES.len() * WRITER_VALUES.len();
    // Distinct image columns over the nine mappings: (None, None) has 0;
    // the four with exactly one `None` have 1; (a, a) and (b, b) have 1;
    // (a, b) and (b, a) have 2.
    let distinct_images = 4 + 2 + 2 * 2;
    (
        mappings,
        mappings * values,
        values * distinct_images * WRITER_EDITS.len(),
    )
}

/// Exact number of edited writer cases with two explicit writers.
///
/// The two colliding mappings are `(a, a)` and `(b, b)`; each has nine
/// source rows and two edited values.
#[must_use]
pub const fn last_explicit_writer_count_certificate() -> usize {
    2 * WRITER_VALUES.len() * WRITER_VALUES.len() * WRITER_EDITS.len()
}

/// A target-only column with no source writer, edited to one carrier value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DerivedWriterFixture {
    /// The edited value inserted at target column `z`.
    pub edit: i64,
}

impl DerivedWriterFixture {
    /// Source schema with columns `x` and `y`.
    #[must_use]
    pub fn source_schema(self) -> Schema {
        writer_schema(&WRITER_SOURCES)
    }

    /// Target schema with the two source columns and derived column `z`.
    #[must_use]
    pub fn target_schema(self) -> Schema {
        writer_schema(&["x", "y", "z"])
    }

    /// Identity migration on the source columns into the larger target.
    #[must_use]
    pub fn migration(self) -> Migration {
        let target = self.target_schema();
        Migration {
            surviving_verts: target.vertices.keys().cloned().collect(),
            surviving_edges: target.edges,
            ..Migration::default()
        }
    }

    /// One source row used by every derived-writer refusal.
    #[must_use]
    pub fn source(self) -> Table {
        WriterFixture {
            images: [Some("x"), Some("y")],
            values: [0, 1],
        }
        .source()
    }
}

/// Stream every edit of the target-only column in the writer alphabet.
pub fn for_each_derived_writer_fixture(mut visit: impl FnMut(DerivedWriterFixture)) {
    for edit in WRITER_EDITS {
        visit(DerivedWriterFixture { edit });
    }
}

/// Exact number of target-only-column refusal cases.
#[must_use]
pub const fn derived_writer_count_certificate() -> usize {
    WRITER_EDITS.len()
}

/// One named construction witnessing table-complement coordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableComplementConstruction {
    /// Stable construction name used in certificate diagnostics.
    pub name: &'static str,
    /// Source schema.
    pub source_schema: Schema,
    /// Target schema.
    pub target_schema: Schema,
    /// Migration from source to target.
    pub migration: Migration,
    /// Source table.
    pub source: Table,
}

fn table_construction_schema(tables: &[&str], relations: &[SEdge]) -> Schema {
    let mut schema = Schema::default();
    for table in tables {
        schema = schema.vertex(table, TABLE_FIXTURE_TABLE_KIND);
    }
    for relation in relations {
        schema = schema.edge(
            &relation.src,
            &relation.tgt,
            &relation.kind,
            relation.name.as_deref(),
        );
    }
    schema
}

const fn table_construction(
    name: &'static str,
    source_schema: Schema,
    target_schema: Schema,
    migration: Migration,
    source: Table,
) -> TableComplementConstruction {
    TableComplementConstruction {
        name,
        source_schema,
        target_schema,
        migration,
        source,
    }
}

fn dropped_table_construction() -> TableComplementConstruction {
    table_construction(
        "dropped table row",
        table_construction_schema(&["a", "b"], &[]),
        table_construction_schema(&["a"], &[]),
        Migration {
            surviving_verts: ["a".to_owned()].into(),
            ..Migration::default()
        },
        Table {
            rows: BTreeMap::from([(0, ("b".to_owned(), BTreeMap::new()))]),
            pairs: BTreeSet::new(),
        },
    )
}

fn dropped_column_construction() -> TableComplementConstruction {
    let dropped_column = WriterFixture {
        images: [None, Some("y")],
        values: [1, 2],
    };
    table_construction(
        "dropped column",
        dropped_column.source_schema(),
        dropped_column.target_schema(),
        dropped_column.migration(),
        dropped_column.source(),
    )
}

fn swapped_columns_construction() -> TableComplementConstruction {
    let swapped_columns = WriterFixture {
        images: [Some("y"), Some("x")],
        values: [1, 2],
    };
    table_construction(
        "swapped column originals",
        swapped_columns.source_schema(),
        swapped_columns.target_schema(),
        swapped_columns.migration(),
        swapped_columns.source(),
    )
}

fn dropped_pair_construction() -> TableComplementConstruction {
    let dropped = SEdge::new("a", "b", "foreign-key", Some("dropped"));
    table_construction(
        "dropped foreign-key pair",
        table_construction_schema(&["a", "b"], std::slice::from_ref(&dropped)),
        table_construction_schema(&["a", "b"], &[]),
        Migration {
            surviving_verts: ["a".to_owned(), "b".to_owned()].into(),
            ..Migration::default()
        },
        Table {
            rows: BTreeMap::from([
                (0, ("a".to_owned(), BTreeMap::new())),
                (1, ("b".to_owned(), BTreeMap::new())),
            ]),
            pairs: [(dropped, 0, 1)].into(),
        },
    )
}

fn merged_pair_construction() -> TableComplementConstruction {
    let first = SEdge::new("a", "b", "foreign-key", Some("first"));
    let second = SEdge::new("a", "b", "foreign-key", Some("second"));
    let joined = SEdge::new("a", "b", "foreign-key", Some("joined"));
    table_construction(
        "merged foreign-key origins",
        table_construction_schema(&["a", "b"], &[first.clone(), second.clone()]),
        table_construction_schema(&["a", "b"], std::slice::from_ref(&joined)),
        Migration {
            surviving_verts: ["a".to_owned(), "b".to_owned()].into(),
            surviving_edges: [joined.clone()].into(),
            edge_remap: [(first.clone(), joined.clone()), (second.clone(), joined)].into(),
            ..Migration::default()
        },
        Table {
            rows: BTreeMap::from([
                (0, ("a".to_owned(), BTreeMap::new())),
                (1, ("b".to_owned(), BTreeMap::new())),
            ]),
            pairs: [(first, 0, 1), (second, 0, 1)].into(),
        },
    )
}

fn merged_table_construction() -> TableComplementConstruction {
    table_construction(
        "merged table origins",
        table_construction_schema(&["a", "b"], &[]),
        table_construction_schema(&["t"], &[]),
        Migration {
            surviving_verts: ["t".to_owned()].into(),
            vertex_remap: [
                ("a".to_owned(), "t".to_owned()),
                ("b".to_owned(), "t".to_owned()),
            ]
            .into(),
            ..Migration::default()
        },
        Table {
            rows: BTreeMap::from([
                (0, ("a".to_owned(), BTreeMap::new())),
                (1, ("b".to_owned(), BTreeMap::new())),
            ]),
            pairs: BTreeSet::new(),
        },
    )
}

fn contracted_pair_construction() -> TableComplementConstruction {
    let left = SEdge::new("a", "m", "foreign-key", Some("left"));
    let right = SEdge::new("m", "b", "foreign-key", Some("right"));
    let contracted = SEdge::new("a", "b", "foreign-key", Some("contracted"));
    table_construction(
        "contracted foreign-key pair",
        table_construction_schema(&["a", "m", "b"], &[left.clone(), right.clone()]),
        table_construction_schema(&["a", "b"], std::slice::from_ref(&contracted)),
        Migration {
            surviving_verts: ["a".to_owned(), "b".to_owned()].into(),
            surviving_edges: [contracted.clone()].into(),
            resolver: [(("a".to_owned(), "b".to_owned()), contracted)].into(),
            ..Migration::default()
        },
        Table {
            rows: BTreeMap::from([
                (0, ("a".to_owned(), BTreeMap::new())),
                (1, ("m".to_owned(), BTreeMap::new())),
                (2, ("b".to_owned(), BTreeMap::new())),
            ]),
            pairs: [(left, 0, 1), (right, 1, 2)].into(),
        },
    )
}

/// Stream the seven named constructions whose union witnesses every table-complement
/// residue coordinate, table provenance and synthesized foreign-key pairs.
pub fn for_each_table_complement_construction(mut visit: impl FnMut(TableComplementConstruction)) {
    for construction in [
        dropped_table_construction(),
        dropped_column_construction(),
        swapped_columns_construction(),
        dropped_pair_construction(),
        merged_pair_construction(),
        merged_table_construction(),
        contracted_pair_construction(),
    ] {
        visit(construction);
    }
}

/// Exact cardinality of [`for_each_table_complement_construction`].
#[must_use]
pub const fn table_complement_construction_count_certificate() -> usize {
    7
}

/// A named refusal in the finite outside-domain certificate for table get.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableGetRefusalCase {
    /// An edge expands to a path, which one relational pair cannot encode.
    NotTableRepresentable,
    /// Graph survival and relational-functor survival disagree on a table.
    SurvivalRulesDisagree,
    /// A kept relation is mapped to no coherent target relation.
    IncoherentEdgeImage,
    /// Contracting through a hidden table finds no target relation.
    NoEdgeFound,
    /// Contracting through a hidden table finds two target relations.
    AmbiguousEdge,
    /// A contraction resolver names no coherent target relation.
    IncoherentPairImage,
    /// A source row names a table outside the relational boundary.
    NonConforming,
    /// A survival predicate refuses with a typed error.
    PredicateRefusal,
    /// A row transform refuses with a typed error.
    TransformRefusal,
}

impl TableGetRefusalCase {
    /// Every named refusal, in the order claimed by the law statement.
    pub const ALL: [Self; 9] = [
        Self::NotTableRepresentable,
        Self::SurvivalRulesDisagree,
        Self::IncoherentEdgeImage,
        Self::NoEdgeFound,
        Self::AmbiguousEdge,
        Self::IncoherentPairImage,
        Self::NonConforming,
        Self::PredicateRefusal,
        Self::TransformRefusal,
    ];

    /// Stable diagnostic name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::NotTableRepresentable => "NotTableRepresentable",
            Self::SurvivalRulesDisagree => "SurvivalRulesDisagree",
            Self::IncoherentEdgeImage => "IncoherentEdgeImage",
            Self::NoEdgeFound => "NoEdgeFound",
            Self::AmbiguousEdge => "AmbiguousEdge",
            Self::IncoherentPairImage => "IncoherentPairImage",
            Self::NonConforming => "NonConforming",
            Self::PredicateRefusal => "PredicateRefusal",
            Self::TransformRefusal => "TransformRefusal",
        }
    }

    /// Reference-owned schemas, migration and source for this refusal.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn fixture(self) -> TableGetRefusalFixture {
        let relation =
            |src: &str, tgt: &str, name: &str| SEdge::new(src, tgt, "foreign-key", Some(name));
        let table = |names: &[&str], edges: &[SEdge]| table_construction_schema(names, edges);
        match self {
            Self::NotTableRepresentable => {
                let source_schema = table(&["a", "b"], &[relation("a", "b", "ab")]);
                let target_schema = table(
                    &["a", "m", "b"],
                    &[relation("a", "m", "am"), relation("m", "b", "mb")],
                );
                TableGetRefusalFixture {
                    source_schema,
                    target_schema,
                    migration: Migration {
                        surviving_verts: ["a".to_owned(), "m".to_owned(), "b".to_owned()].into(),
                        expansion_path: BTreeMap::from([(
                            ("a".to_owned(), "b".to_owned()),
                            vec!["m".to_owned()],
                        )]),
                        ..Migration::default()
                    },
                    source: Table::default(),
                }
            }
            Self::SurvivalRulesDisagree => TableGetRefusalFixture {
                source_schema: table(&["a", "b"], &[]),
                target_schema: table(&["b"], &[]),
                migration: Migration {
                    surviving_verts: ["b".to_owned()].into(),
                    vertex_remap: [("a".to_owned(), "b".to_owned())].into(),
                    ..Migration::default()
                },
                source: Table::default(),
            },
            Self::IncoherentEdgeImage => {
                let source_edge = relation("a", "b", "source");
                let target_edge = relation("a", "b", "target");
                let incoherent = relation("a", "b", "absent");
                TableGetRefusalFixture {
                    source_schema: table(&["a", "b"], std::slice::from_ref(&source_edge)),
                    target_schema: table(&["a", "b"], &[target_edge]),
                    migration: Migration {
                        surviving_verts: ["a".to_owned(), "b".to_owned()].into(),
                        edge_remap: [(source_edge, incoherent)].into(),
                        ..Migration::default()
                    },
                    source: Table::default(),
                }
            }
            Self::NoEdgeFound | Self::AmbiguousEdge | Self::IncoherentPairImage => {
                let left = relation("a", "m", "left");
                let right = relation("m", "b", "right");
                let target_edges = match self {
                    Self::NoEdgeFound => Vec::new(),
                    Self::AmbiguousEdge => {
                        vec![relation("a", "b", "first"), relation("a", "b", "second")]
                    }
                    Self::IncoherentPairImage => vec![relation("a", "b", "only")],
                    _ => unreachable!("grouped contraction refusal"),
                };
                let resolver = (self == Self::IncoherentPairImage).then(|| {
                    (
                        ("a".to_owned(), "b".to_owned()),
                        relation("a", "b", "absent"),
                    )
                });
                TableGetRefusalFixture {
                    source_schema: table(&["a", "m", "b"], &[left.clone(), right.clone()]),
                    target_schema: table(&["a", "b"], &target_edges),
                    migration: Migration {
                        surviving_verts: ["a".to_owned(), "b".to_owned()].into(),
                        resolver: resolver.into_iter().collect(),
                        ..Migration::default()
                    },
                    source: Table {
                        rows: [
                            (0, ("a".to_owned(), BTreeMap::new())),
                            (1, ("m".to_owned(), BTreeMap::new())),
                            (2, ("b".to_owned(), BTreeMap::new())),
                        ]
                        .into(),
                        pairs: [(left, 0, 1), (right, 1, 2)].into(),
                    },
                }
            }
            Self::NonConforming => TableGetRefusalFixture {
                source_schema: table(&["a"], &[]),
                target_schema: table(&["a"], &[]),
                migration: Migration {
                    surviving_verts: ["a".to_owned()].into(),
                    ..Migration::default()
                },
                source: Table {
                    rows: [(0, ("outside".to_owned(), BTreeMap::new()))].into(),
                    pairs: BTreeSet::new(),
                },
            },
            Self::PredicateRefusal | Self::TransformRefusal => {
                let source_schema = writer_schema(&["x"]);
                TableGetRefusalFixture {
                    target_schema: source_schema.clone(),
                    migration: Migration {
                        surviving_verts: source_schema.vertices.keys().cloned().collect(),
                        surviving_edges: source_schema.edges.clone(),
                        conditional: (self == Self::PredicateRefusal)
                            .then(|| "t".to_owned())
                            .into_iter()
                            .collect(),
                        transformed: (self == Self::TransformRefusal)
                            .then(|| "t".to_owned())
                            .into_iter()
                            .collect(),
                        output_fields: (self == Self::TransformRefusal)
                            .then(|| ("t".to_owned(), vec!["x".to_owned()]))
                            .into_iter()
                            .collect(),
                        ..Migration::default()
                    },
                    source_schema,
                    source: Table {
                        rows: [(
                            0,
                            (
                                "t".to_owned(),
                                BTreeMap::from([("x".to_owned(), Value::Int(1))]),
                            ),
                        )]
                        .into(),
                        pairs: BTreeSet::new(),
                    },
                }
            }
        }
    }
}

/// Reference-owned data for one table-get refusal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableGetRefusalFixture {
    /// Source schema.
    pub source_schema: Schema,
    /// Target schema.
    pub target_schema: Schema,
    /// Structural migration and reference value-layer markers.
    pub migration: Migration,
    /// Source table used when the refusal occurs during evaluation.
    pub source: Table,
}

/// Stream every named outside-domain table-get refusal.
pub fn for_each_table_get_refusal(mut visit: impl FnMut(TableGetRefusalCase)) {
    for case in TableGetRefusalCase::ALL {
        visit(case);
    }
}

/// Exact number of named outside-domain table-get refusals.
#[must_use]
pub const fn table_get_refusal_count_certificate() -> usize {
    TableGetRefusalCase::ALL.len()
}

/// Stream every expressible table fixture in the exact bounded lens alphabet.
pub fn for_each_table_fixture(mut visit: impl FnMut(TableFixture)) {
    for columns in 0..=TABLE_FIXTURE_BOUND {
        for retained in 0..power(2, columns) {
            for rows in 0..=TABLE_FIXTURE_BOUND {
                let assignments = power(7, rows * columns);
                for mut code in 0..assignments {
                    let mut source = Table::default();
                    for row in 0..rows {
                        let mut cells = BTreeMap::new();
                        for column in 0..columns {
                            if let Some(value) = table_cell_alphabet()[code % 7].clone() {
                                cells.insert(format!("c{column}"), value);
                            }
                            code /= 7;
                        }
                        source
                            .rows
                            .insert(bounded_id(row), ("row".to_owned(), cells));
                    }
                    visit(TableFixture {
                        columns,
                        retained,
                        source,
                    });
                }
            }
        }
    }
}

/// Exact number of sources in the bounded two-table relational carrier.
pub const RELATIONAL_TABLE_SOURCE_COUNT: usize = 1_831;

/// Stream every source in the bounded two-table relational carrier.
///
/// Tables `a` and `b` each have two reserved ids. Every subset of those ids
/// is present; every present row's scalar cell is absent, zero, or one; and
/// every subset of the possible `a.ab -> b` relation pairs is present.
pub fn for_each_relational_table_source(mut visit: impl FnMut(Table)) {
    const A_IDS: [u32; 2] = [0, 1];
    const B_IDS: [u32; 2] = [2, 3];

    for a_mask in 0_u8..4 {
        let a_ids: Vec<u32> = A_IDS
            .into_iter()
            .enumerate()
            .filter_map(|(bit, id)| (a_mask & (1 << bit) != 0).then_some(id))
            .collect();
        for b_mask in 0_u8..4 {
            let b_ids: Vec<u32> = B_IDS
                .into_iter()
                .enumerate()
                .filter_map(|(bit, id)| (b_mask & (1 << bit) != 0).then_some(id))
                .collect();
            let row_count = a_ids.len() + b_ids.len();
            for mut cell_code in 0..power(3, row_count) {
                let mut base = Table::default();
                for (table, ids, column) in [("a", &a_ids, "x"), ("b", &b_ids, "y")] {
                    for id in ids {
                        let mut cells = BTreeMap::new();
                        match cell_code % 3 {
                            0 => {}
                            1 => {
                                cells.insert(column.to_owned(), Value::Int(0));
                            }
                            2 => {
                                cells.insert(column.to_owned(), Value::Int(1));
                            }
                            _ => unreachable!("the cell alphabet has size three"),
                        }
                        cell_code /= 3;
                        base.rows.insert(*id, (table.to_owned(), cells));
                    }
                }
                let pairs: Vec<(u32, u32)> = a_ids
                    .iter()
                    .flat_map(|source| b_ids.iter().map(move |target| (*source, *target)))
                    .collect();
                for pair_mask in 0..power(2, pairs.len()) {
                    let mut source = base.clone();
                    for (bit, &(source_id, target_id)) in pairs.iter().enumerate() {
                        if pair_mask & (1 << bit) != 0 {
                            source.pairs.insert((
                                SEdge::new("a", "b", "relation", Some("ab")),
                                source_id,
                                target_id,
                            ));
                        }
                    }
                    visit(source);
                }
            }
        }
    }
}

const fn relational_choose_two(selected: usize) -> usize {
    match selected {
        0 | 2 => 1,
        1 => 2,
        _ => 0,
    }
}

/// Derive the relational carrier size independently as
/// `sum C(2,a) C(2,b) 3^(a+b) 2^(a*b)`.
#[must_use]
pub const fn relational_table_source_count_certificate() -> usize {
    let mut count = 0;
    let mut a = 0;
    while a <= 2 {
        let mut b = 0;
        while b <= 2 {
            count += relational_choose_two(a)
                * relational_choose_two(b)
                * power(3, a + b)
                * power(2, a * b);
            b += 1;
        }
        a += 1;
    }
    count
}

/// Independent closed-form counts for every `(columns, rows)` cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableFixtureCounts {
    /// Source assignments indexed by `[columns][rows]`.
    pub sources_by_columns_and_rows: [[usize; 3]; 3],
    /// Projection lenses indexed by `columns`.
    pub lenses_by_columns: [usize; 3],
    /// Projection-lens/source cases indexed by `[columns][rows]`.
    pub by_columns_and_rows: [[usize; 3]; 3],
    /// Sums for zero, one and two columns.
    pub by_columns: [usize; 3],
    /// Sum of all nine cells.
    pub total: usize,
}

/// Derive table case counts from `2^columns * 7^(columns*rows)`, independently
/// of [`for_each_table_fixture`].
#[must_use]
pub const fn table_fixture_count_certificate() -> TableFixtureCounts {
    let mut sources = [[0; 3]; 3];
    let mut cases = [[0; 3]; 3];
    let mut lenses = [0; 3];
    let mut columns_totals = [0; 3];
    let mut total = 0;
    let mut columns = 0;
    while columns <= TABLE_FIXTURE_BOUND {
        lenses[columns] = power(2, columns);
        let mut rows = 0;
        while rows <= TABLE_FIXTURE_BOUND {
            let source_count = power(7, columns * rows);
            let count = lenses[columns] * source_count;
            sources[columns][rows] = source_count;
            cases[columns][rows] = count;
            columns_totals[columns] += count;
            total += count;
            rows += 1;
        }
        columns += 1;
    }
    TableFixtureCounts {
        sources_by_columns_and_rows: sources,
        lenses_by_columns: lenses,
        by_columns_and_rows: cases,
        by_columns: columns_totals,
        total,
    }
}

/// One case in the complete finite certificate for the table-complement law.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TableComplementLawCase {
    /// One projection-lens/source case from the broad table carrier.
    Fixture(TableFixture),
    /// The nine serialized complement fields appear in their canonical order.
    FieldOrder,
    /// One named construction isolating a complement coordinate.
    Construction(Box<TableComplementConstruction>),
    /// One named outside-domain refusal.
    Refusal(TableGetRefusalCase),
}

/// Stream the broad table carrier, the canonical field-order witness, the
/// seven coordinate-isolating constructions and every named refusal.
pub fn for_each_table_complement_law_case(mut visit: impl FnMut(TableComplementLawCase)) {
    for_each_table_fixture(|fixture| visit(TableComplementLawCase::Fixture(fixture)));
    visit(TableComplementLawCase::FieldOrder);
    for_each_table_complement_construction(|construction| {
        visit(TableComplementLawCase::Construction(Box::new(construction)));
    });
    for_each_table_get_refusal(|case| visit(TableComplementLawCase::Refusal(case)));
}

/// Exact number of cases in [`for_each_table_complement_law_case`].
#[must_use]
pub const fn table_complement_law_count_certificate() -> usize {
    table_fixture_count_certificate().total
        + 1
        + table_complement_construction_count_certificate()
        + table_get_refusal_count_certificate()
}

fn table_fixture_view(fixture: &TableFixture) -> Table {
    let mut view = fixture.source.clone();
    for (_, cells) in view.rows.values_mut() {
        cells.retain(|column, _| {
            column
                .strip_prefix('c')
                .and_then(|suffix| suffix.parse::<usize>().ok())
                .is_some_and(|index| fixture.retained & (1 << index) != 0)
        });
    }
    view
}

/// One projection-lens get/put observation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableFixturePutCase {
    /// Lens and source fixture.
    pub fixture: TableFixture,
    /// Unedited view or one member of its Single-Step Basis.
    pub view: Table,
}

/// One concrete edit in the last-writer carrier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableWriterEditCase {
    /// Writer mapping and source values.
    pub fixture: WriterFixture,
    /// Edited target column.
    pub target: &'static str,
    /// Replacement value.
    pub edit: i64,
}

/// The five relation-pair observations needed by the table put theorem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TablePairPutCase {
    /// Insert a pair whose only possible source would be a contraction.
    InsertContracted,
    /// Put an unedited synthesized pair.
    SynthesizedUnedited,
    /// Remove a synthesized pair.
    SynthesizedRemoved,
    /// Put an unedited pair with one direct and one contracted origin.
    TwoOriginUnedited,
    /// Remove a pair with one direct and one contracted origin.
    TwoOriginRemoved,
}

/// A named refusal required by the table-put domain theorem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TablePutRefusalCase {
    /// A complement stamped by another lens is rejected before restoration.
    Identity,
    /// Reusing a row id reserved by a dropped row is rejected.
    IdCollision,
    /// An inserted row with several source-table preimages is rejected.
    AmbiguousReverseAnchor,
    /// An edit through a transform without a valid inverse is rejected.
    TransformNotInvertible,
}

impl TablePutRefusalCase {
    /// Every named table-put refusal, in theorem order.
    pub const ALL: [Self; 4] = [
        Self::Identity,
        Self::IdCollision,
        Self::AmbiguousReverseAnchor,
        Self::TransformNotInvertible,
    ];

    /// Stable diagnostic name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Identity => "Identity",
            Self::IdCollision => "IdCollision",
            Self::AmbiguousReverseAnchor => "AmbiguousReverseAnchor",
            Self::TransformNotInvertible => "TransformNotInvertible",
        }
    }
}

/// Stream every named refusal required by the table-put domain theorem.
pub fn for_each_table_put_refusal(mut visit: impl FnMut(TablePutRefusalCase)) {
    for case in TablePutRefusalCase::ALL {
        visit(case);
    }
}

/// Exact number of named table-put refusals.
#[must_use]
pub const fn table_put_refusal_count_certificate() -> usize {
    TablePutRefusalCase::ALL.len()
}

impl TablePairPutCase {
    /// Every relation-pair observation in theorem order.
    pub const ALL: [Self; 5] = [
        Self::InsertContracted,
        Self::SynthesizedUnedited,
        Self::SynthesizedRemoved,
        Self::TwoOriginUnedited,
        Self::TwoOriginRemoved,
    ];

    /// Whether the source has the contracted `a -> m -> b` chain.
    #[must_use]
    pub const fn has_chain(self) -> bool {
        !matches!(self, Self::InsertContracted)
    }

    /// Whether the source also has the direct `a -> b` pair.
    #[must_use]
    pub const fn has_direct(self) -> bool {
        matches!(self, Self::TwoOriginUnedited | Self::TwoOriginRemoved)
    }

    /// Whether the edited view contains the target pair.
    #[must_use]
    pub const fn view_has_pair(self) -> bool {
        matches!(
            self,
            Self::InsertContracted | Self::SynthesizedUnedited | Self::TwoOriginUnedited
        )
    }

    /// Reference-owned schemas, migration and source for this observation.
    #[must_use]
    pub fn fixture(self) -> TablePairPutFixture {
        let left = SEdge::new("a", "m", "foreign-key", Some("left"));
        let right = SEdge::new("m", "b", "foreign-key", Some("right"));
        let direct = SEdge::new("a", "b", "foreign-key", Some("direct"));
        let image = SEdge::new("a", "b", "foreign-key", Some("image"));
        let mut source_edges = vec![left.clone(), right.clone()];
        if self.has_direct() {
            source_edges.push(direct.clone());
        }
        let mut pairs = BTreeSet::new();
        if self.has_chain() {
            pairs.extend([(left, 0, 1), (right, 1, 2)]);
        }
        if self.has_direct() {
            pairs.insert((direct.clone(), 0, 2));
        }
        TablePairPutFixture {
            source_schema: table_construction_schema(&["a", "m", "b"], &source_edges),
            target_schema: table_construction_schema(&["a", "b"], std::slice::from_ref(&image)),
            migration: Migration {
                surviving_verts: ["a".to_owned(), "b".to_owned()].into(),
                surviving_edges: self
                    .has_direct()
                    .then(|| direct.clone())
                    .into_iter()
                    .collect(),
                edge_remap: self
                    .has_direct()
                    .then(|| (direct, image.clone()))
                    .into_iter()
                    .collect(),
                resolver: BTreeMap::from([(("a".to_owned(), "b".to_owned()), image.clone())]),
                ..Migration::default()
            },
            source: Table {
                rows: [
                    (0, ("a".to_owned(), BTreeMap::new())),
                    (1, ("m".to_owned(), BTreeMap::new())),
                    (2, ("b".to_owned(), BTreeMap::new())),
                ]
                .into(),
                pairs,
            },
            image,
        }
    }
}

/// Reference-owned data for one relation-pair put observation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TablePairPutFixture {
    /// Source schema.
    pub source_schema: Schema,
    /// Target schema.
    pub target_schema: Schema,
    /// Migration that keeps the direct edge when present and contracts the chain.
    pub migration: Migration,
    /// Source table.
    pub source: Table,
    /// Target relation label.
    pub image: SEdge,
}

/// One case in the complete finite certificate for table get and put.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TableGetPutLawCase {
    /// One unedited or one-step-edited projection-lens view.
    Fixture(TableFixturePutCase),
    /// One last-writer edit.
    Writer(TableWriterEditCase),
    /// One edit to a target-only derived column.
    Derived(DerivedWriterFixture),
    /// One synthesized or two-origin relation-pair observation.
    Pair(TablePairPutCase),
    /// One named identity or put-domain refusal.
    Refusal(TablePutRefusalCase),
}

/// Stream every projection observation, every writer edit, both target-only
/// derived-column edits, all relation-pair observations and every named
/// identity or put-domain refusal.
pub fn for_each_table_get_put_law_case(mut visit: impl FnMut(TableGetPutLawCase)) {
    for_each_table_fixture(|fixture| {
        let view = table_fixture_view(&fixture);
        visit(TableGetPutLawCase::Fixture(TableFixturePutCase {
            fixture: fixture.clone(),
            view: view.clone(),
        }));
        let columns: Vec<String> = (0..fixture.columns)
            .filter(|column| fixture.retained & (1 << column) != 0)
            .map(|column| format!("c{column}"))
            .collect();
        for edited in table_view_edits(&view, &columns, &[]) {
            visit(TableGetPutLawCase::Fixture(TableFixturePutCase {
                fixture: fixture.clone(),
                view: edited,
            }));
        }
    });
    for_each_writer_fixture(|fixture| {
        for target in fixture.target_columns() {
            for edit in WRITER_EDITS {
                visit(TableGetPutLawCase::Writer(TableWriterEditCase {
                    fixture: fixture.clone(),
                    target,
                    edit,
                }));
            }
        }
    });
    for_each_derived_writer_fixture(|fixture| visit(TableGetPutLawCase::Derived(fixture)));
    for case in TablePairPutCase::ALL {
        visit(TableGetPutLawCase::Pair(case));
    }
    for_each_table_put_refusal(|case| visit(TableGetPutLawCase::Refusal(case)));
}

/// Independently derive the number of projection get/put observations.
///
/// For `c` columns, `r` rows and a retained-column mask with `k` bits, each
/// source assignment contributes one unedited view, `6*r*k` cell edits, `r`
/// row deletions and one row insertion. The sum ranges over all masks.
#[must_use]
pub const fn table_fixture_get_put_count_certificate() -> usize {
    let mut total = 0;
    let mut columns = 0;
    while columns <= TABLE_FIXTURE_BOUND {
        let mut rows = 0;
        while rows <= TABLE_FIXTURE_BOUND {
            let assignments = power(7, columns * rows);
            let mut retained = 0;
            while retained < power(2, columns) {
                let kept = retained.count_ones() as usize;
                total += assignments * (2 + rows + 6 * rows * kept);
                retained += 1;
            }
            rows += 1;
        }
        columns += 1;
    }
    total
}

/// Exact number of relation-pair observations.
#[must_use]
pub const fn table_pair_put_count_certificate() -> usize {
    TablePairPutCase::ALL.len()
}

/// Exact number of observations in [`for_each_table_get_put_law_case`].
#[must_use]
pub const fn table_get_put_law_count_certificate() -> usize {
    table_fixture_get_put_count_certificate()
        + writer_count_certificate().2
        + derived_writer_count_certificate()
        + table_pair_put_count_certificate()
        + table_put_refusal_count_certificate()
}

/// One of the two exact finite Delta-fragment fixtures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeltaFragmentFixture {
    /// `a -> b`, with only `a` visible.
    DropTarget,
    /// `a -visible-> c -hidden-> b`, with `a`, `c` and `visible` visible.
    VisibleThenHidden,
}

impl DeltaFragmentFixture {
    /// The source schema of this exact fixture.
    #[must_use]
    pub fn source_schema(self) -> Schema {
        match self {
            Self::DropTarget => Schema::default()
                .vertex("a", "record")
                .vertex("b", "record")
                .edge("a", "b", "rel", Some("b")),
            Self::VisibleThenHidden => Schema::default()
                .vertex("a", "record")
                .vertex("b", "record")
                .vertex("c", "record")
                .edge("a", "c", "rel", Some("visible"))
                .edge("c", "b", "rel", Some("hidden")),
        }
    }

    /// The target schema of this exact fixture.
    #[must_use]
    pub fn target_schema(self) -> Schema {
        match self {
            Self::DropTarget => Schema::default().vertex("a", "record"),
            Self::VisibleThenHidden => Schema::default()
                .vertex("a", "record")
                .vertex("c", "record")
                .edge("a", "c", "rel", Some("visible")),
        }
    }

    /// The monic deletion migration of this exact fixture.
    #[must_use]
    pub fn migration(self) -> Migration {
        let target = self.target_schema();
        let surviving_verts = target.vertices.keys().cloned().collect();
        Migration {
            surviving_verts,
            surviving_edges: target.edges,
            ..Migration::default()
        }
    }
}

#[derive(Clone, Copy)]
struct DeltaFragmentEdge {
    src: usize,
    tgt: usize,
    name: &'static str,
}

const DROP_TARGET_ANCHORS: [&str; 2] = ["a", "b"];
const DROP_TARGET_EDGES: [DeltaFragmentEdge; 1] = [DeltaFragmentEdge {
    src: 0,
    tgt: 1,
    name: "b",
}];
const VISIBLE_HIDDEN_ANCHORS: [&str; 3] = ["a", "b", "c"];
const VISIBLE_HIDDEN_EDGES: [DeltaFragmentEdge; 2] = [
    DeltaFragmentEdge {
        src: 0,
        tgt: 2,
        name: "visible",
    },
    DeltaFragmentEdge {
        src: 2,
        tgt: 1,
        name: "hidden",
    },
];

const fn delta_fragment_carrier(
    fixture: DeltaFragmentFixture,
) -> (&'static [&'static str], &'static [DeltaFragmentEdge]) {
    match fixture {
        DeltaFragmentFixture::DropTarget => (&DROP_TARGET_ANCHORS, &DROP_TARGET_EDGES),
        DeltaFragmentFixture::VisibleThenHidden => (&VISIBLE_HIDDEN_ANCHORS, &VISIBLE_HIDDEN_EDGES),
    }
}

fn delta_fragment_keeps_anchor(fixture: DeltaFragmentFixture, anchor: &str) -> bool {
    match fixture {
        DeltaFragmentFixture::DropTarget => anchor == "a",
        DeltaFragmentFixture::VisibleThenHidden => matches!(anchor, "a" | "c"),
    }
}

fn delta_fragment_keeps_edge(fixture: DeltaFragmentFixture, edge: &SEdge) -> bool {
    fixture == DeltaFragmentFixture::VisibleThenHidden
        && *edge == SEdge::new("a", "c", "rel", Some("visible"))
}

fn for_each_delta_fragment_source_of(fixture: DeltaFragmentFixture, mut visit: impl FnMut(&Graph)) {
    let (anchors, edges) = delta_fragment_carrier(fixture);
    for nodes in 0..=3 {
        for mut assignment in 0..power(anchors.len(), nodes) {
            let mut source = Graph::default();
            let mut node_anchors = Vec::with_capacity(nodes);
            for id in 0..nodes {
                let anchor = anchors[assignment % anchors.len()];
                assignment /= anchors.len();
                node_anchors.push(anchor);
                let id = bounded_id(id);
                source.nodes.insert(id, Node::new(id, anchor));
            }
            let mut candidates = Vec::new();
            for src in 0..nodes {
                for tgt in 0..nodes {
                    for (edge_index, edge) in edges.iter().enumerate() {
                        if anchors[edge.src] == node_anchors[src]
                            && anchors[edge.tgt] == node_anchors[tgt]
                        {
                            candidates.push((src, tgt, edge_index));
                        }
                    }
                }
            }
            for mask in 0..power(2, candidates.len()) {
                if mask.count_ones() > 3 {
                    continue;
                }
                let mut graph = source.clone();
                for (index, &(src, tgt, edge_index)) in candidates.iter().enumerate() {
                    if mask & (1 << index) == 0 {
                        continue;
                    }
                    let edge = edges[edge_index];
                    graph.edges.insert(
                        bounded_id(index),
                        GEdge {
                            src: bounded_id(src),
                            tgt: bounded_id(tgt),
                            label: SEdge::new(
                                anchors[edge.src],
                                anchors[edge.tgt],
                                "rel",
                                Some(edge.name),
                            ),
                            position: None,
                        },
                    );
                }
                visit(&graph);
            }
        }
    }
}

fn delta_fragment_restrict(fixture: DeltaFragmentFixture, source: &Graph) -> Graph {
    let mut view = Graph::default();
    for (id, node) in &source.nodes {
        if delta_fragment_keeps_anchor(fixture, &node.anchor) {
            view.nodes.insert(*id, node.clone());
        }
    }
    for (id, edge) in &source.edges {
        if view.nodes.contains_key(&edge.src)
            && view.nodes.contains_key(&edge.tgt)
            && delta_fragment_keeps_edge(fixture, &edge.label)
        {
            view.edges.insert(*id, edge.clone());
        }
    }
    view
}

fn for_each_subinstance(graph: &Graph, mut visit: impl FnMut(&Graph)) {
    let nodes: Vec<_> = graph.nodes.iter().collect();
    let edges: Vec<_> = graph.edges.iter().collect();
    for node_mask in 0..power(2, nodes.len()) {
        let mut base = Graph::default();
        for (index, (id, node)) in nodes.iter().enumerate() {
            if node_mask & (1 << index) != 0 {
                base.nodes.insert(**id, (*node).clone());
            }
        }
        let eligible: Vec<_> = edges
            .iter()
            .filter(|(_, edge)| {
                base.nodes.contains_key(&edge.src) && base.nodes.contains_key(&edge.tgt)
            })
            .collect();
        for edge_mask in 0..power(2, eligible.len()) {
            let mut subinstance = base.clone();
            for (index, (id, edge)) in eligible.iter().enumerate() {
                if edge_mask & (1 << index) != 0 {
                    subinstance.edges.insert(**id, (*edge).clone());
                }
            }
            visit(&subinstance);
        }
    }
}

/// Stream the exact 133 Delta-fragment source graphs.
pub fn for_each_delta_fragment_source(mut visit: impl FnMut(DeltaFragmentFixture, &Graph)) {
    for fixture in [
        DeltaFragmentFixture::DropTarget,
        DeltaFragmentFixture::VisibleThenHidden,
    ] {
        for_each_delta_fragment_source_of(fixture, |source| visit(fixture, source));
    }
}

/// Stream every source and deletion-only edited view of the Delta-fragment carrier.
pub fn for_each_delta_fragment_deletion_edit(
    mut visit: impl FnMut(DeltaFragmentFixture, &Graph, &Graph),
) {
    for_each_delta_fragment_source(|fixture, source| {
        let view = delta_fragment_restrict(fixture, source);
        for_each_subinstance(&view, |edited_view| visit(fixture, source, edited_view));
    });
}

/// Stream every Delta-fragment source/deletion-edit/source-subinstance probe.
pub fn for_each_delta_fragment_source_subinstance_probe(
    mut visit: impl FnMut(DeltaFragmentFixture, &Graph, &Graph, &Graph),
) {
    for_each_delta_fragment_deletion_edit(|fixture, source, edited_view| {
        for_each_subinstance(source, |candidate| {
            visit(fixture, source, edited_view, candidate);
        });
    });
}

/// Independent counts for the two exact Delta-fragment fixtures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeltaFragmentCounts {
    /// Source graphs, by fixture order.
    pub sources: [usize; 2],
    /// Deletion-only edited views, by fixture order.
    pub deletion_edits: [usize; 2],
    /// Source-subinstance probes, by fixture order.
    pub source_subinstance_probes: [usize; 2],
}

const fn certificate_anchor(fixture: DeltaFragmentFixture, word: usize, node: usize) -> usize {
    let alphabet = match fixture {
        DeltaFragmentFixture::DropTarget => 2,
        DeltaFragmentFixture::VisibleThenHidden => 3,
    };
    (word / power(alphabet, node)) % alphabet
}

fn certificate_edge_at(
    fixture: DeltaFragmentFixture,
    word: usize,
    nodes: usize,
    wanted: usize,
) -> Option<(usize, usize, bool)> {
    let mut found = 0;
    for src in 0..nodes {
        for tgt in 0..nodes {
            let src_anchor = certificate_anchor(fixture, word, src);
            let tgt_anchor = certificate_anchor(fixture, word, tgt);
            let possibilities: &[(usize, usize, bool)] = match fixture {
                DeltaFragmentFixture::DropTarget => &[(0, 1, false)],
                DeltaFragmentFixture::VisibleThenHidden => &[(0, 2, true), (2, 1, false)],
            };
            for &(expected_src, expected_tgt, visible) in possibilities {
                if src_anchor == expected_src && tgt_anchor == expected_tgt {
                    if found == wanted {
                        return Some((src, tgt, visible));
                    }
                    found += 1;
                }
            }
        }
    }
    None
}

fn certificate_edge_count(fixture: DeltaFragmentFixture, word: usize, nodes: usize) -> usize {
    let mut count = 0;
    while certificate_edge_at(fixture, word, nodes, count).is_some() {
        count += 1;
    }
    count
}

fn certificate_subinstance_count(
    fixture: DeltaFragmentFixture,
    word: usize,
    nodes: usize,
    selected_edges: usize,
    allowed_nodes: usize,
    visible_edges_only: bool,
) -> usize {
    let edge_count = certificate_edge_count(fixture, word, nodes);
    let mut count = 0;
    for kept_nodes in 0..power(2, nodes) {
        if kept_nodes & !allowed_nodes != 0 {
            continue;
        }
        let eligible_edges = (0..edge_count)
            .filter(|edge| selected_edges & (1 << edge) != 0)
            .filter(|edge| {
                let Some((src, tgt, visible)) = certificate_edge_at(fixture, word, nodes, *edge)
                else {
                    return false;
                };
                (!visible_edges_only || visible)
                    && kept_nodes & (1 << src) != 0
                    && kept_nodes & (1 << tgt) != 0
            })
            .count();
        count += power(2, eligible_edges);
    }
    count
}

fn delta_fragment_counts_for(fixture: DeltaFragmentFixture) -> (usize, usize, usize) {
    let anchor_count = match fixture {
        DeltaFragmentFixture::DropTarget => 2,
        DeltaFragmentFixture::VisibleThenHidden => 3,
    };
    let mut sources = 0;
    let mut edits = 0;
    let mut probes = 0;
    for nodes in 0..=3 {
        for word in 0..power(anchor_count, nodes) {
            let edge_count = certificate_edge_count(fixture, word, nodes);
            for edge_mask in 0..power(2, edge_count) {
                if edge_mask.count_ones() > 3 {
                    continue;
                }
                sources += 1;
                let visible_nodes = (0..nodes).fold(0, |mask, node| {
                    let anchor = certificate_anchor(fixture, word, node);
                    let visible = match fixture {
                        DeltaFragmentFixture::DropTarget => anchor == 0,
                        DeltaFragmentFixture::VisibleThenHidden => matches!(anchor, 0 | 2),
                    };
                    if visible { mask | (1 << node) } else { mask }
                });
                let source_subinstances = certificate_subinstance_count(
                    fixture,
                    word,
                    nodes,
                    edge_mask,
                    power(2, nodes) - 1,
                    false,
                );
                let deletion_edits = certificate_subinstance_count(
                    fixture,
                    word,
                    nodes,
                    edge_mask,
                    visible_nodes,
                    true,
                );
                edits += deletion_edits;
                probes += deletion_edits * source_subinstances;
            }
        }
    }
    (sources, edits, probes)
}

/// Derive the Delta-fragment counts from anchor assignments, edge-subset masks and the
/// endpoint-closed subinstance formula, without constructing a [`Graph`] or
/// invoking the streamed enumerators.
#[must_use]
pub fn delta_fragment_count_certificate() -> DeltaFragmentCounts {
    let first = delta_fragment_counts_for(DeltaFragmentFixture::DropTarget);
    let second = delta_fragment_counts_for(DeltaFragmentFixture::VisibleThenHidden);
    DeltaFragmentCounts {
        sources: [first.0, second.0],
        deletion_edits: [first.1, second.1],
        source_subinstance_probes: [first.2, second.2],
    }
}

/// Number of endpoint states in the closed path-contract subcarrier.
///
/// This reuses the two-state source/view alphabet of [`PartialLens`]. It
/// does not select production graph or tree schemas.
pub const PATH_CONTRACT_ENDPOINTS: usize = PARTIAL_LENS_SOURCES;

/// Maximum word length in the closed path-contract subcarrier.
pub const PATH_CONTRACT_MAX_LENGTH: usize = 3;

/// Atomic behaviours in the closed two-state path-contract subcarrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PathContractKind {
    /// Preserve the state.
    Identity,
    /// Exchange zero and one.
    Toggle,
    /// Return zero and retain the source state in the complement.
    Clear,
}

impl PathContractKind {
    /// Contract order of the three behaviours.
    pub const ALL: [Self; 3] = [Self::Identity, Self::Toggle, Self::Clear];

    const fn ordinal(self) -> usize {
        match self {
            Self::Identity => 0,
            Self::Toggle => 1,
            Self::Clear => 2,
        }
    }

    /// Execute get over the two-state carrier. Complement `2` is the
    /// complement-free marker already present in the three-state alphabet.
    #[must_use]
    pub const fn get(self, source: usize) -> (usize, usize) {
        match self {
            Self::Identity => (source, 2),
            Self::Toggle => (1 - source, 2),
            Self::Clear => (0, source),
        }
    }

    /// Execute put over the exact three-state complement alphabet.
    #[must_use]
    pub const fn put(self, view: usize, complement: usize) -> Option<usize> {
        if view >= PARTIAL_LENS_VIEWS || complement >= PARTIAL_LENS_COMPLEMENTS {
            return None;
        }
        match self {
            Self::Identity => {
                if complement == 2 {
                    Some(view)
                } else {
                    None
                }
            }
            Self::Toggle => {
                if complement == 2 {
                    Some(1 - view)
                } else {
                    None
                }
            }
            Self::Clear => {
                if complement < 2 {
                    Some(complement)
                } else {
                    None
                }
            }
        }
    }

    /// Exact composition when the result is represented by this closed
    /// atomic behaviour alphabet.
    ///
    /// # Errors
    ///
    /// `Clear` followed by `Toggle` is constant one, which is deliberately
    /// absent from the fixed alphabet. The sequence must therefore remain
    /// explicit.
    pub const fn fuse(self, next: Self) -> Result<Self, PathContractFusionObstruction> {
        match (self, next) {
            (Self::Identity, right) => Ok(right),
            (left, Self::Identity) => Ok(left),
            (Self::Toggle, Self::Toggle) => Ok(Self::Identity),
            (Self::Toggle | Self::Clear, Self::Clear) => Ok(Self::Clear),
            (Self::Clear, Self::Toggle) => {
                Err(PathContractFusionObstruction::ConstantOneOutsideAlphabet)
            }
        }
    }
}

/// Independently computed premise results for one proposed scalar fusion.
///
/// This is deliberately not a complete L-lenses-6 certificate. The scalar carrier
/// exercises migration/value compatibility nonvacuously; five structural
/// premises have empty alphabets and the context premise is supplied by the
/// caller. [`path_contract_fusion_coverage`] records that limitation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathContractFusionPremises {
    values: [bool; 8],
    context_applicable: bool,
}

impl PathContractFusionPremises {
    /// Result for the premise at its L-lenses-6 contract ordinal.
    ///
    /// Ordinals are contraction, migration, edge image, empty plans, value
    /// layer, resolver, keep/drop compilation, and context.
    #[must_use]
    pub const fn holds(&self, ordinal: usize) -> bool {
        self.values[ordinal]
    }

    /// Whether the boundary-context premise applies.
    #[must_use]
    pub const fn context_applicable(&self) -> bool {
        self.context_applicable
    }
}

/// Nonvacuity ledger for the scalar fusion-premise subcarrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathContractFusionCoverage {
    /// Independently evaluated observations by premise ordinal.
    pub observations: [usize; 8],
}

impl PathContractFusionCoverage {
    /// Whether a premise has at least one independently evaluated witness.
    #[must_use]
    pub const fn nonvacuous(&self, ordinal: usize) -> bool {
        self.observations[ordinal] != 0
    }
}

/// Evaluate a proposed fusion independently of [`PathContractKind::fuse`].
///
/// The operation check exhausts both source states and both possible edited
/// views. Structural premises evaluate true only because this explicitly
/// scalar carrier has no graph paths, edges, restrict plans, or fan resolvers;
/// they are not counted as witnesses for the full L-lenses-6 claim.
#[must_use]
pub fn path_contract_fusion_premises(
    first: PathContractKind,
    second: PathContractKind,
    fused: PathContractKind,
    context_compiles: Option<bool>,
) -> PathContractFusionPremises {
    // These cardinalities are part of the scalar carrier definition above,
    // not conclusions drawn from the proposed fused atom.
    const CONTRACTED_PATHS: usize = 0;
    const EDGE_IMAGE_DISAGREEMENTS: usize = 0;
    const RESTRICT_PLAN_STEPS: usize = 0;
    const FAN_RESOLVERS: usize = 0;
    const NON_KEEP_DROP_FATES: usize = 0;

    let mut migrations_compose = true;
    let mut value_layers_compatible = true;
    for source in 0..PARTIAL_LENS_SOURCES {
        let (middle, first_complement) = first.get(source);
        let (sequential_view, second_complement) = second.get(middle);
        let (fused_view, fused_complement) = fused.get(source);
        migrations_compose &= sequential_view == fused_view;
        for edited_view in 0..PARTIAL_LENS_VIEWS {
            let sequential_put = second
                .put(edited_view, second_complement)
                .and_then(|middle_source| first.put(middle_source, first_complement));
            let fused_put = fused.put(edited_view, fused_complement);
            value_layers_compatible &= sequential_put == fused_put;
        }
    }
    PathContractFusionPremises {
        values: [
            CONTRACTED_PATHS == 0,
            migrations_compose,
            EDGE_IMAGE_DISAGREEMENTS == 0,
            RESTRICT_PLAN_STEPS == 0,
            value_layers_compatible,
            FAN_RESOLVERS == 0,
            NON_KEEP_DROP_FATES == 0,
            context_compiles.unwrap_or(true),
        ],
        context_applicable: context_compiles.is_some(),
    }
}

/// Exact nonvacuity ledger for [`path_contract_fusion_premises`].
///
/// Only migration composition and value-layer compatibility are exercised on
/// nonempty alphabets. Thus this subcarrier cannot discharge the full bounded lens
/// fusion obligation by itself.
#[must_use]
pub const fn path_contract_fusion_coverage() -> PathContractFusionCoverage {
    PathContractFusionCoverage {
        observations: [
            0,
            PARTIAL_LENS_SOURCES,
            0,
            0,
            PARTIAL_LENS_SOURCES * PARTIAL_LENS_VIEWS,
            0,
            0,
            0,
        ],
    }
}

fn derive_path_contract_fusion(
    condition: FusionCondition,
    inputs: &FusionInputs<'_, PathContractKind>,
) -> bool {
    let context = inputs.context().map(|bytes| bytes == [1]);
    path_contract_fusion_premises(
        *inputs.left().stage().payload(),
        *inputs.right().stage().payload(),
        *inputs.payload(),
        context,
    )
    .holds(condition.ordinal())
}

/// Trusted bounded semantics used to derive scalar fusion evidence.
///
/// The returned value is opaque. Its constructor is unavailable outside the
/// crate, so a caller cannot substitute an all-true premise function.
#[must_use]
pub const fn path_contract_fusion_semantics() -> FusionSemantics<PathContractKind> {
    FusionSemantics::trusted(derive_path_contract_fusion)
}

/// Independent exact domain oracle for [`PathContractKind::put`].
#[must_use]
pub const fn path_contract_put_domain(
    kind: PathContractKind,
    view: usize,
    complement: usize,
) -> bool {
    if view >= PARTIAL_LENS_VIEWS || complement >= PARTIAL_LENS_COMPLEMENTS {
        return false;
    }
    match kind {
        PathContractKind::Identity | PathContractKind::Toggle => complement == 2,
        PathContractKind::Clear => complement < 2,
    }
}

/// Typed reason the closed contract algebra cannot fuse an atomic pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathContractFusionObstruction {
    /// `Clear ; Toggle` is constant one, not an atomic behaviour in this
    /// explicitly fixed subcarrier.
    ConstantOneOutsideAlphabet,
}

/// One typed atomic arrow in the path-contract subcarrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PathContractStage {
    /// Source endpoint.
    pub source: usize,
    /// Target endpoint.
    pub target: usize,
    /// Two-state behaviour.
    pub kind: PathContractKind,
}

/// One composable word in the exact path-contract subcarrier.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PathContractWord {
    /// Source of the empty word or first stage.
    pub source: usize,
    /// Composable atomic stages.
    pub stages: Vec<PathContractStage>,
}

fn path_contract_byte(value: usize) -> u8 {
    let Ok(byte) = u8::try_from(value) else {
        unreachable!("the closed path-contract carrier fits in one byte")
    };
    byte
}

impl PathContractWord {
    /// Target endpoint after every stage.
    #[must_use]
    pub fn target(&self) -> usize {
        self.stages.last().map_or(self.source, |stage| stage.target)
    }

    /// Ordinal within words of this exact length.
    #[must_use]
    pub fn ordinal(&self) -> usize {
        let radix = PATH_CONTRACT_ENDPOINTS * PathContractKind::ALL.len();
        let mut place = 1;
        let mut digits = 0;
        for stage in &self.stages {
            let digit = stage.kind.ordinal() * PATH_CONTRACT_ENDPOINTS + stage.target;
            digits += digit * place;
            place *= radix;
        }
        self.source * place + digits
    }

    /// Canonical injective byte word used only by the finite enumerator.
    #[must_use]
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(2 + self.stages.len() * 2);
        bytes.push(path_contract_byte(self.stages.len()));
        bytes.push(path_contract_byte(self.source));
        for stage in &self.stages {
            bytes.push(path_contract_byte(stage.kind.ordinal()));
            bytes.push(path_contract_byte(stage.target));
        }
        bytes
    }
}

/// Count words of one length from `2 * (3 * 2)^length`.
#[must_use]
pub const fn path_contract_count(length: usize) -> usize {
    PATH_CONTRACT_ENDPOINTS
        * power(
            PathContractKind::ALL.len() * PATH_CONTRACT_ENDPOINTS,
            length,
        )
}

/// Independent counts for lengths zero through three and their sum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathContractCounts {
    /// Counts by word length.
    pub by_length: [usize; PATH_CONTRACT_MAX_LENGTH + 1],
    /// Total number of typed words.
    pub total: usize,
}

/// Derive exact path counts without constructing a path.
#[must_use]
pub const fn path_contract_count_certificate() -> PathContractCounts {
    let mut by_length = [0; PATH_CONTRACT_MAX_LENGTH + 1];
    let mut total = 0;
    let mut length = 0;
    while length <= PATH_CONTRACT_MAX_LENGTH {
        by_length[length] = path_contract_count(length);
        total += by_length[length];
        length += 1;
    }
    PathContractCounts { by_length, total }
}

/// Decode one length-local ordinal into a typed composable word.
#[must_use]
pub fn path_contract_word(length: usize, ordinal: usize) -> Option<PathContractWord> {
    if length > PATH_CONTRACT_MAX_LENGTH || ordinal >= path_contract_count(length) {
        return None;
    }
    let radix = PATH_CONTRACT_ENDPOINTS * PathContractKind::ALL.len();
    let word_radix = power(radix, length);
    let source = ordinal / word_radix;
    let mut code = ordinal % word_radix;
    let mut current = source;
    let mut stages = Vec::with_capacity(length);
    for _ in 0..length {
        let digit = code % radix;
        code /= radix;
        let target = digit % PATH_CONTRACT_ENDPOINTS;
        let kind = PathContractKind::ALL[digit / PATH_CONTRACT_ENDPOINTS];
        stages.push(PathContractStage {
            source: current,
            target,
            kind,
        });
        current = target;
    }
    Some(PathContractWord { source, stages })
}

/// Stream every path-contract word through length three in
/// `(length, ordinal)` order.
pub fn for_each_path_contract_word(mut visit: impl FnMut(usize, usize, PathContractWord)) {
    for length in 0..=PATH_CONTRACT_MAX_LENGTH {
        for ordinal in 0..path_contract_count(length) {
            let Some(word) = path_contract_word(length, ordinal) else {
                unreachable!("ordinal is inside the certified length-local bound")
            };
            visit(length, ordinal, word);
        }
    }
}

/// Five-gate classification of one atomic behaviour and source state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathContractLawClass {
    /// Truth values in `GetPut`, `PutGet`, Totality, `PutTwice`, Congruence order.
    pub gates: [bool; 5],
}

/// Classify one atom with a one-element Single-Step Basis: the other view.
#[must_use]
pub const fn path_contract_law_class(
    kind: PathContractKind,
    source: usize,
) -> PathContractLawClass {
    let (view, complement) = kind.get(source);
    let edited = 1 - view;
    let get_put = match kind.put(view, complement) {
        Some(restored) => restored == source,
        None => false,
    };
    let restored = kind.put(edited, complement);
    let put_get = match restored {
        Some(next_source) => kind.get(next_source).0 == edited,
        None => false,
    };
    let put_twice = match restored {
        Some(next_source) => {
            let next_complement = kind.get(next_source).1;
            match kind.put(edited, next_complement) {
                Some(repeated) => repeated == next_source,
                None => false,
            }
        }
        None => false,
    };
    PathContractLawClass {
        gates: [
            get_put,
            put_get,
            restored.is_some(),
            put_twice,
            restored.is_some(),
        ],
    }
}

/// Independently derived aggregate for all twelve typed atoms and both
/// source states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathContractLawCounts {
    /// Typed atoms (`2 * 2 * 3`).
    pub stages: usize,
    /// Atom/source cases.
    pub source_cases: usize,
    /// SSB cases (one alternate view per source case).
    pub basis_cases: usize,
    /// Passing cases by gate order.
    pub gates: [usize; 5],
    /// Cases passing all five gates.
    pub all_five: usize,
}

/// Closed-form law counts, independent of the streamed evaluator.
#[must_use]
pub const fn path_contract_law_count_certificate() -> PathContractLawCounts {
    let stages = PATH_CONTRACT_ENDPOINTS * PATH_CONTRACT_ENDPOINTS * PathContractKind::ALL.len();
    let source_cases = stages * PARTIAL_LENS_SOURCES;
    let strict_put_get =
        PATH_CONTRACT_ENDPOINTS * PATH_CONTRACT_ENDPOINTS * 2 * PARTIAL_LENS_SOURCES;
    PathContractLawCounts {
        stages,
        source_cases,
        basis_cases: source_cases,
        gates: [
            source_cases,
            strict_put_get,
            source_cases,
            source_cases,
            source_cases,
        ],
        all_five: strict_put_get,
    }
}

/// Every finite alphabet of the bounded lens carrier is fixed.
pub const BOUNDED_LENS_SCOPE_COMPLETE: bool = true;

/// Dynamic execution waits until the reference and production tests
/// reproduce the independent count certificate.
pub const BOUNDED_LENS_DYNAMIC_VERIFICATION_STATUS: &str = "dynamic execution waits until the reference and production tests reproduce the independent count certificate";

/// Vertex names of the bounded lens schema alphabet.
pub const BOUNDED_LENS_VERTICES: [&str; 2] = ["a", "b"];
/// Kind of every bounded lens schema vertex.
pub const BOUNDED_LENS_VERTEX_KIND: &str = "obj";
/// Kind of every bounded lens schema edge.
pub const BOUNDED_LENS_EDGE_KIND: &str = "prop";
/// Name of every bounded lens schema edge.
pub const BOUNDED_LENS_EDGE_NAME: &str = "e";
/// Most edges of a bounded lens schema.
pub const BOUNDED_LENS_MAX_SCHEMA_EDGES: usize = 2;
/// Most nodes of a bounded lens state.
pub const BOUNDED_LENS_MAX_NODES: usize = 3;
/// Most edges of a bounded lens graph state.
pub const BOUNDED_LENS_MAX_EDGES: usize = 3;
/// Most edges of a bounded lens fan state.
pub const BOUNDED_LENS_MAX_FAN_EDGES: usize = 2;
/// The one value a bounded lens node may hold (or hold none).
pub const BOUNDED_LENS_VALUE: Value = Value::Int(0);
/// The one field key of the bounded lens edit alphabet.
pub const BOUNDED_LENS_FIELD: &str = "f";

/// The bounded lens schema edge from `src` to `tgt`.
#[must_use]
pub fn bounded_lens_edge(src: &str, tgt: &str) -> SEdge {
    SEdge::new(
        src,
        tgt,
        BOUNDED_LENS_EDGE_KIND,
        Some(BOUNDED_LENS_EDGE_NAME),
    )
}

/// The bounded lens schema on `vertices` with `edges` given as vertex pairs.
#[must_use]
pub fn bounded_lens_schema(vertices: &[&str], edges: &[(&str, &str)]) -> Schema {
    let mut schema = Schema::default();
    for vertex in vertices {
        schema = schema.vertex(vertex, BOUNDED_LENS_VERTEX_KIND);
    }
    for (src, tgt) in edges {
        schema.edges.insert(bounded_lens_edge(src, tgt));
    }
    schema
}

/// Every schema of the bounded lens alphabet.
///
/// Each subset of `{a, b}` is taken as vertices, with each set of at most
/// two of its ordered vertex pairs as edges, in ascending vertex-subset mask
/// and then edge-subset order.
#[must_use]
pub fn sigma2_schemas() -> Vec<Schema> {
    let mut out = Vec::new();
    for mask in 0..power(2, BOUNDED_LENS_VERTICES.len()) {
        let vertices: Vec<&str> = BOUNDED_LENS_VERTICES
            .iter()
            .enumerate()
            .filter(|(index, _)| mask & (1 << index) != 0)
            .map(|(_, vertex)| *vertex)
            .collect();
        let pairs: Vec<(&str, &str)> = vertices
            .iter()
            .flat_map(|src| vertices.iter().map(move |tgt| (*src, *tgt)))
            .collect();
        for edges in super::subsets(&pairs, BOUNDED_LENS_MAX_SCHEMA_EDGES) {
            out.push(bounded_lens_schema(&vertices, &edges));
        }
    }
    out
}

/// Independent count of [`sigma2_schemas`]:
/// `sum_{V subset of {a,b}} sum_{j <= 2} C(|V|^2, j)`.
#[must_use]
pub fn sigma2_count() -> usize {
    let mut total = 0;
    for size in 0..=BOUNDED_LENS_VERTICES.len() {
        let subsets =
            usize::try_from(super::choose(2, u64::try_from(size).unwrap_or(0))).unwrap_or(0);
        let pairs = u64::try_from(size * size).unwrap_or(0);
        let edge_sets: u64 = (0..=2).map(|j| super::choose(pairs, j)).sum();
        total += subsets * usize::try_from(edge_sets).unwrap_or(0);
    }
    total
}

fn bounded_lens_node(id: usize, anchor: &str, valued: bool) -> Node {
    let node = Node::new(bounded_id(id), anchor);
    if valued {
        node.with_value(BOUNDED_LENS_VALUE)
    } else {
        node
    }
}

/// The typed edge candidates over nodes anchored at `anchors`: each
/// `(src, tgt, label)` whose label is a schema edge from the source node's
/// anchor to the target node's, in ascending source, target and label.
fn typed_candidates(schema: &Schema, anchors: &[&str]) -> Vec<(usize, usize, SEdge)> {
    let mut out = Vec::new();
    for (src, src_anchor) in anchors.iter().enumerate() {
        for (tgt, tgt_anchor) in anchors.iter().enumerate() {
            for label in &schema.edges {
                if label.src == *src_anchor && label.tgt == *tgt_anchor {
                    out.push((src, tgt, label.clone()));
                }
            }
        }
    }
    out
}

/// Every bounded lens graph state over `schema`.
///
/// The states have nodes `0..n-1` (`n <= 3`) anchored
/// at the schema's vertices, each with no value or [`BOUNDED_LENS_VALUE`], and edges
/// `0..m-1` (`m <= 3`), each one of the typed candidates (parallel edges,
/// self-loops and two-cycles included). Labelled and unpruned.
#[must_use]
pub fn bounded_lens_graph_states(schema: &Schema) -> Vec<Graph> {
    graph_states_up_to(schema, BOUNDED_LENS_MAX_NODES, BOUNDED_LENS_MAX_EDGES)
}

/// Every graph state over `schema` with at most `max_nodes` nodes and
/// `max_edges` edges.
///
/// The states have nodes `0..n-1` anchored at the schema's vertices, each
/// with no value or [`BOUNDED_LENS_VALUE`], and edges `0..m-1`, each one of
/// the typed candidates (parallel edges, self-loops and two-cycles
/// included), in ascending node count, anchor code, value mask, edge count
/// and edge code. Labelled and unpruned.
#[must_use]
pub fn graph_states_up_to(schema: &Schema, max_nodes: usize, max_edges: usize) -> Vec<Graph> {
    let vertices: Vec<&str> = schema.vertices.keys().map(String::as_str).collect();
    let mut out = Vec::new();
    for nodes in 0..=max_nodes {
        for mut anchor_code in 0..power(vertices.len(), nodes) {
            let anchors: Vec<&str> = (0..nodes)
                .map(|_| {
                    let anchor = vertices[anchor_code % vertices.len()];
                    anchor_code /= vertices.len();
                    anchor
                })
                .collect();
            let candidates = typed_candidates(schema, &anchors);
            for values in 0..power(2, nodes) {
                let mut base = Graph::default();
                for (id, anchor) in anchors.iter().enumerate() {
                    base.nodes.insert(
                        bounded_id(id),
                        bounded_lens_node(id, anchor, values & (1 << id) != 0),
                    );
                }
                for edges in 0..=max_edges {
                    for mut code in 0..power(candidates.len(), edges) {
                        let mut graph = base.clone();
                        for id in 0..edges {
                            let (src, tgt, label) = &candidates[code % candidates.len()];
                            code /= candidates.len();
                            graph.edges.insert(
                                bounded_id(id),
                                GEdge {
                                    src: bounded_id(*src),
                                    tgt: bounded_id(*tgt),
                                    label: label.clone(),
                                    position: None,
                                },
                            );
                        }
                        out.push(graph);
                    }
                }
            }
        }
    }
    out
}

/// Independent count of [`bounded_lens_graph_states`] by anchor multiplicities:
/// `sum_n sum_{k_a + k_b = n} n! / (k_a! k_b!) * 2^n * sum_{m <= 3} c^m`
/// with `c = sum_{(x, y) in E} k_x k_y`.
#[must_use]
pub fn bounded_lens_graph_state_count(schema: &Schema) -> usize {
    graph_state_count_up_to(schema, BOUNDED_LENS_MAX_NODES, BOUNDED_LENS_MAX_EDGES)
}

/// Independent count of [`graph_states_up_to`] by anchor multiplicities:
/// `sum_{n <= max_nodes} sum_{k} n! / prod k_v! * 2^n * sum_{m <= max_edges} c^m`
/// with `c = sum_{(x, y) in E} k_x k_y`.
#[must_use]
pub fn graph_state_count_up_to(schema: &Schema, max_nodes: usize, max_edges: usize) -> usize {
    let vertices: Vec<&String> = schema.vertices.keys().collect();
    let mut total = 0;
    for nodes in 0..=max_nodes {
        for split in multiplicities(vertices.len(), nodes) {
            let arrangements = multinomial(nodes, &split);
            let typed: usize = schema
                .edges
                .iter()
                .map(|edge| {
                    let index = |v: &str| vertices.iter().position(|x| x.as_str() == v);
                    match (index(&edge.src), index(&edge.tgt)) {
                        (Some(s), Some(t)) => split[s] * split[t],
                        _ => 0,
                    }
                })
                .sum();
            let edge_sets: usize = (0..=max_edges).map(|m| power(typed, m)).sum();
            total += arrangements * power(2, nodes) * edge_sets;
        }
    }
    total
}

/// Every bounded lens table state over `schema`.
///
/// The states have rows `0..n-1` (`n <= 3`) assigned to schema vertices,
/// each with either no cells or the single cell `f = 0`, and at most three
/// distinct typed relation pairs. Unlike the graph carrier, relation pairs
/// form a set, so a typed `(label, source row, target row)` occurs at most
/// once.
#[must_use]
pub fn bounded_lens_table_states(schema: &Schema) -> Vec<Table> {
    let vertices: Vec<&str> = schema.vertices.keys().map(String::as_str).collect();
    let mut out = Vec::new();
    for rows in 0..=BOUNDED_LENS_MAX_NODES {
        for mut anchor_code in 0..power(vertices.len(), rows) {
            let anchors: Vec<&str> = (0..rows)
                .map(|_| {
                    let anchor = vertices[anchor_code % vertices.len()];
                    anchor_code /= vertices.len();
                    anchor
                })
                .collect();
            let candidates = typed_candidates(schema, &anchors);
            for values in 0..power(2, rows) {
                let mut base = Table::default();
                for (id, anchor) in anchors.iter().enumerate() {
                    let cells = if values & (1 << id) != 0 {
                        BTreeMap::from([(BOUNDED_LENS_FIELD.to_owned(), BOUNDED_LENS_VALUE)])
                    } else {
                        BTreeMap::new()
                    };
                    base.rows
                        .insert(bounded_id(id), ((*anchor).to_owned(), cells));
                }
                for pairs in super::subsets(&candidates, BOUNDED_LENS_MAX_EDGES) {
                    let mut table = base.clone();
                    table.pairs.extend(
                        pairs
                            .into_iter()
                            .map(|(src, tgt, edge)| (edge, bounded_id(src), bounded_id(tgt))),
                    );
                    out.push(table);
                }
            }
        }
    }
    out
}

/// Independent count of [`bounded_lens_table_states`] by row-anchor multiplicities:
///
/// `sum_n sum_{k_1 + ... + k_v = n} multinomial(n; k) * 2^n`, multiplied by
/// `sum_{m <= 3} choose(c, m)`, where
/// `c = sum_{(x,y) in E} k_x k_y` is the number of distinct typed pairs.
#[must_use]
pub fn bounded_lens_table_state_count(schema: &Schema) -> usize {
    let vertices: Vec<&String> = schema.vertices.keys().collect();
    let mut total = 0;
    for rows in 0..=BOUNDED_LENS_MAX_NODES {
        for split in multiplicities(vertices.len(), rows) {
            let arrangements = multinomial(rows, &split);
            let typed: usize = schema
                .edges
                .iter()
                .map(|edge| {
                    let index = |v: &str| vertices.iter().position(|x| x.as_str() == v);
                    match (index(&edge.src), index(&edge.tgt)) {
                        (Some(src), Some(tgt)) => split[src] * split[tgt],
                        _ => 0,
                    }
                })
                .sum();
            let pair_sets: usize = (0..=BOUNDED_LENS_MAX_EDGES.min(typed))
                .map(|pairs| choose_usize(typed, pairs))
                .sum();
            total += arrangements * power(2, rows) * pair_sets;
        }
    }
    total
}

fn choose_usize(n: usize, k: usize) -> usize {
    if k > n {
        return 0;
    }
    let k = k.min(n - k);
    (0..k).fold(1, |coefficient, offset| {
        coefficient * (n - offset) / (offset + 1)
    })
}

/// Every vector of `parts` naturals summing to `total`.
fn multiplicities(parts: usize, total: usize) -> Vec<Vec<usize>> {
    if parts == 0 {
        return if total == 0 {
            vec![Vec::new()]
        } else {
            Vec::new()
        };
    }
    let mut out = Vec::new();
    for first in 0..=total {
        for mut rest in multiplicities(parts - 1, total - first) {
            rest.insert(0, first);
            out.push(rest);
        }
    }
    out
}

const fn factorial(n: usize) -> usize {
    let mut result = 1;
    let mut k = 2;
    while k <= n {
        result *= k;
        k += 1;
    }
    result
}

fn multinomial(total: usize, split: &[usize]) -> usize {
    split
        .iter()
        .fold(factorial(total), |acc, part| acc / factorial(*part))
}

/// Every bounded lens tree state over `schema`.
///
/// The states are the ordered rooted trees on nodes
/// `0..n-1` (`1 <= n <= 3`) with every root, every sibling order, every
/// anchoring in the schema's vertices, every value choice and, for each arc,
/// every schema edge from the parent's anchor to the child's. Arcs are listed
/// by ascending parent and, within one parent, in sibling order. No fans.
#[must_use]
pub fn bounded_lens_tree_states(schema: &Schema) -> Vec<Tree> {
    let vertices: Vec<&str> = schema.vertices.keys().map(String::as_str).collect();
    let mut out = Vec::new();
    for nodes in 1..=BOUNDED_LENS_MAX_NODES {
        for shape in plane_trees(nodes) {
            for mut anchor_code in 0..power(vertices.len(), nodes) {
                let anchors: Vec<&str> = (0..nodes)
                    .map(|_| {
                        let anchor = vertices[anchor_code % vertices.len()];
                        anchor_code /= vertices.len();
                        anchor
                    })
                    .collect();
                let labels: Vec<Vec<SEdge>> = shape
                    .arcs
                    .iter()
                    .map(|(parent, child)| {
                        schema
                            .edges
                            .iter()
                            .filter(|edge| {
                                edge.src == anchors[*parent] && edge.tgt == anchors[*child]
                            })
                            .cloned()
                            .collect()
                    })
                    .collect();
                let label_choices: usize = labels.iter().map(Vec::len).product();
                for mut label_code in 0..label_choices {
                    let mut arcs = Vec::new();
                    for ((parent, child), choices) in shape.arcs.iter().zip(&labels) {
                        arcs.push((
                            bounded_id(*parent),
                            bounded_id(*child),
                            choices[label_code % choices.len()].clone(),
                        ));
                        label_code /= choices.len();
                    }
                    for values in 0..power(2, nodes) {
                        let mut tree = Tree {
                            nodes: BTreeMap::new(),
                            arcs: arcs.clone(),
                            fans: Vec::new(),
                            root: bounded_id(shape.root),
                        };
                        for (id, anchor) in anchors.iter().enumerate() {
                            tree.nodes.insert(
                                bounded_id(id),
                                bounded_lens_node(id, anchor, values & (1 << id) != 0),
                            );
                        }
                        out.push(tree);
                    }
                }
            }
        }
    }
    out
}

/// A labelled plane rooted tree: a root and its arcs, listed by ascending
/// parent and, within one parent, in sibling order.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PlaneTree {
    root: usize,
    arcs: Vec<(usize, usize)>,
}

/// Every labelled plane rooted tree on `0..n-1`.
fn plane_trees(nodes: usize) -> Vec<PlaneTree> {
    let mut out = Vec::new();
    for root in 0..nodes {
        let others: Vec<usize> = (0..nodes).filter(|node| *node != root).collect();
        for mut code in 0..power(nodes, others.len()) {
            let parent: BTreeMap<usize, usize> = others
                .iter()
                .map(|child| {
                    let p = code % nodes;
                    code /= nodes;
                    (*child, p)
                })
                .collect();
            let reaches_root = |start: usize| {
                let mut at = start;
                for _ in 0..nodes {
                    if at == root {
                        return true;
                    }
                    at = parent[&at];
                }
                at == root
            };
            if others
                .iter()
                .any(|child| parent[child] == *child || !reaches_root(*child))
            {
                continue;
            }
            let children: Vec<Vec<usize>> = (0..nodes)
                .map(|p| others.iter().copied().filter(|c| parent[c] == p).collect())
                .collect();
            for orders in sibling_orders(&children) {
                let arcs = orders
                    .iter()
                    .enumerate()
                    .flat_map(|(p, kids)| kids.iter().map(move |c| (p, *c)))
                    .collect();
                out.push(PlaneTree { root, arcs });
            }
        }
    }
    out
}

/// Every choice of a permutation of each parent's children.
fn sibling_orders(children: &[Vec<usize>]) -> Vec<Vec<Vec<usize>>> {
    let mut out = vec![Vec::new()];
    for kids in children {
        let mut next = Vec::new();
        for prefix in &out {
            for order in permutations(kids) {
                let mut extended: Vec<Vec<usize>> = prefix.clone();
                extended.push(order);
                next.push(extended);
            }
        }
        out = next;
    }
    out
}

fn permutations(items: &[usize]) -> Vec<Vec<usize>> {
    if items.is_empty() {
        return vec![Vec::new()];
    }
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let mut rest = items.to_vec();
        rest.remove(index);
        for mut tail in permutations(&rest) {
            tail.insert(0, *item);
            out.push(tail);
        }
    }
    out
}

/// Independent count of [`bounded_lens_tree_states`] by tree shape.
///
/// With `w(x, y)`
/// the number of schema edges from `x` to `y`:
/// `2 |V| + 2 * 4 sum w(x,y) + 8 (6 sum w(x,y) w(y,z) + 6 sum w(x,y) w(x,z))`
/// (one node; root and child; a path; a root with two ordered children,
/// over every labelling of the nodes).
#[must_use]
pub fn bounded_lens_tree_state_count(schema: &Schema) -> usize {
    let vertices: Vec<&String> = schema.vertices.keys().collect();
    let w = |x: &str, y: &str| {
        schema
            .edges
            .iter()
            .filter(|edge| edge.src == x && edge.tgt == y)
            .count()
    };
    let mut pairs = 0;
    let mut paths = 0;
    let mut cherries = 0;
    for x in &vertices {
        for y in &vertices {
            pairs += w(x, y);
            for z in &vertices {
                paths += w(x, y) * w(y, z);
                cherries += w(x, y) * w(x, z);
            }
        }
    }
    2 * vertices.len() + 2 * 4 * pairs + 8 * (6 * paths + 6 * cherries)
}

/// The fan schema: vertices `a`, `b` and the hyper-edge `h` of kind `fan`
/// with signature `{p -> a, l -> b}` and parent label `p`.
#[must_use]
pub fn bounded_lens_fan_schema() -> Schema {
    let mut schema = bounded_lens_schema(&["a", "b"], &[]);
    schema.hyper_edges.insert(
        "h".to_owned(),
        crate::schema::HyperEdge {
            kind: "fan".to_owned(),
            signature: BTreeMap::from([
                ("l".to_owned(), "b".to_owned()),
                ("p".to_owned(), "a".to_owned()),
            ]),
            parent_label: "p".to_owned(),
        },
    );
    schema
}

/// The two reserved fan labels of the fan states: the parent edge of `h`
/// into `a`, and the child edge `l` of `h` into `b`.
#[must_use]
pub fn bounded_lens_fan_labels() -> [SEdge; 2] {
    [
        SEdge::new("h", "a", crate::restrict::HYPER_PARENT, Some("p")),
        SEdge::new("h", "b", crate::restrict::HYPER_LABEL, Some("l")),
    ]
}

/// Every bounded lens fan state.
///
/// The states have nodes `0..n-1` (`n <= 3`) anchored at `a`, `b` or
/// `h` (an `h` node has the hyper-edge shape), no values, and edges
/// `0..m-1` (`m <= 2`) with any endpoints and either fan label: every
/// well-formed one-child fan and every malformed fan of the bound.
#[must_use]
pub fn bounded_lens_fan_states() -> Vec<Graph> {
    let anchors = ["a", "b", "h"];
    let labels = bounded_lens_fan_labels();
    let mut out = Vec::new();
    for nodes in 0..=BOUNDED_LENS_MAX_NODES {
        for mut code in 0..power(anchors.len(), nodes) {
            let mut base = Graph::default();
            for id in 0..nodes {
                let anchor = anchors[code % anchors.len()];
                code /= anchors.len();
                let mut node = Node::new(bounded_id(id), anchor);
                if anchor == "h" {
                    node.shape = NodeShape::HyperEdge;
                }
                base.nodes.insert(bounded_id(id), node);
            }
            let choices = nodes * nodes * labels.len();
            for edges in 0..=BOUNDED_LENS_MAX_FAN_EDGES {
                for mut edge_code in 0..power(choices, edges) {
                    let mut graph = base.clone();
                    for id in 0..edges {
                        let choice = edge_code % choices;
                        edge_code /= choices;
                        graph.edges.insert(
                            bounded_id(id),
                            GEdge {
                                src: bounded_id(choice / (nodes * labels.len())),
                                tgt: bounded_id((choice / labels.len()) % nodes),
                                label: labels[choice % labels.len()].clone(),
                                position: None,
                            },
                        );
                    }
                    out.push(graph);
                }
            }
        }
    }
    out
}

/// Independent count of [`bounded_lens_fan_states`]:
/// `sum_{n <= 3} 3^n sum_{m <= 2} (2 n^2)^m`.
#[must_use]
pub const fn bounded_lens_fan_state_count() -> usize {
    let mut total = 0;
    let mut n = 0;
    while n <= BOUNDED_LENS_MAX_NODES {
        let mut edge_sets = 0;
        let mut m = 0;
        while m <= BOUNDED_LENS_MAX_FAN_EDGES {
            edge_sets += power(2 * n * n, m);
            m += 1;
        }
        total += power(3, n) * edge_sets;
        n += 1;
    }
    total
}

/// The value layer of a bounded lens stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundedLensLayer {
    /// No survival predicate and no transform.
    None,
    /// The survival predicate `false` on vertex `a`.
    SurvivalFalse,
    /// The transform adding field [`BOUNDED_LENS_FIELD`] with [`BOUNDED_LENS_VALUE`] on `a`.
    AddField,
    /// The transform dropping field [`BOUNDED_LENS_FIELD`] on `a`.
    DropField,
    /// The invertible transform reading [`BOUNDED_LENS_FIELD`] on `a`.
    ReadField,
    /// The op-term assignment computing [`BOUNDED_LENS_FIELD`] on `a`.
    OpTerm,
}

/// One atomic stage of the bounded lens stage alphabet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundedLensStage {
    /// Stable stage name.
    pub name: String,
    /// Source schema.
    pub source: Schema,
    /// Target schema.
    pub target: Schema,
    /// Migration.
    pub migration: Migration,
    /// Value layer.
    pub layer: BoundedLensLayer,
}

fn identity_migration(schema: &Schema) -> Migration {
    Migration {
        surviving_verts: schema.vertices.keys().cloned().collect(),
        surviving_edges: schema.edges.clone(),
        ..Migration::default()
    }
}

fn stage(
    name: &str,
    source: Schema,
    target: Schema,
    migration: Migration,
    layer: BoundedLensLayer,
) -> BoundedLensStage {
    BoundedLensStage {
        name: name.to_owned(),
        source,
        target,
        migration,
        layer,
    }
}

/// The 31 atomic stages of the bounded lens stage alphabet.
///
/// These are the identity on every schema of [`sigma2_schemas`] (16) and on
/// [`bounded_lens_fan_schema`], then `P`, `D`, `R`, `W`, `C`, `X`, `H`, `Q`, `T`,
/// `DropF`, `ReadF`, `Op`, `Ext` and `B`.
#[must_use]
pub fn bounded_lens_stages() -> Vec<BoundedLensStage> {
    let mut out: Vec<BoundedLensStage> = sigma2_schemas()
        .into_iter()
        .enumerate()
        .map(|(index, schema)| {
            let migration = identity_migration(&schema);
            stage(
                &format!("Id{index}"),
                schema.clone(),
                schema,
                migration,
                BoundedLensLayer::None,
            )
        })
        .collect();
    let fan = bounded_lens_fan_schema();
    out.push(stage(
        "Id_h",
        fan.clone(),
        fan.clone(),
        identity_migration(&fan),
        BoundedLensLayer::None,
    ));
    out.extend(bounded_lens_structural_stages());
    let ab = bounded_lens_schema(&["a", "b"], &[("a", "b")]);
    let a = bounded_lens_schema(&["a"], &[]);
    let bare = bounded_lens_schema(&["a", "b"], &[]);
    let mut retarget = identity_migration(&fan);
    retarget.hyper_resolver.insert(
        ("h".to_owned(), ["l".to_owned()].into()),
        ("h".to_owned(), [("l".to_owned(), "l".to_owned())].into()),
    );
    out.push(stage(
        "H",
        fan.clone(),
        fan,
        retarget,
        BoundedLensLayer::None,
    ));
    out.extend(value_layer_stages(&a));
    let bare_identity = identity_migration(&bare);
    out.push(stage(
        "Ext",
        bare,
        ab.clone(),
        bare_identity,
        BoundedLensLayer::None,
    ));
    let mut incoherent = identity_migration(&ab);
    incoherent
        .edge_remap
        .insert(bounded_lens_edge("a", "b"), bounded_lens_edge("b", "a"));
    out.push(stage(
        "B",
        ab.clone(),
        ab,
        incoherent,
        BoundedLensLayer::None,
    ));
    out
}

/// The five value-layer stages on the one-vertex schema `a`: `Q`, `T`,
/// `DropF`, `ReadF` and `Op`, in that order.
fn value_layer_stages(a: &Schema) -> Vec<BoundedLensStage> {
    let mut out = Vec::new();
    let mut predicate = identity_migration(a);
    predicate.conditional.insert("a".to_owned());
    out.push(stage(
        "Q",
        a.clone(),
        a.clone(),
        predicate,
        BoundedLensLayer::SurvivalFalse,
    ));
    let mut transform = identity_migration(a);
    transform.transformed.insert("a".to_owned());
    transform
        .output_fields
        .insert("a".to_owned(), vec![BOUNDED_LENS_FIELD.to_owned()]);
    out.push(stage(
        "T",
        a.clone(),
        a.clone(),
        transform,
        BoundedLensLayer::AddField,
    ));
    let mut drop_field = identity_migration(a);
    drop_field.transformed.insert("a".to_owned());
    out.push(stage(
        "DropF",
        a.clone(),
        a.clone(),
        drop_field,
        BoundedLensLayer::DropField,
    ));
    let mut read_field = identity_migration(a);
    read_field.transformed.insert("a".to_owned());
    read_field
        .output_fields
        .insert("a".to_owned(), vec![BOUNDED_LENS_FIELD.to_owned()]);
    out.push(stage(
        "ReadF",
        a.clone(),
        a.clone(),
        read_field,
        BoundedLensLayer::ReadField,
    ));
    let mut op_term = identity_migration(a);
    op_term.transformed.insert("a".to_owned());
    op_term
        .output_fields
        .insert("a".to_owned(), vec![BOUNDED_LENS_FIELD.to_owned()]);
    out.push(stage(
        "Op",
        a.clone(),
        a.clone(),
        op_term,
        BoundedLensLayer::OpTerm,
    ));
    out
}

/// A separate transform carrier whose field is a declared integer attribute.
///
/// These five stages do not change the original stage alphabet: identity,
/// default insertion, deletion, invertible read, and constant computation.
#[must_use]
pub fn declared_transform_stages() -> Vec<BoundedLensStage> {
    let schema = Schema::default()
        .vertex("a", "obj")
        .vertex("value", "int")
        .edge("a", "value", "prop", Some(BOUNDED_LENS_FIELD));
    [
        ("DeclaredId", BoundedLensLayer::None),
        ("DeclaredDefault", BoundedLensLayer::AddField),
        ("DeclaredDrop", BoundedLensLayer::DropField),
        ("DeclaredRead", BoundedLensLayer::ReadField),
        ("DeclaredCompute", BoundedLensLayer::OpTerm),
    ]
    .into_iter()
    .map(|(name, layer)| {
        let mut migration = identity_migration(&schema);
        if layer != BoundedLensLayer::None {
            migration.transformed.insert("a".to_owned());
        }
        if matches!(
            layer,
            BoundedLensLayer::AddField | BoundedLensLayer::ReadField | BoundedLensLayer::OpTerm
        ) {
            migration
                .output_fields
                .insert("a".to_owned(), vec![BOUNDED_LENS_FIELD.to_owned()]);
        }
        stage(name, schema.clone(), schema.clone(), migration, layer)
    })
    .collect()
}

/// All sources with zero through two labelled object nodes and one field
/// independently absent, zero, or one at each node.
#[must_use]
pub fn declared_transform_graphs() -> Vec<Graph> {
    let mut out = Vec::new();
    for count in 0_u8..=2 {
        for mut code in 0..power(3, usize::from(count)) {
            let mut graph = Graph::default();
            for id in 0..count {
                let mut node = Node::new(u32::from(id), "a");
                if code % 3 != 0 {
                    node.fields.insert(
                        BOUNDED_LENS_FIELD.to_owned(),
                        Value::Int(i64::from(code % 3 != 1)),
                    );
                }
                code /= 3;
                graph.nodes.insert(node.id, node);
            }
            out.push(graph);
        }
    }
    out
}

/// The three one-root trees of the declared-field carrier.
#[must_use]
pub fn declared_transform_trees() -> Vec<Tree> {
    declared_transform_graphs()
        .into_iter()
        .filter(|graph| graph.nodes.len() == 1)
        .map(|graph| Tree {
            root: 0,
            nodes: graph.nodes,
            arcs: Vec::new(),
            fans: Vec::new(),
        })
        .collect()
}

/// The thirteen row sets of the declared-field carrier.
#[must_use]
pub fn declared_transform_tables() -> Vec<Table> {
    declared_transform_graphs()
        .into_iter()
        .map(|graph| Table {
            rows: graph
                .nodes
                .into_iter()
                .map(|(id, node)| (id, (node.anchor, node.fields)))
                .collect(),
            pairs: BTreeSet::new(),
        })
        .collect()
}

/// Independent cardinalities of the additional declared-field carrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeclaredTransformCounts {
    /// Atomic operations, including identity.
    pub stages: usize,
    /// Source cardinalities for graph, tree, and table respectively.
    pub sources: [usize; 3],
    /// Stage/source observations for the three shapes.
    pub atomic_cases: usize,
    /// Composable words of lengths one, two, and three.
    pub words: usize,
    /// Word/source observations for the three shapes.
    pub path_cases: usize,
}

/// Arithmetic independent of the carrier enumerators.
#[must_use]
pub const fn declared_transform_count_certificate() -> DeclaredTransformCounts {
    let finite_maps = 1 + 3 + 3 * 3;
    let sources = finite_maps + 3 + finite_maps;
    let words = 5 + 5 * 5 + 5 * 5 * 5;
    DeclaredTransformCounts {
        stages: 5,
        sources: [finite_maps, 3, finite_maps],
        atomic_cases: 5 * sources,
        words,
        path_cases: words * sources,
    }
}

/// One schema-level case in the L-lenses-19 protolens certificate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtolensSchemaCase {
    /// One of the four elementary protolenses at one of the sixteen
    /// [`sigma2_schemas`].
    Elementary {
        /// Index in the elementary protolens alphabet.
        protolens: usize,
        /// Index in [`sigma2_schemas`].
        schema: usize,
    },
    /// An ordered two-clause false precondition whose transforms must not run.
    FalsePrecondition,
    /// A reachable 65,537-hop plan-compilation refusal.
    ExpansionTooLong,
}

/// Stream the 66 schema-level cases of the L-lenses-19 protolens certificate.
pub fn for_each_protolens_schema_case(mut visit: impl FnMut(ProtolensSchemaCase)) {
    for protolens in 0..4 {
        for schema in 0..sigma2_count() {
            visit(ProtolensSchemaCase::Elementary { protolens, schema });
        }
    }
    visit(ProtolensSchemaCase::FalsePrecondition);
    visit(ProtolensSchemaCase::ExpansionTooLong);
}

/// Independent arithmetic count of [`for_each_protolens_schema_case`].
#[must_use]
pub const fn protolens_schema_case_count_certificate() -> usize {
    4 * 16 + 2
}

/// One graph-instance case in the L-lenses-20 protolens certificate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtolensInstanceCase {
    /// One of the four elementary protolenses at one of the sixteen
    /// [`sigma2_schemas`], applied to one bounded graph over that schema.
    Elementary {
        /// Index in the elementary protolens alphabet.
        protolens: usize,
        /// Index in [`sigma2_schemas`].
        schema: usize,
        /// Index in [`bounded_lens_graph_states`] for the indexed schema.
        state: usize,
    },
    /// An ordered false precondition refuses before either transform runs.
    FalsePrecondition,
    /// A reachable 65,537-hop plan refuses before graph execution.
    ExpansionTooLong,
    /// A malformed fan refuses during graph get after successful instantiation.
    MalformedFan,
}

/// Stream the bounded graph product and named refusals of the L-lenses-20
/// protolens-instance certificate.
pub fn for_each_protolens_instance_case(mut visit: impl FnMut(ProtolensInstanceCase)) {
    for (schema, descriptor) in sigma2_schemas().iter().enumerate() {
        for state in 0..bounded_lens_graph_state_count(descriptor) {
            for protolens in 0..4 {
                visit(ProtolensInstanceCase::Elementary {
                    protolens,
                    schema,
                    state,
                });
            }
        }
    }
    visit(ProtolensInstanceCase::FalsePrecondition);
    visit(ProtolensInstanceCase::ExpansionTooLong);
    visit(ProtolensInstanceCase::MalformedFan);
}

/// Independent arithmetic census of [`for_each_protolens_instance_case`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProtolensInstanceCountCertificate {
    /// Elementary protolenses in the bounded alphabet.
    pub protolenses: usize,
    /// Schemas in [`sigma2_schemas`].
    pub schemas: usize,
    /// Bounded graph states summed over the schema alphabet.
    pub graph_states: usize,
    /// Elementary `(protolens, schema, graph)` cases.
    pub elementary_cases: usize,
    /// Named application-level refusals.
    pub refusal_witnesses: usize,
    /// Total elementary cases and refusal witnesses.
    pub total: usize,
}

/// Count the L-lenses-20 carrier from the closed-form graph-state count, without
/// materializing either the graph states or the cases.
#[must_use]
pub fn protolens_instance_count_certificate() -> ProtolensInstanceCountCertificate {
    const PROTOLENSES: usize = 4;
    const REFUSAL_WITNESSES: usize = 3;
    let schemas = sigma2_schemas();
    let schema_count = sigma2_count();
    let graph_states = schemas.iter().map(bounded_lens_graph_state_count).sum();
    let elementary_cases = PROTOLENSES * graph_states;
    ProtolensInstanceCountCertificate {
        protolenses: PROTOLENSES,
        schemas: schema_count,
        graph_states,
        elementary_cases,
        refusal_witnesses: REFUSAL_WITNESSES,
        total: elementary_cases + REFUSAL_WITNESSES,
    }
}

/// How one compatible complement triple is bound to its lens.
///
/// The reference carrier distinguishes the two admissible provenance
/// regimes. Production constructs the corresponding fingerprint or envelope;
/// the reference model only chooses the row of the identity-composition table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComplementMonoidBinding {
    /// All three complements carry the same legacy fingerprint.
    Legacy,
    /// All three complements carry the same verified identity envelope.
    Verified,
}

/// One ordered triple in the finite compatible-complement carrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComplementMonoidTriple {
    /// Provenance regime shared by the three operands.
    pub binding: ComplementMonoidBinding,
    /// Three-bit mask selecting canonical resource bundles in the left operand.
    pub left: u8,
    /// Three-bit mask selecting canonical resource bundles in the middle operand.
    pub middle: u8,
    /// Three-bit mask selecting canonical resource bundles in the right operand.
    pub right: u8,
    /// Reference union of the three masks.
    pub union: u8,
}

/// One coordinate on which complement composition is deliberately undefined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComplementMonoidRefusal {
    /// Distinct nodes occupy the same dropped-node id.
    DroppedNodes,
    /// Distinct edge choices occupy the same contraction pair.
    ContractionChoices,
    /// Distinct parents are recorded for the same node.
    OriginalParent,
    /// Distinct field snapshots are recorded for the same node.
    OriginalExtraFields,
    /// Distinct edge labels are recorded for the same arc.
    ArcEdges,
    /// Distinct value snapshots are recorded for the same node.
    OriginalValues,
    /// Distinct surviving ancestors are recorded for the same node.
    ContractedInto,
    /// Distinct source anchors are recorded for the same node.
    OriginalAnchors,
    /// One synthesized id is assigned two distinct structural keys.
    SynthesizedKeyById,
    /// One structural key is assigned to two distinct synthesized ids.
    SynthesizedIdByKey,
    /// Two nonempty global arc orders disagree.
    ArcOrder,
    /// A data-bearing complement carries no provenance.
    UnboundData,
    /// Two legacy complements carry different fingerprints.
    LegacyFingerprint,
    /// A verified complement is paired with a legacy complement.
    MixedProvenance,
    /// Two verified complements carry different envelopes.
    EnvelopeMismatch,
}

impl ComplementMonoidRefusal {
    /// Every named off-domain coordinate in declaration order.
    pub const ALL: [Self; 15] = [
        Self::DroppedNodes,
        Self::ContractionChoices,
        Self::OriginalParent,
        Self::OriginalExtraFields,
        Self::ArcEdges,
        Self::OriginalValues,
        Self::ContractedInto,
        Self::OriginalAnchors,
        Self::SynthesizedKeyById,
        Self::SynthesizedIdByKey,
        Self::ArcOrder,
        Self::UnboundData,
        Self::LegacyFingerprint,
        Self::MixedProvenance,
        Self::EnvelopeMismatch,
    ];
}

/// One case in the complete finite complement-monoid certificate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComplementMonoidCase {
    /// A triple from the two provenance regimes and the three-atom powerset.
    Compatible(ComplementMonoidTriple),
    /// A named witness outside the partial operation's domain.
    Refusal(ComplementMonoidRefusal),
    /// An internally incoherent synthesized index, checked in both operand positions.
    InternalSynthesisDuplicates,
    /// A pair carrying every conflicting coordinate, discharged in merge-check order.
    CombinedConflictOrdering,
    /// Equivalent semantic payloads with distinct concrete representatives.
    EqualityClassRepresentatives,
}

/// Stream every ordered compatible triple, then every named refusal witness.
///
/// The compatible carrier contains two provenance regimes and three operands,
/// each ranging over all eight subsets of three canonical resource bundles:
/// `2 * 8^3 = 1024` triples. The union oracle is bitwise set union and is
/// independent of the production merge implementation. Three singleton
/// families cover internal synthesis coherence, combined-conflict ordering,
/// and left-representative retention for semantic equality classes.
pub fn for_each_complement_monoid_case(mut visit: impl FnMut(ComplementMonoidCase)) {
    for binding in [
        ComplementMonoidBinding::Legacy,
        ComplementMonoidBinding::Verified,
    ] {
        for left in 0_u8..8 {
            for middle in 0_u8..8 {
                for right in 0_u8..8 {
                    visit(ComplementMonoidCase::Compatible(ComplementMonoidTriple {
                        binding,
                        left,
                        middle,
                        right,
                        union: left | middle | right,
                    }));
                }
            }
        }
    }
    for refusal in ComplementMonoidRefusal::ALL {
        visit(ComplementMonoidCase::Refusal(refusal));
    }
    visit(ComplementMonoidCase::InternalSynthesisDuplicates);
    visit(ComplementMonoidCase::CombinedConflictOrdering);
    visit(ComplementMonoidCase::EqualityClassRepresentatives);
}

/// Independent arithmetic count of [`for_each_complement_monoid_case`].
#[must_use]
pub const fn complement_monoid_count_certificate() -> usize {
    2 * 8 * 8 * 8 + ComplementMonoidRefusal::ALL.len() + 3
}

/// One shape in the independent law-equivalence carrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LawEquivalenceShape {
    /// Graph instances with explicit node and edge presentation ids.
    Graph,
    /// Tree instances whose arc ids arise from their graph embedding.
    Tree,
    /// Table instances whose row and foreign-key ids arise from their graph embedding.
    Table,
}

impl LawEquivalenceShape {
    /// Every certified shape in declaration order.
    pub const ALL: [Self; 3] = [Self::Graph, Self::Tree, Self::Table];
}

/// One way a synthesized index can fail to be a partial bijection into an instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LawEquivalenceIncoherence {
    /// Two present nodes carry the same synthesis key.
    DuplicateNodeKey,
    /// Two present edges carry the same synthesis key.
    DuplicateEdgeKey,
    /// The index names a node absent from the instance.
    MissingNode,
    /// The index names an edge absent from the instance.
    MissingEdge,
}

impl LawEquivalenceIncoherence {
    /// Every incoherent-index family rejected by the production comparison.
    pub const ALL: [Self; 4] = [
        Self::DuplicateNodeKey,
        Self::DuplicateEdgeKey,
        Self::MissingNode,
        Self::MissingEdge,
    ];
}

/// One case in the independent normalization certificate for law equivalence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LawEquivalenceOracleCase {
    /// Compare two coherent presentations. `changed` changes one semantic cell,
    /// not a presentation id, so the reference answer is `!changed`.
    Pair {
        /// Shape under comparison.
        shape: LawEquivalenceShape,
        /// First of three pairwise-disjoint presentation-id assignments.
        left: u8,
        /// Second presentation-id assignment.
        right: u8,
        /// Whether the right instance has a changed semantic cell.
        changed: bool,
    },
    /// Check reflexivity, symmetry and both transitive bracketings on three
    /// coherent presentations of one normalized value.
    Triple {
        /// Shape under comparison.
        shape: LawEquivalenceShape,
        /// First presentation-id assignment.
        first: u8,
        /// Second presentation-id assignment.
        second: u8,
        /// Third presentation-id assignment.
        third: u8,
    },
    /// Check one complete family of incoherent synthesized metadata.
    Incoherent {
        /// Shape under comparison.
        shape: LawEquivalenceShape,
        /// Failed partial-bijection condition.
        family: LawEquivalenceIncoherence,
    },
    /// Compare complements that differ only in the restoration-observable id
    /// floor for one shape.
    FloorDivergence {
        /// Shape whose complement is compared.
        shape: LawEquivalenceShape,
    },
    /// Exercise the table put whose inverse image changes with the id floor.
    OperationalTableFloor,
    /// Compare two instances that differ at most in one float payload, drawn
    /// from [`LAW_EQUIVALENCE_FLOAT_WITNESSES`].
    FloatValue {
        /// Shape under comparison.
        shape: LawEquivalenceShape,
        /// Index of the left float witness.
        left: u8,
        /// Index of the right float witness.
        right: u8,
    },
}

/// Float witnesses for the value relation of law equivalence, as binary64
/// bit patterns: `+0.0`, `-0.0`, the canonical quiet NaN, a quiet NaN with
/// payload one, the negative quiet NaN and `1.0`.
pub const LAW_EQUIVALENCE_FLOAT_WITNESSES: [u64; 6] = [
    0x0000_0000_0000_0000,
    0x8000_0000_0000_0000,
    0x7ff8_0000_0000_0000,
    0x7ff8_0000_0000_0001,
    0xfff8_0000_0000_0000,
    0x3ff0_0000_0000_0000,
];

/// Stream the complete finite carrier for the independent normalization oracle.
///
/// Each shape has `3 * 3 * 2 = 18` ordered coherent pairs, `3^3 = 27`
/// coherent triples, four incoherent-index families, one floor comparison per
/// shape, and one operational table-floor witness. Each shape also has
/// `6 * 6 = 36` ordered pairs of float witnesses. Thus the carrier has
/// `3 * (18 + 27 + 4 + 1 + 36) + 1 = 259` cases.
pub fn for_each_law_equivalence_oracle_case(mut visit: impl FnMut(LawEquivalenceOracleCase)) {
    for shape in LawEquivalenceShape::ALL {
        for left in 0..3 {
            for right in 0..3 {
                for changed in [false, true] {
                    visit(LawEquivalenceOracleCase::Pair {
                        shape,
                        left,
                        right,
                        changed,
                    });
                }
            }
        }
        for first in 0..3 {
            for second in 0..3 {
                for third in 0..3 {
                    visit(LawEquivalenceOracleCase::Triple {
                        shape,
                        first,
                        second,
                        third,
                    });
                }
            }
        }
        for family in LawEquivalenceIncoherence::ALL {
            visit(LawEquivalenceOracleCase::Incoherent { shape, family });
        }
        visit(LawEquivalenceOracleCase::FloorDivergence { shape });
        for left in 0..6 {
            for right in 0..6 {
                visit(LawEquivalenceOracleCase::FloatValue { shape, left, right });
            }
        }
    }
    visit(LawEquivalenceOracleCase::OperationalTableFloor);
}

/// Independent arithmetic count of [`for_each_law_equivalence_oracle_case`].
#[must_use]
pub const fn law_equivalence_oracle_case_count_certificate() -> usize {
    LawEquivalenceShape::ALL.len()
        * (3 * 3 * 2
            + 3 * 3 * 3
            + LawEquivalenceIncoherence::ALL.len()
            + 1
            + LAW_EQUIVALENCE_FLOAT_WITNESSES.len() * LAW_EQUIVALENCE_FLOAT_WITNESSES.len())
        + 1
}

/// One complement-held id coordinate checked by the graph put-contract certificate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphPutComplementIdKind {
    /// A node id reserved by dropped source residue.
    DroppedNode,
    /// An edge id reserved by dropped source residue.
    DroppedEdge,
    /// A synthesized node presentation id.
    SynthesizedNode,
    /// A synthesized edge presentation id.
    SynthesizedEdge,
}

/// One boundary checked by the graph put-contract certificate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphPutContractCase {
    /// A noncompiling migration must be reported as the first domain clause.
    PlanCompilation,
    /// Complement identity is checked before the put domain.
    EnvelopeMismatchPrecedesDomain,
    /// A data-bearing complement without an identity envelope is refused.
    DataBearingUnboundComplement,
    /// An isomorphism admits complement-free put.
    ComplementFreeIsomorphism,
    /// A non-isomorphism refuses complement-free put.
    ComplementFreeNonIsomorphism,
    /// An empty taken set returns the floor, including the last usable id.
    EmptyAtFloor(u32),
    /// A taken id below the floor does not advance the allocator.
    TakenBelowFloor {
        /// Recorded allocation floor.
        floor: u32,
        /// Occupied presentation id strictly below the floor.
        taken: u32,
    },
    /// A taken id at or above the floor advances to its successor.
    TakenAtOrAboveFloor {
        /// Recorded allocation floor.
        floor: u32,
        /// Occupied presentation id at or above the floor.
        taken: u32,
    },
    /// No fresh presentation id exists when the required successor is reserved.
    ExhaustedByTaken(u32),
    /// A complement-held id at or above the floor advances the matching allocator.
    ComplementHeldAtOrAboveFloor {
        /// Complement coordinate holding the id.
        kind: GraphPutComplementIdKind,
        /// Recorded allocation floor.
        floor: u32,
        /// Complement-held presentation id at or above the floor.
        taken: u32,
    },
    /// A complement-held id can exhaust the matching allocator.
    ComplementHeldExhausted {
        /// Complement coordinate holding the id.
        kind: GraphPutComplementIdKind,
        /// Complement-held presentation id whose successor is reserved.
        taken: u32,
    },
}

/// Stream all named identity, isomorphism, plan-compilation and fresh-id cases for L-lenses-3.
pub fn for_each_graph_put_contract_case(mut visit: impl FnMut(GraphPutContractCase)) {
    visit(GraphPutContractCase::PlanCompilation);
    visit(GraphPutContractCase::EnvelopeMismatchPrecedesDomain);
    visit(GraphPutContractCase::DataBearingUnboundComplement);
    visit(GraphPutContractCase::ComplementFreeIsomorphism);
    visit(GraphPutContractCase::ComplementFreeNonIsomorphism);
    for floor in [0, 1, u32::MAX - 1] {
        visit(GraphPutContractCase::EmptyAtFloor(floor));
    }
    visit(GraphPutContractCase::TakenBelowFloor { floor: 7, taken: 3 });
    visit(GraphPutContractCase::TakenAtOrAboveFloor { floor: 7, taken: 7 });
    visit(GraphPutContractCase::TakenAtOrAboveFloor {
        floor: 7,
        taken: 11,
    });
    for taken in [u32::MAX - 1, u32::MAX] {
        visit(GraphPutContractCase::ExhaustedByTaken(taken));
    }
    for kind in [
        GraphPutComplementIdKind::DroppedNode,
        GraphPutComplementIdKind::DroppedEdge,
        GraphPutComplementIdKind::SynthesizedNode,
        GraphPutComplementIdKind::SynthesizedEdge,
    ] {
        visit(GraphPutContractCase::ComplementHeldAtOrAboveFloor {
            kind,
            floor: 7,
            taken: 11,
        });
        visit(GraphPutContractCase::ComplementHeldExhausted {
            kind,
            taken: u32::MAX - 1,
        });
    }
}

/// Independent arithmetic count of [`for_each_graph_put_contract_case`].
#[must_use]
pub const fn graph_put_contract_case_count_certificate() -> usize {
    5 + 3 + 1 + 2 + 2 + 4 * 2
}

/// One named refusal family in the complete graph put-domain theorem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphPutDomainFamily {
    /// A view object reuses an id reserved by dropped residue.
    IdCollision,
    /// A synthesized object was removed or changed.
    SynthesizedEdited,
    /// An inserted edge duplicates a planned contraction.
    ContractedEdgeInserted,
    /// An inserted edge has no unique source representation.
    UnrepresentableViewEdge,
    /// A view anchor has several source preimages.
    AmbiguousReverseAnchor,
    /// A restored node fails its survival predicate.
    SurvivalPredicateFails,
    /// Survival-predicate evaluation refuses.
    SurvivalPredicateRefused,
    /// A changed transform output has no inverse.
    TransformNotInvertible,
    /// A changed derived field has no writer.
    DerivedCellEdited,
    /// Two restored objects violate a declared key.
    DuplicateKey,
    /// A restored object lacks a required field.
    MissingRequiredCell,
    /// A restored graph has a malformed fan.
    MalformedFan,
}

impl GraphPutDomainFamily {
    /// Every put-domain refusal family in theorem order.
    pub const ALL: [Self; 12] = [
        Self::IdCollision,
        Self::SynthesizedEdited,
        Self::ContractedEdgeInserted,
        Self::UnrepresentableViewEdge,
        Self::AmbiguousReverseAnchor,
        Self::SurvivalPredicateFails,
        Self::SurvivalPredicateRefused,
        Self::TransformNotInvertible,
        Self::DerivedCellEdited,
        Self::DuplicateKey,
        Self::MissingRequiredCell,
        Self::MalformedFan,
    ];

    /// Stable diagnostic prefix of this refusal family.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::IdCollision => "IdCollision",
            Self::SynthesizedEdited => "SynthesizedEdited",
            Self::ContractedEdgeInserted => "ContractedEdgeInserted",
            Self::UnrepresentableViewEdge => "UnrepresentableViewEdge",
            Self::AmbiguousReverseAnchor => "AmbiguousReverseAnchor",
            Self::SurvivalPredicateFails => "SurvivalPredicateFails",
            Self::SurvivalPredicateRefused => "SurvivalPredicateRefused",
            Self::TransformNotInvertible => "TransformNotInvertible",
            Self::DerivedCellEdited => "DerivedCellEdited",
            Self::DuplicateKey => "DuplicateKey",
            Self::MissingRequiredCell => "MissingRequiredCell",
            Self::MalformedFan => "MalformedFan",
        }
    }
}

/// One case in the full L-lenses-4 domain-and-cascade carrier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GraphPutCascadeLawCase {
    /// One named put-domain family whose operational witness must be observed.
    Domain(GraphPutDomainFamily),
    /// One bounded bounded lens graph base, expanded by the exact test to its complete
    /// Single-Step Basis.
    Carrier {
        /// Index in [`bounded_lens_stages`].
        stage: usize,
        /// Bounded source graph.
        source: Graph,
    },
    /// One deletion-only Delta-fragment cascade case.
    Cascade {
        /// Delta-fragment fixture.
        fixture: DeltaFragmentFixture,
        /// Source graph.
        source: Graph,
        /// Endpoint-closed edited view.
        edited: Graph,
    },
}

/// Stream every named domain family, every bounded graph base and every
/// Delta-fragment cascade case used by L-lenses-4.
pub fn for_each_graph_put_cascade_law_case(mut visit: impl FnMut(GraphPutCascadeLawCase)) {
    for family in GraphPutDomainFamily::ALL {
        visit(GraphPutCascadeLawCase::Domain(family));
    }
    for_each_lens_equivalence_case(|case| {
        if let LensEquivalenceCase::Graph { stage, source } = case {
            visit(GraphPutCascadeLawCase::Carrier { stage, source });
        }
    });
    for_each_delta_fragment_deletion_edit(|fixture, source, edited| {
        visit(GraphPutCascadeLawCase::Cascade {
            fixture,
            source: source.clone(),
            edited: edited.clone(),
        });
    });
}

/// Independent pinned base-case count of the L-lenses-4 umbrella carrier.
#[must_use]
pub fn graph_put_cascade_law_case_count_certificate() -> usize {
    GraphPutDomainFamily::ALL.len()
        + 144_397
        + delta_fragment_count_certificate()
            .deletion_edits
            .iter()
            .sum::<usize>()
}

/// A validation boundary in the graph/tree put-domain square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeValidationCase {
    /// Deleting a required child reports the missing cell.
    RequiredDeletion {
        /// Node that loses the required cell.
        elem: u32,
        /// Required field name.
        field: &'static str,
    },
    /// Editing one key value to equal another reports both colliding nodes.
    DuplicateKeyAfterEdit {
        /// Vertex whose key is duplicated.
        table: &'static str,
        /// Single key-part field name.
        field: &'static str,
        /// First source key value and the value copied by the edit.
        repeated_value: i64,
        /// Distinct second source key value before the edit.
        replaced_value: i64,
        /// Colliding node ids, in report order.
        elems: [u32; 2],
    },
    /// A native tree view whose fan names an absent child reports a malformed fan.
    MalformedFan {
        /// Parent node named by the typed refusal.
        node: u32,
        /// Fan label whose child is absent.
        missing_label: &'static str,
    },
}

/// Stream every independent validation witness for L-lenses-5 and L-lenses-9.
pub fn for_each_tree_validation_case(mut visit: impl FnMut(TreeValidationCase)) {
    visit(TreeValidationCase::RequiredDeletion {
        elem: 0,
        field: "b",
    });
    visit(TreeValidationCase::DuplicateKeyAfterEdit {
        table: "a",
        field: "b",
        repeated_value: 1,
        replaced_value: 2,
        elems: [1, 2],
    });
    visit(TreeValidationCase::MalformedFan {
        node: 0,
        missing_label: "x",
    });
}

/// Independent arithmetic count of [`for_each_tree_validation_case`].
#[must_use]
pub const fn tree_validation_case_count_certificate() -> usize {
    3
}

/// Exact heterogeneous scope of the L-lenses-10 construction certificate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LensConstructionCountCertificate {
    /// Atomic bounded lens stages classified by both graph and tree classifiers.
    pub stage_classifications: usize,
    /// Graph stages classified as complement-free isomorphisms.
    pub graph_positive_stages: usize,
    /// Successful graph complement-free restorations.
    pub graph_restorations: usize,
    /// Tree stages classified as complement-free isomorphisms.
    pub tree_positive_stages: usize,
    /// Positive nonfan tree stages with a nonempty finite state carrier.
    pub tree_state_bearing_stages: usize,
    /// Successful tree complement-free restorations.
    pub tree_restorations: usize,
    /// Focused graph-only structural obstruction witnesses.
    pub graph_structural_witnesses: usize,
    /// Focused tree structural obstruction witnesses.
    pub tree_structural_witnesses: usize,
    /// Focused tree value-layer obstruction witnesses.
    pub tree_value_witnesses: usize,
    /// Focused tree open-field rename witnesses.
    pub tree_open_field_witnesses: usize,
    /// Focused unit-complement classifier boundary scenarios.
    pub unit_complement_scenarios: usize,
    /// Focused resolver acceptance and refusal witnesses.
    pub resolver_witnesses: usize,
    /// Distinct table projection lenses.
    pub table_projection_lenses: usize,
    /// Table projection source/lens cases.
    pub table_projection_cases: usize,
    /// Distinct table writer lenses.
    pub table_writer_lenses: usize,
    /// Table writer source/lens cases.
    pub table_writer_cases: usize,
    /// Focused symmetric-span acceptance and refusal assertions.
    pub span_assertions: usize,
    /// Focused tree validation boundary witnesses.
    pub tree_validation_witnesses: usize,
    /// Focused table validation boundary witnesses.
    pub table_validation_witnesses: usize,
}

/// Independently pinned arithmetic metadata for the L-lenses-10 executable umbrella.
#[must_use]
pub const fn lens_construction_count_certificate() -> LensConstructionCountCertificate {
    LensConstructionCountCertificate {
        stage_classifications: 31,
        graph_positive_stages: 18,
        graph_restorations: 117_004,
        tree_positive_stages: 18,
        tree_state_bearing_stages: 17,
        tree_restorations: 2_082,
        graph_structural_witnesses: 10,
        tree_structural_witnesses: 11,
        tree_value_witnesses: 8,
        tree_open_field_witnesses: 1,
        unit_complement_scenarios: 9,
        resolver_witnesses: 2,
        table_projection_lenses: 7,
        table_projection_cases: 9_921,
        table_writer_lenses: 9,
        table_writer_cases: 81,
        span_assertions: 4,
        tree_validation_witnesses: 2,
        table_validation_witnesses: 3,
    }
}

/// One heterogeneous family consumed by the exact L-lenses-10 construction test.
///
/// Large finite carriers are represented by one bundle case. The consumer
/// must expand the complete bundle and compare its observation count with
/// [`lens_construction_count_certificate`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LensConstructionCase {
    /// Every bounded lens graph classification, full admitted-state restoration and
    /// focused graph structural obstruction witness.
    GraphClassificationsAndRestorations,
    /// Every bounded lens tree classification, full admitted-state restoration and
    /// focused tree structural and value-layer obstruction witness.
    TreeClassificationsAndRestorations,
    /// Scalar, target-only and identity unit-complement boundaries.
    UnitComplementBoundaries,
    /// The residue-free coherent resolver relabelling witness.
    ResolverRelabel,
    /// The incoherent resolver refusal witness.
    ResolverIncoherence,
    /// Every bounded table projection fixture, grouped by lens.
    TableProjectionFixtures,
    /// Every bounded table writer fixture, grouped by lens.
    TableWriterFixtures,
    /// Graph/table symmetric-span acceptance and refusal boundaries.
    SymmetricSpans,
    /// Required-cell and duplicate-key tree validation boundaries.
    TreeValidationBoundaries,
    /// Source-required, source-key and target-required table boundaries.
    TableValidationBoundaries,
}

/// Independent census of [`for_each_lens_construction_case`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LensConstructionCaseCensus {
    /// Total heterogeneous cases.
    pub total: usize,
    /// bounded lens graph/restoration bundles.
    pub graph_bundles: usize,
    /// bounded lens tree/restoration bundles.
    pub tree_bundles: usize,
    /// Unit-complement boundary bundles.
    pub unit_complement_bundles: usize,
    /// Resolver cases.
    pub resolver_cases: usize,
    /// Table projection bundles.
    pub table_projection_bundles: usize,
    /// Table writer bundles.
    pub table_writer_bundles: usize,
    /// Symmetric-span bundles.
    pub span_bundles: usize,
    /// Tree-validation bundles.
    pub tree_validation_bundles: usize,
    /// Table-validation bundles.
    pub table_validation_bundles: usize,
}

/// Stream every heterogeneous family in the exact L-lenses-10 construction test.
pub fn for_each_lens_construction_case(mut visit: impl FnMut(LensConstructionCase)) {
    visit(LensConstructionCase::GraphClassificationsAndRestorations);
    visit(LensConstructionCase::TreeClassificationsAndRestorations);
    visit(LensConstructionCase::UnitComplementBoundaries);
    visit(LensConstructionCase::ResolverRelabel);
    visit(LensConstructionCase::ResolverIncoherence);
    visit(LensConstructionCase::TableProjectionFixtures);
    visit(LensConstructionCase::TableWriterFixtures);
    visit(LensConstructionCase::SymmetricSpans);
    visit(LensConstructionCase::TreeValidationBoundaries);
    visit(LensConstructionCase::TableValidationBoundaries);
}

/// Arithmetic census of [`for_each_lens_construction_case`].
#[must_use]
pub const fn lens_construction_case_census_certificate() -> LensConstructionCaseCensus {
    LensConstructionCaseCensus {
        total: 2 + 1 + 2 + 2 + 1 + 2,
        graph_bundles: 1,
        tree_bundles: 1,
        unit_complement_bundles: 1,
        resolver_cases: 2,
        table_projection_bundles: 1,
        table_writer_bundles: 1,
        span_bundles: 1,
        tree_validation_bundles: 1,
        table_validation_bundles: 1,
    }
}

/// One base case in the cross-shape law-equivalence certificate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LensEquivalenceCase {
    /// One bounded lens stage applied to one bounded graph source.
    Graph {
        /// Index in [`bounded_lens_stages`].
        stage: usize,
        /// Bounded graph over the stage's source schema.
        source: Graph,
    },
    /// One nonfan bounded lens stage applied to one bounded tree source.
    Tree {
        /// Index in [`bounded_lens_stages`].
        stage: usize,
        /// Bounded nonfan tree over the stage's source schema.
        source: Tree,
    },
    /// One bounded table projection/source fixture.
    Table(TableFixture),
}

/// Stream the graph, common-domain tree, and table bases used to certify
/// observational equivalence across all three lens shapes.
pub fn for_each_lens_equivalence_case(mut visit: impl FnMut(LensEquivalenceCase)) {
    let stages = bounded_lens_stages();
    for (stage, descriptor) in stages.iter().enumerate() {
        let graph_sources = if descriptor.source == bounded_lens_fan_schema() {
            bounded_lens_fan_states()
        } else {
            bounded_lens_graph_states(&descriptor.source)
        };
        for source in graph_sources {
            visit(LensEquivalenceCase::Graph { stage, source });
        }
        if descriptor.source != bounded_lens_fan_schema() {
            for source in bounded_lens_tree_states(&descriptor.source) {
                visit(LensEquivalenceCase::Tree { stage, source });
            }
        }
    }
    for_each_table_fixture(|fixture| visit(LensEquivalenceCase::Table(fixture)));
}

/// One case in the complete L-lenses-3 graph put-contract carrier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GraphPutLawCase {
    /// A named identity, isomorphism, plan-compilation or finite-id boundary.
    Contract(GraphPutContractCase),
    /// One bounded bounded lens graph stage and source.
    Carrier {
        /// Index in [`bounded_lens_stages`].
        stage: usize,
        /// Bounded graph over the stage's source schema.
        source: Graph,
    },
}

/// Stream the L-lenses-3 boundary cases and the complete bounded graph carrier.
pub fn for_each_graph_put_law_case(mut visit: impl FnMut(GraphPutLawCase)) {
    for_each_graph_put_contract_case(|case| visit(GraphPutLawCase::Contract(case)));
    for_each_lens_equivalence_case(|case| {
        if let LensEquivalenceCase::Graph { stage, source } = case {
            visit(GraphPutLawCase::Carrier { stage, source });
        }
    });
}

/// Independent pinned count of [`for_each_graph_put_law_case`].
#[must_use]
pub const fn graph_put_law_case_count_certificate() -> usize {
    21 + 144_397
}

/// One case in the complete L-lenses-5 tree get/put carrier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreePutLawCase {
    /// A required-cell, duplicate-key or malformed-fan boundary.
    Validation(TreeValidationCase),
    /// One bounded common-domain bounded lens tree stage and source.
    Carrier {
        /// Index in [`bounded_lens_stages`].
        stage: usize,
        /// Bounded tree over the stage's source schema.
        source: Tree,
    },
}

/// Stream the named validation boundaries and bounded common-domain trees.
pub fn for_each_tree_put_law_case(mut visit: impl FnMut(TreePutLawCase)) {
    for_each_tree_validation_case(|case| visit(TreePutLawCase::Validation(case)));
    for_each_lens_equivalence_case(|case| {
        if let LensEquivalenceCase::Tree { stage, source } = case {
            visit(TreePutLawCase::Carrier { stage, source });
        }
    });
}

/// Independent pinned count of [`for_each_tree_put_law_case`].
#[must_use]
pub const fn tree_put_law_case_count_certificate() -> usize {
    3 + 2_548
}

/// One case in the heterogeneous L-lenses-8 law-report carrier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LensLawCertificateCase {
    /// A finite partial lens evaluated at one source.
    Partial {
        /// Partial lens table.
        lens: PartialLens,
        /// Source index in the two-element source carrier.
        source: u8,
    },
    /// A graph, tree or table case from the concrete lens carrier.
    Concrete(LensEquivalenceCase),
}

/// Stream every partial-lens/source pair and every concrete lens case for L-lenses-8.
pub fn for_each_lens_law_case(mut visit: impl FnMut(LensLawCertificateCase)) {
    for_each_partial_lens(|lens| {
        for source in 0..2_u8 {
            visit(LensLawCertificateCase::Partial { lens, source });
        }
    });
    for_each_lens_equivalence_case(|case| visit(LensLawCertificateCase::Concrete(case)));
}

/// Independent pinned count of [`for_each_lens_law_case`].
#[must_use]
pub const fn lens_law_case_count_certificate() -> usize {
    43_740 + 156_866
}

/// The six structural stages `P`, `D`, `R`, `W`, `C` and `X` of
/// [`bounded_lens_stages`].
fn bounded_lens_structural_stages() -> Vec<BoundedLensStage> {
    let mut stages = Vec::new();
    let ab = bounded_lens_schema(&["a", "b"], &[("a", "b")]);
    let a = bounded_lens_schema(&["a"], &[]);
    stages.push(stage(
        "P",
        ab.clone(),
        a.clone(),
        Migration {
            surviving_verts: ["a".to_owned()].into(),
            ..Migration::default()
        },
        BoundedLensLayer::None,
    ));
    let bare = bounded_lens_schema(&["a", "b"], &[]);
    stages.push(stage(
        "D",
        ab.clone(),
        bare,
        Migration {
            surviving_verts: ["a".to_owned(), "b".to_owned()].into(),
            ..Migration::default()
        },
        BoundedLensLayer::None,
    ));
    stages.push(stage(
        "R",
        a,
        bounded_lens_schema(&["b"], &[]),
        Migration {
            surviving_verts: ["b".to_owned()].into(),
            vertex_remap: [("a".to_owned(), "b".to_owned())].into(),
            ..Migration::default()
        },
        BoundedLensLayer::None,
    ));
    stages.push(stage(
        "W",
        ab.clone(),
        bounded_lens_schema(&["a", "b"], &[("b", "a")]),
        Migration {
            surviving_verts: ["a".to_owned(), "b".to_owned()].into(),
            surviving_edges: [bounded_lens_edge("b", "a")].into(),
            vertex_remap: [
                ("a".to_owned(), "b".to_owned()),
                ("b".to_owned(), "a".to_owned()),
            ]
            .into(),
            edge_remap: [(bounded_lens_edge("a", "b"), bounded_lens_edge("b", "a"))].into(),
            ..Migration::default()
        },
        BoundedLensLayer::None,
    ));
    stages.push(stage(
        "C",
        bounded_lens_schema(&["a", "b"], &[("a", "b"), ("b", "a")]),
        bounded_lens_schema(&["a"], &[("a", "a")]),
        Migration {
            surviving_verts: ["a".to_owned()].into(),
            resolver: [(
                ("a".to_owned(), "a".to_owned()),
                bounded_lens_edge("a", "a"),
            )]
            .into(),
            ..Migration::default()
        },
        BoundedLensLayer::None,
    ));
    stages.push(stage(
        "X",
        ab,
        bounded_lens_schema(&["a", "b"], &[("a", "b"), ("b", "b")]),
        Migration {
            surviving_verts: ["a".to_owned(), "b".to_owned()].into(),
            surviving_edges: [bounded_lens_edge("a", "b")].into(),
            expansion_path: [(("a".to_owned(), "b".to_owned()), vec!["b".to_owned()])].into(),
            ..Migration::default()
        },
        BoundedLensLayer::None,
    ));
    stages
}

/// The survival-predicate value layer of stage `Q`: every node anchored at
/// a vertex with a predicate fails it.
#[derive(Clone, Copy, Debug, Default)]
pub struct BoundedLensSurvivalFalse;

impl crate::restrict::ValueLayer for BoundedLensSurvivalFalse {
    fn canonical_semantics(&self) -> crate::restrict::ValueLayerSemantics {
        crate::restrict::ValueLayerSemantics {
            domain: "panproto-reference/bounded-lens-survival-false",
            version: 1,
            canonical_payload: Vec::new(),
        }
    }

    fn survives(&self, _: &Graph, _: &Node) -> Result<bool, crate::restrict::PredicateRefusal> {
        Ok(false)
    }

    fn transform(
        &self,
        _: &Graph,
        node: &Node,
    ) -> Result<
        (BTreeMap<String, Value>, Option<crate::value::Presence>),
        crate::restrict::LayerRefusal,
    > {
        Ok((node.fields.clone(), node.value.clone()))
    }

    fn restore(
        &self,
        view: &Node,
        original_fields: Option<&BTreeMap<String, Value>>,
        original_value: Option<&Option<crate::value::Presence>>,
    ) -> crate::restrict::Restored {
        crate::restrict::Restored::admitted(
            original_fields
                .cloned()
                .unwrap_or_else(|| view.fields.clone()),
            original_value
                .cloned()
                .unwrap_or_else(|| view.value.clone()),
        )
    }
}

/// Restoration of a node whose get defaults an absent
/// [`BOUNDED_LENS_FIELD`] to [`BOUNDED_LENS_VALUE`].
///
/// A baseline without the field has the default inserted, so restoration
/// removes it and a view that shows anything else has edited a derived
/// field. Any other field is the view's, and a view without it is refused
/// too, since get would insert the default again.
fn default_field_restored(
    view: &Node,
    original_fields: Option<&BTreeMap<String, Value>>,
) -> crate::restrict::Restored {
    let mut fields = view.fields.clone();
    let shown = fields.get(BOUNDED_LENS_FIELD);
    let inserted =
        original_fields.is_some_and(|original| !original.contains_key(BOUNDED_LENS_FIELD));
    let refused = if inserted {
        shown != Some(&BOUNDED_LENS_VALUE)
    } else {
        shown.is_none()
    };
    if inserted {
        fields.remove(BOUNDED_LENS_FIELD);
    }
    crate::restrict::Restored {
        fields,
        value: view.value.clone(),
        refusals: refused
            .then(|| crate::restrict::PutFieldRefusal::DerivedCellEdited {
                field: BOUNDED_LENS_FIELD.to_owned(),
            })
            .into_iter()
            .collect(),
    }
}

/// The fields of a view node with [`BOUNDED_LENS_FIELD`] as the recorded
/// source fields hold it, or the view's fields when none were recorded.
fn with_recorded_field(
    view: &Node,
    original_fields: Option<&BTreeMap<String, Value>>,
) -> BTreeMap<String, Value> {
    let mut fields = view.fields.clone();
    if let Some(original) = original_fields {
        match original.get(BOUNDED_LENS_FIELD) {
            Some(value) => {
                fields.insert(BOUNDED_LENS_FIELD.to_owned(), value.clone());
            }
            None => {
                fields.remove(BOUNDED_LENS_FIELD);
            }
        }
    }
    fields
}

/// The transform value layer of stage `T`, acting only at source anchor `a`.
///
/// Get defaults an absent [`BOUNDED_LENS_FIELD`] to [`BOUNDED_LENS_VALUE`]. Put requires an inserted default to remain
/// unedited and removes it, while a field already present in the source
/// remains an ordinary editable coordinate.
#[derive(Clone, Copy, Debug, Default)]
pub struct BoundedLensAddField;

impl crate::restrict::ValueLayer for BoundedLensAddField {
    fn canonical_semantics(&self) -> crate::restrict::ValueLayerSemantics {
        crate::restrict::ValueLayerSemantics {
            domain: "panproto-reference/bounded-lens-add-field",
            version: 1,
            canonical_payload: Vec::new(),
        }
    }

    fn survives(&self, _: &Graph, _: &Node) -> Result<bool, crate::restrict::PredicateRefusal> {
        Ok(true)
    }

    fn transform(
        &self,
        _: &Graph,
        node: &Node,
    ) -> Result<
        (BTreeMap<String, Value>, Option<crate::value::Presence>),
        crate::restrict::LayerRefusal,
    > {
        if node.anchor != "a" {
            return Ok((node.fields.clone(), node.value.clone()));
        }
        let mut fields = node.fields.clone();
        fields
            .entry(BOUNDED_LENS_FIELD.to_owned())
            .or_insert(BOUNDED_LENS_VALUE);
        Ok((fields, node.value.clone()))
    }

    fn restore(
        &self,
        view: &Node,
        original_fields: Option<&BTreeMap<String, Value>>,
        _: Option<&Option<crate::value::Presence>>,
    ) -> crate::restrict::Restored {
        if view.anchor != "a" {
            return crate::restrict::Restored::admitted(view.fields.clone(), view.value.clone());
        }
        default_field_restored(view, original_fields)
    }
}

/// The dropping value layer of stage `DropF`, acting only at source anchor `a`:
/// get removes [`BOUNDED_LENS_FIELD`]
/// and put restores only that field from the captured source row.
///
/// Reinserting the dropped field has no inverse and is refused. Other
/// fields and the node's own value remain as edited; without a captured
/// original field, put keeps the remaining view fields.
#[derive(Clone, Copy, Debug, Default)]
pub struct BoundedLensDropField;

impl crate::restrict::ValueLayer for BoundedLensDropField {
    fn canonical_semantics(&self) -> crate::restrict::ValueLayerSemantics {
        crate::restrict::ValueLayerSemantics {
            domain: "panproto-reference/bounded-lens-drop-field",
            version: 1,
            canonical_payload: Vec::new(),
        }
    }

    fn survives(&self, _: &Graph, _: &Node) -> Result<bool, crate::restrict::PredicateRefusal> {
        Ok(true)
    }

    fn transform(
        &self,
        _: &Graph,
        node: &Node,
    ) -> Result<
        (BTreeMap<String, Value>, Option<crate::value::Presence>),
        crate::restrict::LayerRefusal,
    > {
        if node.anchor != "a" {
            return Ok((node.fields.clone(), node.value.clone()));
        }
        let mut fields = node.fields.clone();
        fields.remove(BOUNDED_LENS_FIELD);
        Ok((fields, node.value.clone()))
    }

    fn restore(
        &self,
        view: &Node,
        original_fields: Option<&BTreeMap<String, Value>>,
        _: Option<&Option<crate::value::Presence>>,
    ) -> crate::restrict::Restored {
        if view.anchor != "a" {
            return crate::restrict::Restored::admitted(view.fields.clone(), view.value.clone());
        }
        crate::restrict::Restored {
            fields: with_recorded_field(view, original_fields),
            value: view.value.clone(),
            refusals: view
                .fields
                .contains_key(BOUNDED_LENS_FIELD)
                .then(
                    || crate::restrict::PutFieldRefusal::TransformNotInvertible {
                        field: BOUNDED_LENS_FIELD.to_owned(),
                    },
                )
                .into_iter()
                .collect(),
        }
    }
}

/// The invertible field-read layer of stage `ReadF`, at source anchor `a`.
/// Its forward and inverse
/// maps are both the identity on [`BOUNDED_LENS_FIELD`].
#[derive(Clone, Copy, Debug, Default)]
pub struct BoundedLensReadField;

impl crate::restrict::ValueLayer for BoundedLensReadField {
    fn canonical_semantics(&self) -> crate::restrict::ValueLayerSemantics {
        crate::restrict::ValueLayerSemantics {
            domain: "panproto-reference/bounded-lens-read-field",
            version: 1,
            canonical_payload: Vec::new(),
        }
    }

    fn survives(&self, _: &Graph, _: &Node) -> Result<bool, crate::restrict::PredicateRefusal> {
        Ok(true)
    }

    fn transform(
        &self,
        _: &Graph,
        node: &Node,
    ) -> Result<
        (BTreeMap<String, Value>, Option<crate::value::Presence>),
        crate::restrict::LayerRefusal,
    > {
        Ok((node.fields.clone(), node.value.clone()))
    }

    fn restore(
        &self,
        view: &Node,
        _: Option<&BTreeMap<String, Value>>,
        _: Option<&Option<crate::value::Presence>>,
    ) -> crate::restrict::Restored {
        crate::restrict::Restored::admitted(view.fields.clone(), view.value.clone())
    }
}

/// The op-term layer of stage `Op`, at source anchor `a`: get computes [`BOUNDED_LENS_FIELD`] as
/// [`BOUNDED_LENS_VALUE`], and put restores only that field from the captured source row.
///
/// This separate implementation keeps the op-term execution path distinct
/// from `T` even though the two stages agree on the bounded carrier's forward
/// value.
#[derive(Clone, Copy, Debug, Default)]
pub struct BoundedLensOpTerm;

impl crate::restrict::ValueLayer for BoundedLensOpTerm {
    fn canonical_semantics(&self) -> crate::restrict::ValueLayerSemantics {
        crate::restrict::ValueLayerSemantics {
            domain: "panproto-reference/bounded-lens-op-term",
            version: 1,
            canonical_payload: Vec::new(),
        }
    }

    fn survives(&self, _: &Graph, _: &Node) -> Result<bool, crate::restrict::PredicateRefusal> {
        Ok(true)
    }

    fn transform(
        &self,
        _: &Graph,
        node: &Node,
    ) -> Result<
        (BTreeMap<String, Value>, Option<crate::value::Presence>),
        crate::restrict::LayerRefusal,
    > {
        if node.anchor != "a" {
            return Ok((node.fields.clone(), node.value.clone()));
        }
        let mut fields = node.fields.clone();
        fields.insert(BOUNDED_LENS_FIELD.to_owned(), BOUNDED_LENS_VALUE);
        Ok((fields, node.value.clone()))
    }

    /// The op term computes [`BOUNDED_LENS_FIELD`] and has no inverse: a view that
    /// shows another value (or none) has edited a derived field. Otherwise
    /// the source field is the recorded original, or else the view's value.
    /// Other fields and the node's own value remain as edited.
    fn restore(
        &self,
        view: &Node,
        original_fields: Option<&BTreeMap<String, Value>>,
        _: Option<&Option<crate::value::Presence>>,
    ) -> crate::restrict::Restored {
        if view.anchor != "a" {
            return crate::restrict::Restored::admitted(view.fields.clone(), view.value.clone());
        }
        crate::restrict::Restored {
            fields: with_recorded_field(view, original_fields),
            value: view.value.clone(),
            refusals: (view.fields.get(BOUNDED_LENS_FIELD) != Some(&BOUNDED_LENS_VALUE))
                .then(|| crate::restrict::PutFieldRefusal::DerivedCellEdited {
                    field: BOUNDED_LENS_FIELD.to_owned(),
                })
                .into_iter()
                .collect(),
        }
    }
}

/// Independent cardinalities of the bounded lens stage and path carrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundedLensPathCounts {
    /// Atomic stages.
    pub stages: usize,
    /// All words of lengths one, two and three.
    pub words_by_length: [usize; 3],
    /// Boundary-matched words of lengths one, two and three.
    pub composable_by_length: [usize; 3],
    /// `(stage, graph state)` pairs.
    pub single_stage_states: usize,
    /// `(word, graph state)` pairs for boundary-matched words, by length.
    pub word_states_by_length: [usize; 3],
    /// Non-fan atomic stages.
    pub tree_stages: usize,
    /// `(stage, tree state)` pairs.
    pub stage_tree_states: usize,
    /// `(word, tree state)` pairs for boundary-matched words, by length.
    pub tree_word_states_by_length: [usize; 3],
    /// `(word, table state)` pairs for boundary-matched words, by length.
    pub table_word_states_by_length: [usize; 3],
}

/// Independently pinned cardinalities of the L-lenses-17 graph/tree square carrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundedLensTreeSquareCounts {
    /// Atomic-stage tree sources on which both routes are attempted.
    pub bases: usize,
    /// One-step edited views generated from successful tree gets.
    pub edited_views: usize,
    /// Base and edited observations together.
    pub observations: usize,
}

/// Exact finite bound of the L-lenses-17 graph/tree square certificate.
///
/// The base count is independently derived by [`bounded_lens_path_count_certificate`].
/// The edited-view count is the frozen Single-Step Basis census over those
/// bases; the exhaustive differential checks both coordinates separately.
#[must_use]
pub const fn bounded_lens_tree_square_count_certificate() -> BoundedLensTreeSquareCounts {
    BoundedLensTreeSquareCounts {
        bases: 2_548,
        edited_views: 28_864,
        observations: 31_412,
    }
}

/// One base input whose complete tree Single-Step Basis is checked by L-lenses-9
/// and L-lenses-17.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundedLensTreeSquareCase {
    /// Index in [`bounded_lens_stages`].
    pub stage: usize,
    /// Bounded nonfan tree over the stage's source schema.
    pub source: Tree,
}

/// Stream every bounded nonfan bounded lens stage/tree base.
///
/// The consuming exhaustive test checks the base observation and expands its
/// complete reference Single-Step Basis. The independent expanded census is
/// [`bounded_lens_tree_square_count_certificate`].
pub fn for_each_bounded_lens_tree_square_case(mut visit: impl FnMut(BoundedLensTreeSquareCase)) {
    for_each_lens_equivalence_case(|case| {
        if let LensEquivalenceCase::Tree { stage, source } = case {
            visit(BoundedLensTreeSquareCase { stage, source });
        }
    });
}

/// One case in the complete L-lenses-9 graph/tree-route carrier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GraphTreeRouteLawCase {
    /// One bounded lens tree base whose complete Single-Step Basis is expanded.
    Square(BoundedLensTreeSquareCase),
    /// One nonfan required-cell or duplicate-key boundary.
    Validation(TreeValidationCase),
}

/// Stream the bounded nonfan graph/tree square and its named validation boundaries.
pub fn for_each_graph_tree_route_law_case(mut visit: impl FnMut(GraphTreeRouteLawCase)) {
    for_each_bounded_lens_tree_square_case(|case| visit(GraphTreeRouteLawCase::Square(case)));
    for_each_tree_validation_case(|case| {
        if !matches!(case, TreeValidationCase::MalformedFan { .. }) {
            visit(GraphTreeRouteLawCase::Validation(case));
        }
    });
}

/// Independent pinned base-case count of the L-lenses-9 umbrella carrier.
#[must_use]
pub const fn graph_tree_route_law_case_count_certificate() -> usize {
    2_548 + 2
}

/// Independent pinned observation count after expanding each square base.
#[must_use]
pub const fn graph_tree_route_law_observation_count_certificate() -> usize {
    31_412 + 2
}

/// Which categorical or operational path form a certificate case observes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathLawForm {
    /// The atomic path itself, used as the fusion baseline.
    Sequential,
    /// The identity at the source followed by the path.
    LeftIdentity,
    /// The path followed by the identity at the target.
    RightIdentity,
}

/// Carrier on which a path law is evaluated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathLawCarrier {
    /// General graph instances.
    Graph,
    /// Trees in the common graph/tree reference domain.
    Tree,
    /// Finite relational instances.
    Table,
}

/// A named boundary of the table fusion predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableFusionBoundaryWitness {
    /// A noninjective second-stage column map changes the collision winner.
    ColumnMapInjectivity,
    /// A protocol change across a structural first stage before a
    /// second-stage predicate. It is admitted: the predicate reads the
    /// finite rows the first stage copies, never a typed placeholder for an
    /// absent cell, so fused and atomic executions refuse and succeed alike.
    ProtocolDrift,
    /// The middle schema imposes required-value validation.
    RequiredValueValidation,
    /// Bundled target-only table, relation and column subcases have no reverse
    /// source carrier.
    TargetOnlyRelationalCarrier,
}

/// One coordinate of the quotient used at a path's shared schema boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathBoundaryWitness {
    /// Validation annotations may differ while the structural boundary agrees.
    ValidationAnnotations,
    /// Protocol identity is part of the shared boundary.
    ProtocolMismatch,
    /// Bundled vertex, edge and hyper-edge subcases show that all three key
    /// sets are part of the shared boundary.
    StructuralKeyMismatch,
}

/// A named boundary of the tree-fusion predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeFusionBoundaryWitness {
    /// A structural identity followed by a value-layer stage fuses soundly.
    StructuralIdentityBeforeValueLayer,
    /// A target-only vertex has no reverse source carrier.
    TargetOnlyReverseCarrier,
    /// A target-only direct edge has no reverse source carrier.
    TargetOnlyDirectEdge,
    /// A lossy first stage must preserve the staged put-error order.
    StagedErrorPrecedence,
    /// The second stage must retain validation of its middle representation.
    SecondMiddleRepresentationValidation,
    /// Declared remaps can acquire an edited anchor outside the target schema.
    OutsideSchemaEditedAnchor,
    /// Raw remap entries outside both schemas still affect the reverse map.
    ExtraneousReverseMapEntry,
    /// A second-stage value layer at an undeclared anchor cannot be fused away.
    UndeclaredValueLayerAnchor,
}

/// One case in the combined path-category and fusion certificate.
///
/// Words and source states are represented by their stable indices in the
/// bounded lens enumeration. This keeps the carrier streaming: enumerating two million
/// cases does not clone their graph, tree and table payloads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PathLawCase {
    /// One boundary-matched word under left identity.
    LeftIdentity {
        /// Boundary-matched word in atomic-stage index coordinates.
        word: Vec<usize>,
    },
    /// One boundary-matched word under right identity.
    RightIdentity {
        /// Boundary-matched word in atomic-stage index coordinates.
        word: Vec<usize>,
    },
    /// One ordered triple, including triples with mismatched boundaries.
    Associativity {
        /// Ordered atomic-stage indices.
        stages: [usize; 3],
    },
    /// One operational path/source case.
    Operational {
        /// The path form being observed.
        form: PathLawForm,
        /// The carrier being observed.
        carrier: PathLawCarrier,
        /// A boundary-matched word.
        word: Vec<usize>,
        /// Stable index in the bounded source enumeration for the first stage.
        source: usize,
    },
    /// One independent named table-fusion boundary witness.
    TableFusionBoundary(TableFusionBoundaryWitness),
    /// One independent named path-boundary quotient witness.
    PathBoundary(PathBoundaryWitness),
    /// One independent named positive or refusing tree-fusion witness.
    TreeFusionBoundary(TreeFusionBoundaryWitness),
}

fn bounded_lens_composable_words(stages: &[BoundedLensStage]) -> Vec<Vec<usize>> {
    let mut words = Vec::new();
    let mut layer: Vec<Vec<usize>> = vec![Vec::new()];
    for _ in 0..3 {
        layer = layer
            .iter()
            .flat_map(|prefix| {
                (0..stages.len()).map(move |stage| {
                    let mut word = prefix.clone();
                    word.push(stage);
                    word
                })
            })
            .collect();
        words.extend(
            layer
                .iter()
                .filter(|word| {
                    word.windows(2)
                        .all(|pair| stages[pair[0]].target == stages[pair[1]].source)
                })
                .cloned(),
        );
    }
    words
}

/// Stream the combined finite carrier for L-lenses-13 through L-lenses-16.
///
/// The categorical component contains every boundary-matched word for each
/// unit law and every ordered triple for associativity. The operational
/// component contains the sequential, left-unit and right-unit graph paths,
/// plus the common-domain tree and table fusion paths. Four named witnesses
/// cover table-fusion boundaries that the column-free bounded lens tables cannot
/// express, three named witnesses cover the exact shared-schema quotient, and
/// eight named witnesses cover the positive and refusing tree-fusion
/// boundaries. The target-only table witness bundles its table, relation and
/// column coordinates; the structural-key witness likewise bundles its
/// vertex, edge and hyper-edge coordinates. Bundling keeps the named-case
/// cardinality stable while retaining each coordinate as an executable
/// subcase.
pub fn for_each_path_law_case(mut visit: impl FnMut(PathLawCase)) {
    let stages = bounded_lens_stages();
    let words = bounded_lens_composable_words(&stages);
    for word in &words {
        visit(PathLawCase::LeftIdentity { word: word.clone() });
        visit(PathLawCase::RightIdentity { word: word.clone() });
    }
    for first in 0..stages.len() {
        for second in 0..stages.len() {
            for third in 0..stages.len() {
                visit(PathLawCase::Associativity {
                    stages: [first, second, third],
                });
            }
        }
    }
    for word in &words {
        let first = &stages[word[0]];
        let graph_sources = if first.source == bounded_lens_fan_schema() {
            bounded_lens_fan_state_count()
        } else {
            bounded_lens_graph_state_count(&first.source)
        };
        for source in 0..graph_sources {
            for form in [
                PathLawForm::Sequential,
                PathLawForm::LeftIdentity,
                PathLawForm::RightIdentity,
            ] {
                visit(PathLawCase::Operational {
                    form,
                    carrier: PathLawCarrier::Graph,
                    word: word.clone(),
                    source,
                });
            }
        }
        if first.source != bounded_lens_fan_schema() {
            for source in 0..bounded_lens_tree_state_count(&first.source) {
                visit(PathLawCase::Operational {
                    form: PathLawForm::Sequential,
                    carrier: PathLawCarrier::Tree,
                    word: word.clone(),
                    source,
                });
            }
            for source in 0..bounded_lens_table_state_count(&first.source) {
                visit(PathLawCase::Operational {
                    form: PathLawForm::Sequential,
                    carrier: PathLawCarrier::Table,
                    word: word.clone(),
                    source,
                });
            }
        }
    }
    for witness in [
        TableFusionBoundaryWitness::ColumnMapInjectivity,
        TableFusionBoundaryWitness::ProtocolDrift,
        TableFusionBoundaryWitness::RequiredValueValidation,
        TableFusionBoundaryWitness::TargetOnlyRelationalCarrier,
    ] {
        visit(PathLawCase::TableFusionBoundary(witness));
    }
    for witness in [
        PathBoundaryWitness::ValidationAnnotations,
        PathBoundaryWitness::ProtocolMismatch,
        PathBoundaryWitness::StructuralKeyMismatch,
    ] {
        visit(PathLawCase::PathBoundary(witness));
    }
    for witness in [
        TreeFusionBoundaryWitness::StructuralIdentityBeforeValueLayer,
        TreeFusionBoundaryWitness::TargetOnlyReverseCarrier,
        TreeFusionBoundaryWitness::TargetOnlyDirectEdge,
        TreeFusionBoundaryWitness::StagedErrorPrecedence,
        TreeFusionBoundaryWitness::SecondMiddleRepresentationValidation,
        TreeFusionBoundaryWitness::OutsideSchemaEditedAnchor,
        TreeFusionBoundaryWitness::ExtraneousReverseMapEntry,
        TreeFusionBoundaryWitness::UndeclaredValueLayerAnchor,
    ] {
        visit(PathLawCase::TreeFusionBoundary(witness));
    }
}

/// Independent arithmetic cardinality of [`for_each_path_law_case`].
#[must_use]
pub fn path_law_case_count_certificate() -> usize {
    let counts = bounded_lens_path_count_certificate();
    2 * counts.composable()
        + counts.stages.pow(3)
        + 3 * counts.word_states()
        + counts.tree_word_states()
        + counts.table_word_states()
        + 4
        + 3
        + 8
}

impl BoundedLensPathCounts {
    /// Total number of words.
    #[must_use]
    pub const fn words(self) -> usize {
        self.words_by_length[0] + self.words_by_length[1] + self.words_by_length[2]
    }

    /// Total number of boundary-matched words.
    #[must_use]
    pub const fn composable(self) -> usize {
        self.composable_by_length[0] + self.composable_by_length[1] + self.composable_by_length[2]
    }

    /// Total number of boundary-matched `(word, graph state)` pairs.
    #[must_use]
    pub const fn word_states(self) -> usize {
        self.word_states_by_length[0]
            + self.word_states_by_length[1]
            + self.word_states_by_length[2]
    }

    /// Total number of boundary-matched `(word, tree state)` pairs.
    #[must_use]
    pub const fn tree_word_states(self) -> usize {
        self.tree_word_states_by_length[0]
            + self.tree_word_states_by_length[1]
            + self.tree_word_states_by_length[2]
    }

    /// Total number of boundary-matched `(word, table state)` pairs.
    #[must_use]
    pub const fn table_word_states(self) -> usize {
        self.table_word_states_by_length[0]
            + self.table_word_states_by_length[1]
            + self.table_word_states_by_length[2]
    }
}

/// Compute the bounded lens path counts from endpoint products and the independent
/// graph/tree state formulae. This does not enumerate words.
#[must_use]
pub fn bounded_lens_path_count_certificate() -> BoundedLensPathCounts {
    let stages = bounded_lens_stages();
    let count = stages.len();
    let mut paths = vec![1_usize; count];
    let state_weights: Vec<usize> = stages
        .iter()
        .map(|stage| {
            if stage.source == bounded_lens_fan_schema() {
                bounded_lens_fan_state_count()
            } else {
                bounded_lens_graph_state_count(&stage.source)
            }
        })
        .collect();
    let mut weighted = state_weights.clone();
    let tree_weights: Vec<usize> = stages
        .iter()
        .map(|stage| {
            if stage.source == bounded_lens_fan_schema() {
                0
            } else {
                bounded_lens_tree_state_count(&stage.source)
            }
        })
        .collect();
    let table_weights: Vec<usize> = stages
        .iter()
        .map(|stage| {
            if stage.source == bounded_lens_fan_schema() {
                0
            } else {
                bounded_lens_table_state_count(&stage.source)
            }
        })
        .collect();
    let mut tree_weighted = tree_weights.clone();
    let mut table_weighted = table_weights.clone();
    let mut composable_by_length = [count, 0, 0];
    let mut word_states_by_length = [state_weights.iter().sum(), 0, 0];
    let mut tree_word_states_by_length = [tree_weights.iter().sum(), 0, 0];
    let mut table_word_states_by_length = [table_weights.iter().sum(), 0, 0];
    for length in 1..3 {
        let mut next_paths = vec![0_usize; count];
        let mut next_weighted = vec![0_usize; count];
        let mut next_tree_weighted = vec![0_usize; count];
        let mut next_table_weighted = vec![0_usize; count];
        for (earlier, left) in stages.iter().enumerate() {
            for (later, right) in stages.iter().enumerate() {
                if left.target == right.source {
                    next_paths[later] += paths[earlier];
                    next_weighted[later] += weighted[earlier];
                    next_tree_weighted[later] += tree_weighted[earlier];
                    next_table_weighted[later] += table_weighted[earlier];
                }
            }
        }
        composable_by_length[length] = next_paths.iter().sum();
        word_states_by_length[length] = next_weighted.iter().sum();
        tree_word_states_by_length[length] = next_tree_weighted.iter().sum();
        table_word_states_by_length[length] = next_table_weighted.iter().sum();
        paths = next_paths;
        weighted = next_weighted;
        tree_weighted = next_tree_weighted;
        table_weighted = next_table_weighted;
    }
    let tree_stages: Vec<&BoundedLensStage> = stages
        .iter()
        .filter(|stage| stage.source != bounded_lens_fan_schema())
        .collect();
    BoundedLensPathCounts {
        stages: count,
        words_by_length: [count, count * count, count * count * count],
        composable_by_length,
        single_stage_states: state_weights.iter().sum(),
        word_states_by_length,
        tree_stages: tree_stages.len(),
        stage_tree_states: tree_stages
            .iter()
            .map(|stage| bounded_lens_tree_state_count(&stage.source))
            .sum(),
        tree_word_states_by_length,
        table_word_states_by_length,
    }
}

/// One one-step edit of a bounded lens view: its family and the edited view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundedLensEdit {
    /// The Single-Step Basis family.
    pub mutation: crate::lens::Mutation,
    /// The edited view.
    pub view: Graph,
}

/// The fresh-id rule: `max(floor, 1 + max(taken))`, the floor when nothing
/// is taken, saturating at `u32::MAX` (which the caller then cannot use).
fn fresh_id<'a>(taken: impl Iterator<Item = &'a u32>, floor: u32) -> u32 {
    taken
        .max()
        .map_or(floor, |largest| floor.max(largest.saturating_add(1)))
}

/// Every one-step edit of a bounded lens graph view.
///
/// The edits of `view` over `target`, against `complement`, are, in
/// Single-Step Basis family order: value
/// toggles, field toggles, a fresh node at each target vertex, node
/// removals (with incident edges), node relabels, a fresh edge for each
/// typed candidate, edge removals, reconnections, edge relabels, then the
/// negative families (synthesized removals and value edits, a node and an
/// edge at each reserved id, and for fan states each fan edge removed).
///
/// A fresh node or edge takes the fresh-id rule's id over the view,
/// reserved and synthesized ids and the complement's floor.
#[must_use]
pub fn bounded_lens_graph_edits(
    view: &Graph,
    target: &Schema,
    complement: &crate::restrict::Complement,
) -> Vec<BoundedLensEdit> {
    let mut out = Vec::new();
    bounded_lens_node_edits(view, target, complement, &mut out);
    bounded_lens_edge_edits(view, target, complement, &mut out);
    bounded_lens_negative_edits(view, complement, &mut out);
    out
}

/// The node families of [`bounded_lens_graph_edits`]: value and field toggles,
/// fresh nodes, removals and relabels.
fn bounded_lens_node_edits(
    view: &Graph,
    target: &Schema,
    complement: &crate::restrict::Complement,
    out: &mut Vec<BoundedLensEdit>,
) {
    use crate::lens::Mutation as M;
    let mut push = |mutation: M, view: Graph| out.push(BoundedLensEdit { mutation, view });
    let anchors: Vec<&str> = target.vertices.keys().map(String::as_str).collect();
    let synthesized = |id: &u32| complement.synthesized_nodes.contains_key(id);
    for (id, node) in &view.nodes {
        if synthesized(id) {
            continue;
        }
        let mut edited = view.clone();
        let target_node = edited.nodes.get_mut(id).unwrap_or_else(|| unreachable!());
        target_node.value = if node.value.is_some() {
            None
        } else {
            Some(crate::value::Presence::Present(BOUNDED_LENS_VALUE))
        };
        push(M::ValueEdit, edited);
    }
    for (id, node) in &view.nodes {
        if synthesized(id) {
            continue;
        }
        let mut edited = view.clone();
        let fields = &mut edited
            .nodes
            .get_mut(id)
            .unwrap_or_else(|| unreachable!())
            .fields;
        if node.fields.contains_key(BOUNDED_LENS_FIELD) {
            fields.remove(BOUNDED_LENS_FIELD);
        } else {
            fields.insert(BOUNDED_LENS_FIELD.to_owned(), BOUNDED_LENS_VALUE);
        }
        push(M::FieldEdit, edited);
    }
    let fresh_node = fresh_id(
        view.nodes
            .keys()
            .chain(complement.dropped_nodes.keys())
            .chain(complement.synthesized_nodes.keys()),
        complement.floor.0,
    );
    for anchor in &anchors {
        let mut edited = view.clone();
        edited
            .nodes
            .insert(fresh_node, Node::new(fresh_node, anchor));
        push(M::AddNode, edited);
    }
    for id in view.nodes.keys() {
        if synthesized(id) {
            continue;
        }
        let mut edited = view.clone();
        edited.nodes.remove(id);
        edited
            .edges
            .retain(|_, edge| edge.src != *id && edge.tgt != *id);
        push(M::RemoveNode, edited);
    }
    for (id, node) in &view.nodes {
        if synthesized(id) {
            continue;
        }
        for anchor in &anchors {
            if *anchor == node.anchor {
                continue;
            }
            let mut edited = view.clone();
            (*anchor).clone_into(
                &mut edited
                    .nodes
                    .get_mut(id)
                    .unwrap_or_else(|| unreachable!())
                    .anchor,
            );
            push(M::RelabelNode, edited);
        }
    }
}

/// The edge families of [`bounded_lens_graph_edits`]: fresh edges, removals,
/// reconnections and relabels.
fn bounded_lens_edge_edits(
    view: &Graph,
    target: &Schema,
    complement: &crate::restrict::Complement,
    out: &mut Vec<BoundedLensEdit>,
) {
    use crate::lens::Mutation as M;
    let mut push = |mutation: M, view: Graph| out.push(BoundedLensEdit { mutation, view });
    let fresh_edge = fresh_id(
        view.edges
            .keys()
            .chain(complement.dropped_edges.keys())
            .chain(complement.synthesized_edges.keys()),
        complement.floor.1,
    );
    let typed = |src: u32, tgt: u32| -> Vec<SEdge> {
        let (Some(s), Some(t)) = (view.nodes.get(&src), view.nodes.get(&tgt)) else {
            return Vec::new();
        };
        target
            .edges
            .iter()
            .filter(|edge| edge.src == s.anchor && edge.tgt == t.anchor)
            .cloned()
            .collect()
    };
    for src in view.nodes.keys() {
        for tgt in view.nodes.keys() {
            for label in typed(*src, *tgt) {
                let mut edited = view.clone();
                edited.edges.insert(
                    fresh_edge,
                    GEdge {
                        src: *src,
                        tgt: *tgt,
                        label,
                        position: None,
                    },
                );
                push(M::AddEdge, edited);
            }
        }
    }
    let synthesized_edge = |id: &u32| complement.synthesized_edges.contains_key(id);
    for id in view.edges.keys() {
        if synthesized_edge(id) {
            continue;
        }
        let mut edited = view.clone();
        edited.edges.remove(id);
        push(M::RemoveEdge, edited);
    }
    for (id, edge) in &view.edges {
        if synthesized_edge(id) {
            continue;
        }
        for src in view.nodes.keys() {
            for tgt in view.nodes.keys() {
                if (*src, *tgt) == (edge.src, edge.tgt) || !typed(*src, *tgt).contains(&edge.label)
                {
                    continue;
                }
                let mut edited = view.clone();
                let moved = edited.edges.get_mut(id).unwrap_or_else(|| unreachable!());
                moved.src = *src;
                moved.tgt = *tgt;
                push(M::Reconnect, edited);
            }
        }
    }
    for (id, edge) in &view.edges {
        if synthesized_edge(id) {
            continue;
        }
        for label in typed(edge.src, edge.tgt) {
            if label == edge.label {
                continue;
            }
            let mut edited = view.clone();
            edited
                .edges
                .get_mut(id)
                .unwrap_or_else(|| unreachable!())
                .label = label;
            push(M::RelabelEdge, edited);
        }
    }
}

/// The negative families of [`bounded_lens_graph_edits`].
fn bounded_lens_negative_edits(
    view: &Graph,
    complement: &crate::restrict::Complement,
    out: &mut Vec<BoundedLensEdit>,
) {
    use crate::lens::Mutation as M;
    let mut push = |mutation: M, view: Graph| out.push(BoundedLensEdit { mutation, view });
    for id in complement.synthesized_nodes.keys() {
        if view.nodes.contains_key(id) {
            let mut removed = view.clone();
            removed.nodes.remove(id);
            removed
                .edges
                .retain(|_, edge| edge.src != *id && edge.tgt != *id);
            push(M::RemoveSynthesized, removed);
        }
    }
    for id in complement.synthesized_edges.keys() {
        if view.edges.contains_key(id) {
            let mut removed = view.clone();
            removed.edges.remove(id);
            push(M::RemoveSynthesized, removed);
        }
    }
    for id in complement.synthesized_nodes.keys() {
        if let Some(node) = view.nodes.get(id) {
            let mut edited = view.clone();
            edited
                .nodes
                .get_mut(id)
                .unwrap_or_else(|| unreachable!())
                .value = if node.value.is_some() {
                None
            } else {
                Some(crate::value::Presence::Present(BOUNDED_LENS_VALUE))
            };
            push(M::EditSynthesized, edited);
        }
    }
    for (id, dropped) in &complement.dropped_nodes {
        let mut edited = view.clone();
        edited.nodes.insert(*id, Node::new(*id, &dropped.anchor));
        push(M::ReservedIdReuse, edited);
    }
    for (id, dropped) in &complement.dropped_edges {
        if view.nodes.contains_key(&dropped.src) && view.nodes.contains_key(&dropped.tgt) {
            let mut edited = view.clone();
            edited.edges.insert(*id, dropped.clone());
            push(M::ReservedIdReuse, edited);
        }
    }
    for (id, edge) in &view.edges {
        if crate::restrict::is_fan_kind(&edge.label.kind) {
            let mut edited = view.clone();
            edited.edges.remove(id);
            push(M::MalformedFan, edited);
        }
    }
}

/// Independent per-view count of [`bounded_lens_graph_edits`].
///
/// The count is computed from the sizes of the view and complement: for `n` non-synthesized nodes, `t` target vertices,
/// typed candidate count `c`, and so on, the sum of the family sizes.
#[must_use]
pub fn bounded_lens_graph_edit_count(
    view: &Graph,
    target: &Schema,
    complement: &crate::restrict::Complement,
) -> usize {
    let plain_nodes: Vec<&Node> = view
        .nodes
        .iter()
        .filter(|(id, _)| !complement.synthesized_nodes.contains_key(id))
        .map(|(_, node)| node)
        .collect();
    let n = plain_nodes.len();
    let t = target.vertices.len();
    let typed_count = |src: &Node, tgt: &Node| {
        target
            .edges
            .iter()
            .filter(|edge| edge.src == src.anchor && edge.tgt == tgt.anchor)
            .count()
    };
    let all_nodes: Vec<&Node> = view.nodes.values().collect();
    let candidates: usize = all_nodes
        .iter()
        .map(|s| all_nodes.iter().map(|t| typed_count(s, t)).sum::<usize>())
        .sum();
    let plain_edges: Vec<&GEdge> = view
        .edges
        .iter()
        .filter(|(id, _)| !complement.synthesized_edges.contains_key(id))
        .map(|(_, edge)| edge)
        .collect();
    let mut reconnects = 0;
    let mut relabels = 0;
    for edge in &plain_edges {
        let pairs = all_nodes
            .iter()
            .flat_map(|s| all_nodes.iter().map(move |t| (*s, *t)))
            .filter(|(s, t)| {
                s.anchor == edge.label.src
                    && t.anchor == edge.label.tgt
                    && target.edges.contains(&edge.label)
            })
            .count();
        reconnects += pairs.saturating_sub(1);
        let (Some(s), Some(t)) = (view.nodes.get(&edge.src), view.nodes.get(&edge.tgt)) else {
            continue;
        };
        relabels +=
            typed_count(s, t).saturating_sub(usize::from(target.edges.contains(&edge.label)));
    }
    let relabel_nodes: usize = plain_nodes
        .iter()
        .map(|node| t - usize::from(target.vertices.contains_key(&node.anchor)))
        .sum();
    let synth_nodes = complement
        .synthesized_nodes
        .keys()
        .filter(|id| view.nodes.contains_key(id))
        .count();
    let synth_edges = complement
        .synthesized_edges
        .keys()
        .filter(|id| view.edges.contains_key(id))
        .count();
    let reserved_edges = complement
        .dropped_edges
        .values()
        .filter(|edge| view.nodes.contains_key(&edge.src) && view.nodes.contains_key(&edge.tgt))
        .count();
    let fan_edges = view
        .edges
        .values()
        .filter(|edge| crate::restrict::is_fan_kind(&edge.label.kind))
        .count();
    2 * n
        + t
        + n
        + relabel_nodes
        + candidates
        + plain_edges.len()
        + reconnects
        + relabels
        + 2 * synth_nodes
        + synth_edges
        + complement.dropped_nodes.len()
        + reserved_edges
        + fan_edges
}

#[cfg(test)]
mod tests {
    use super::{
        BOUNDED_LENS_FIELD, BoundedLensAddField, LensEquivalenceCase, Node, PartialLens,
        bounded_lens_path_count_certificate, bounded_lens_stages,
        bounded_lens_tree_square_count_certificate, derived_writer_count_certificate,
        for_each_bounded_lens_tree_square_case, for_each_derived_writer_fixture,
        for_each_graph_put_law_case, for_each_graph_tree_route_law_case,
        for_each_lens_equivalence_case, for_each_lens_law_case,
        for_each_table_complement_construction, for_each_table_complement_law_case,
        for_each_tree_put_law_case, graph_put_law_case_count_certificate,
        graph_tree_route_law_case_count_certificate,
        graph_tree_route_law_observation_count_certificate, last_explicit_writer_count_certificate,
        lens_law_case_count_certificate, partial_lens_count_certificate, partial_lens_histogram,
        table_complement_construction_count_certificate, table_complement_law_count_certificate,
        tree_put_law_case_count_certificate, writer_count_certificate,
    };
    use crate::restrict::{PutFieldRefusal, ValueLayer};

    /// `GetPut` and `WeakPutGet` do not imply `PutTwice`: put `(1, 2)` gives
    /// source 0, whose complement is 0, and put `(1, 0)` is undefined.
    #[test]
    fn put_twice_is_not_implied_by_get_put_and_weak_put_get() {
        let counterexample = PartialLens {
            get: [(0, 0), (0, 1)],
            put: [Some(0), Some(1), Some(0), None, Some(1), Some(0)],
        };
        assert!(counterexample.get_put());
        assert!(counterexample.weak_put_get());
        assert!(!counterexample.put_twice());
        assert_eq!(counterexample.put(1, 2), Some(0));
        assert_eq!(counterexample.get_table()[0], (0, 0));
        assert_eq!(counterexample.put(1, 0), None);
    }

    #[test]
    fn the_partial_lens_histogram_is_exact() {
        let histogram = partial_lens_histogram();
        assert_eq!(histogram.total, partial_lens_count_certificate());
        assert_eq!(histogram.total, 21_870);
        assert_eq!(histogram.get_put, 2_430);
        assert_eq!(histogram.weak_put_get, 5_388);
        assert_eq!(histogram.exact_put_get, 1_476);
        assert_eq!(histogram.put_twice, 3_942);
        assert_eq!(histogram.get_put_and_weak_put_get, 1_104);
        assert_eq!(histogram.get_put_and_weak_put_get_without_put_twice, 312);
        assert_eq!(histogram.get_put_and_exact_put_get_without_put_twice, 0);
    }

    #[test]
    fn the_writer_carrier_has_its_certified_counts() {
        assert_eq!(writer_count_certificate(), (9, 81, 180));
        assert_eq!(last_explicit_writer_count_certificate(), 36);
        let mut derived = 0;
        for_each_derived_writer_fixture(|_| derived += 1);
        assert_eq!(derived, derived_writer_count_certificate());
        assert_eq!(derived, 2);
    }

    #[test]
    fn the_table_complement_construction_certificate_is_exact() {
        let mut names = Vec::new();
        for_each_table_complement_construction(|construction| names.push(construction.name));
        assert_eq!(
            names.len(),
            table_complement_construction_count_certificate()
        );
        assert_eq!(names.len(), 7);
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 7, "construction names are unique");
    }

    #[test]
    fn the_table_complement_law_certificate_is_exact() {
        let mut cases = 0;
        for_each_table_complement_law_case(|_| cases += 1);
        assert_eq!(cases, table_complement_law_count_certificate());
        assert_eq!(cases, 9_938);
    }

    #[test]
    fn add_field_refuses_an_inserted_node_that_omits_the_derived_field() {
        let node = Node::new(0, "a");
        assert_eq!(
            BoundedLensAddField.restore(&node, None, None),
            crate::restrict::Restored {
                fields: std::collections::BTreeMap::new(),
                value: None,
                refusals: vec![PutFieldRefusal::DerivedCellEdited {
                    field: BOUNDED_LENS_FIELD.to_owned(),
                }],
            }
        );
    }

    #[test]
    fn the_bounded_lens_stage_and_path_census_is_exact() {
        let stages = bounded_lens_stages();
        let names: Vec<&str> = stages.iter().map(|stage| stage.name.as_str()).collect();
        assert_eq!(stages.len(), 31);
        assert_eq!(names.iter().filter(|name| **name == "DropF").count(), 1);
        assert_eq!(names.iter().filter(|name| **name == "ReadF").count(), 1);
        assert_eq!(names.iter().filter(|name| **name == "Op").count(), 1);
        let certificate = bounded_lens_path_count_certificate();
        assert_eq!(certificate.stages, 31);
        assert_eq!(certificate.words_by_length, [31, 961, 29_791]);
        assert_eq!(certificate.words(), 30_783);
        assert_eq!(certificate.composable_by_length, [31, 93, 413]);
        assert_eq!(certificate.composable(), 537);
        assert_eq!(certificate.single_stage_states, 144_397);
        assert_eq!(
            certificate.word_states_by_length,
            [144_397, 182_833, 291_373]
        );
        assert_eq!(certificate.word_states(), 618_603);
        assert_eq!(certificate.tree_stages, 29);
        assert_eq!(certificate.stage_tree_states, 2_548);
        assert_eq!(
            certificate.tree_word_states_by_length,
            [2_548, 3_876, 9_172]
        );
        assert_eq!(certificate.tree_word_states(), 15_596);
        assert_eq!(
            certificate.table_word_states_by_length,
            [21_701, 27_561, 51_549]
        );
        assert_eq!(certificate.table_word_states(), 100_811);

        let mut lens_equivalence_bases = [0_usize; 3];
        for_each_lens_equivalence_case(|case| match case {
            LensEquivalenceCase::Graph { .. } => lens_equivalence_bases[0] += 1,
            LensEquivalenceCase::Tree { .. } => lens_equivalence_bases[1] += 1,
            LensEquivalenceCase::Table(_) => lens_equivalence_bases[2] += 1,
        });
        assert_eq!(lens_equivalence_bases, [144_397, 2_548, 9_921]);

        let mut graph_put_cases = 0_usize;
        for_each_graph_put_law_case(|_| graph_put_cases += 1);
        assert_eq!(graph_put_cases, graph_put_law_case_count_certificate());

        let mut tree_put_cases = 0_usize;
        for_each_tree_put_law_case(|_| tree_put_cases += 1);
        assert_eq!(tree_put_cases, tree_put_law_case_count_certificate());

        let mut law_cases = 0_usize;
        for_each_lens_law_case(|_| law_cases += 1);
        assert_eq!(law_cases, lens_law_case_count_certificate());

        let mut tree_square_cases = 0_usize;
        for_each_bounded_lens_tree_square_case(|_| tree_square_cases += 1);
        assert_eq!(tree_square_cases, certificate.stage_tree_states);

        let mut graph_tree_route_cases = 0_usize;
        for_each_graph_tree_route_law_case(|_| graph_tree_route_cases += 1);
        assert_eq!(
            graph_tree_route_cases,
            graph_tree_route_law_case_count_certificate()
        );
        assert_eq!(
            graph_tree_route_law_observation_count_certificate(),
            bounded_lens_tree_square_count_certificate().observations + 2
        );
    }
}

/// Vertices of every schema in the elementary protolens carrier.
pub const ELEMENTARY_VERTICES: [&str; 2] = ["a", "b"];
/// The `(kind, name)` labels of the candidate `a -> b` schema edges.
pub const ELEMENTARY_EDGE_LABELS: [(&str, &str); 3] = [("p", "x"), ("p", "y"), ("q", "x")];
/// The two kind assignments of `(a, b)`.
pub const ELEMENTARY_KIND_ASSIGNMENTS: [[&str; 2]; 2] = [["s", "t"], ["s", "s"]];
/// Most edges in a carrier schema.
pub const ELEMENTARY_MAX_SCHEMA_EDGES: usize = 2;
/// Most nodes and edges in a source state.
pub const ELEMENTARY_SOURCE_BOUND: (usize, usize) = (2, 2);
/// Most nodes and edges in a put view.
pub const ELEMENTARY_VIEW_BOUND: (usize, usize) = (2, 1);

/// The elementary protolens alphabet of the L-lenses-21 certificate.
///
/// It has one entry per kind the lens DSL's step alphabet compiles to, with
/// a second parameterization where a kind has a refusal or collision
/// boundary.
///
/// In order: rename sort `s` to the fresh `u` and onto the present `t`;
/// rename operation `p` to the fresh `r` and onto the present `q`; rename
/// edge name `x` to the fresh `z` and onto the present `y`; pull back along
/// the swaps of `s, t` and `p, q`; add and drop an equation; drop the sort
/// `t` by kind and `a` by id; drop operation `p`; drop the edges `a -> b`
/// named `x`; add the sort `c` of kind `t`; add the edge `a -> b` of kind
/// `p` named `w`; add the operation `o` from `a` to `b`.
#[must_use]
pub fn elementary_protolens_alphabet() -> Vec<crate::lens::ElementaryProtolens> {
    use crate::lens::ElementaryProtolens as E;
    let name = |text: &str| text.to_owned();
    let swap = |left: &str, right: &str| {
        BTreeMap::from([(name(left), name(right)), (name(right), name(left))])
    };
    let rename_edge_name = |new: &str| E::RenameEdgeName {
        src: name("a"),
        tgt: name("b"),
        old: name("x"),
        new: name(new),
    };
    vec![
        E::RenameSort {
            old: name("s"),
            new: name("u"),
        },
        E::RenameSort {
            old: name("s"),
            new: name("t"),
        },
        E::RenameOp {
            old: name("p"),
            new: name("r"),
        },
        E::RenameOp {
            old: name("p"),
            new: name("q"),
        },
        rename_edge_name("z"),
        rename_edge_name("y"),
        E::Pullback {
            sorts: swap("s", "t"),
            ops: swap("p", "q"),
        },
        E::AddEquation,
        E::DropEquation,
        E::DropSort(name("t")),
        E::DropSort(name("a")),
        E::DropOp(name("p")),
        E::DropEdge {
            src: name("a"),
            tgt: name("b"),
            name: Some(name("x")),
        },
        E::AddSort {
            sort: name("c"),
            kind: name("t"),
        },
        E::AddEdge(SEdge::new("a", "b", "p", Some("w"))),
        E::AddEdge(SEdge::new("a", "b", "o", Some("o"))),
    ]
}

/// The schemas of the elementary protolens carrier: both vertices under
/// each kind assignment, with each set of at most two candidate edges, in
/// kind-assignment and then edge-subset order.
#[must_use]
pub fn elementary_protolens_schemas() -> Vec<Schema> {
    let labels: Vec<(&str, &str)> = ELEMENTARY_EDGE_LABELS.to_vec();
    let mut out = Vec::new();
    for [a, b] in ELEMENTARY_KIND_ASSIGNMENTS {
        for edges in super::subsets(&labels, ELEMENTARY_MAX_SCHEMA_EDGES) {
            let mut schema = Schema::default()
                .vertex(ELEMENTARY_VERTICES[0], a)
                .vertex(ELEMENTARY_VERTICES[1], b);
            for (kind, edge_name) in edges {
                schema = schema.edge("a", "b", kind, Some(edge_name));
            }
            out.push(schema);
        }
    }
    out
}

/// The schema whose vertices and edges are those of either argument, the
/// carrier of the views put back through a lens from `source` to `target`.
#[must_use]
pub fn elementary_view_schema(source: &Schema, target: &Schema) -> Schema {
    let mut union = source.clone();
    for (vertex, kind) in &target.vertices {
        union
            .vertices
            .entry(vertex.clone())
            .or_insert_with(|| kind.clone());
    }
    union.edges.extend(target.edges.iter().cloned());
    union
}

/// Independent census of the L-lenses-21 certificate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElementaryProtolensCountCertificate {
    /// Kinds in [`elementary_protolens_alphabet`].
    pub kinds: usize,
    /// Schemas in [`elementary_protolens_schemas`].
    pub schemas: usize,
    /// Source states summed over the schemas.
    pub source_states: usize,
    /// `(kind, schema, source)` get cases.
    pub get_cases: usize,
    /// `(kind, schema)` pairs whose precondition fails.
    pub inapplicable: usize,
    /// `(kind, schema)` pairs refused for identifying two edges.
    pub identifying: usize,
    /// `(kind, schema)` pairs that instantiate.
    pub instantiated: usize,
    /// `(kind, schema, source, view)` put cases over instantiated pairs.
    pub put_cases: usize,
}

/// Count the L-lenses-21 carrier from the closed-form state counts and the
/// reference's applicability verdicts, without materializing a state.
#[must_use]
pub fn elementary_protolens_count_certificate() -> ElementaryProtolensCountCertificate {
    elementary_census(&elementary_protolens_alphabet())
}

/// Count an alphabet of elementary kinds over the elementary carrier's
/// schemas from the closed-form state counts and the reference's
/// applicability verdicts.
fn elementary_census(
    alphabet: &[crate::lens::ElementaryProtolens],
) -> ElementaryProtolensCountCertificate {
    let schemas = elementary_protolens_schemas();
    let (source_nodes, source_edges) = ELEMENTARY_SOURCE_BOUND;
    let (view_nodes, view_edges) = ELEMENTARY_VIEW_BOUND;
    let source_counts: Vec<usize> = schemas
        .iter()
        .map(|schema| graph_state_count_up_to(schema, source_nodes, source_edges))
        .collect();
    let source_states: usize = source_counts.iter().sum();
    let (mut inapplicable, mut identifying, mut instantiated, mut put_cases) = (0, 0, 0, 0);
    for kind in alphabet {
        for (schema, sources) in schemas.iter().zip(&source_counts) {
            if !kind.precondition().holds(schema) {
                inapplicable += 1;
                continue;
            }
            match kind.target_and_migration(schema) {
                Err(_) => identifying += 1,
                Ok((target, _)) => {
                    instantiated += 1;
                    let views = elementary_view_schema(schema, &target);
                    put_cases += sources * graph_state_count_up_to(&views, view_nodes, view_edges);
                }
            }
        }
    }
    ElementaryProtolensCountCertificate {
        kinds: alphabet.len(),
        schemas: schemas.len(),
        source_states,
        get_cases: alphabet.len() * source_states,
        inapplicable,
        identifying,
        instantiated,
        put_cases,
    }
}

/// The sort merge alphabet of the L-lenses-26 certificate.
///
/// In order: merge `s` and `t` into the fresh `m`; merge them into `s`
/// itself; merge `s` with itself into `m`, which is a rename; and merge `s`
/// with the absent `u`, which no carrier schema admits.
#[must_use]
pub fn merge_sorts_alphabet() -> Vec<crate::lens::ElementaryProtolens> {
    let merge =
        |first: &str, second: &str, merged: &str| crate::lens::ElementaryProtolens::MergeSorts {
            first: first.to_owned(),
            second: second.to_owned(),
            merged: merged.to_owned(),
        };
    vec![
        merge("s", "t", "m"),
        merge("s", "t", "s"),
        merge("s", "s", "m"),
        merge("s", "u", "m"),
    ]
}

/// Count the L-lenses-26 carrier: the merge alphabet over the elementary
/// carrier's schemas, sources and views.
#[must_use]
pub fn merge_sorts_count_certificate() -> ElementaryProtolensCountCertificate {
    elementary_census(&merge_sorts_alphabet())
}

// ---------------------------------------------------------------------------
// Fused chains, scoped protolenses and sequential composites
// ---------------------------------------------------------------------------

/// The vertices of the fused protolens carrier, with their kinds.
pub const FUSED_VERTICES: [(&str, &str); 3] = [("c", "string"), ("i", "object"), ("p", "object")];
/// The candidate edges of the fused protolens carrier, `(src, tgt, kind,
/// name)`: a path `p -> i -> c` and a direct edge `p -> c`.
pub const FUSED_EDGE_LABELS: [(&str, &str, &str, &str); 3] = [
    ("p", "i", "prop", "i"),
    ("i", "c", "prop", "c"),
    ("p", "c", "prop", "c"),
];
/// Most nodes and edges in a fused-carrier source state.
pub const FUSED_SOURCE_BOUND: (usize, usize) = (3, 2);
/// Most nodes and edges in a source state of the two-step composite carrier.
pub const COMPOSITE_SOURCE_BOUND: (usize, usize) = (2, 1);

/// The schemas of the fused protolens carrier: the three vertices with each
/// subset of the candidate edges, in subset order.
#[must_use]
pub fn fused_protolens_schemas() -> Vec<Schema> {
    let labels: Vec<(&str, &str, &str, &str)> = FUSED_EDGE_LABELS.to_vec();
    super::subsets(&labels, labels.len())
        .into_iter()
        .map(|edges| {
            let mut schema = Schema::default();
            for (vertex, kind) in FUSED_VERTICES {
                schema = schema.vertex(vertex, kind);
            }
            for (src, tgt, kind, name) in edges {
                schema = schema.edge(src, tgt, kind, Some(name));
            }
            schema
        })
        .collect()
}

/// The fused protolens alphabet: the chains the lens DSL's `add_field`,
/// `hoist_field` and `nest_field` steps compile to and the scoped protolenses
/// its `scoped` steps compile to.
///
/// In order: add the integer field `f` under `p` with its default; hoist `c`
/// from under `i` to `p`; nest `c` under a new `m` between `p` and `c`; and
/// scoped at `i`, drop sort `c`, rename sort `string` to `text`, rename the
/// edge `i -> c` named `c` to `d`, drop that edge, and add the sort `z`;
/// scoped at `p`, the fused hoist of `c`; and scoped at `c`, drop sort `c`.
#[must_use]
pub fn fused_protolens_alphabet() -> Vec<crate::lens::ProtolensTerm> {
    use crate::lens::ElementaryProtolens as E;
    use crate::lens::ProtolensTerm as T;
    let name = |text: &str| text.to_owned();
    let hoist = T::Fused(vec![
        T::Elementary(E::AddEdge(SEdge::new("p", "c", "c", Some("c")))),
        T::Elementary(E::DropSort(name("i"))),
    ]);
    let scoped = |focus: &str, inner: T| T::Scoped {
        focus: name(focus),
        inner: Box::new(inner),
    };
    vec![
        T::Defaulted {
            term: Box::new(T::Fused(vec![
                T::Elementary(E::AddSort {
                    sort: name("f"),
                    kind: name("integer"),
                }),
                T::Elementary(E::AddEdge(SEdge::new("p", "f", "prop", Some("f")))),
            ])),
            parent: name("p"),
            field: name(BOUNDED_LENS_FIELD),
        },
        hoist.clone(),
        T::Fused(vec![
            T::Elementary(E::AddSort {
                sort: name("m"),
                kind: name("object"),
            }),
            T::Elementary(E::AddEdge(SEdge::new("p", "m", "prop", Some("m")))),
            T::Elementary(E::AddEdge(SEdge::new("m", "c", "prop", Some("c")))),
            T::Elementary(E::DropEdge {
                src: name("p"),
                tgt: name("c"),
                name: Some(name("c")),
            }),
        ]),
        scoped("i", T::Elementary(E::DropSort(name("c")))),
        scoped(
            "i",
            T::Elementary(E::RenameSort {
                old: name("string"),
                new: name("text"),
            }),
        ),
        scoped(
            "i",
            T::Elementary(E::RenameEdgeName {
                src: name("i"),
                tgt: name("c"),
                old: name("c"),
                new: name("d"),
            }),
        ),
        scoped(
            "i",
            T::Elementary(E::DropEdge {
                src: name("i"),
                tgt: name("c"),
                name: Some(name("c")),
            }),
        ),
        scoped(
            "i",
            T::Elementary(E::AddSort {
                sort: name("z"),
                kind: name("string"),
            }),
        ),
        scoped("p", hoist),
        scoped("c", T::Elementary(E::DropSort(name("c")))),
    ]
}

/// The value layer of the fused carrier's `add_field`.
///
/// Get writes [`BOUNDED_LENS_VALUE`] under [`BOUNDED_LENS_FIELD`] on every
/// node anchored at `p` that lacks the field, and put requires an inserted
/// default to stay unedited and removes it, while a field the source
/// already had stays an ordinary editable field.
#[derive(Clone, Copy, Debug, Default)]
pub struct FusedAddFieldDefault;

impl crate::restrict::ValueLayer for FusedAddFieldDefault {
    fn canonical_semantics(&self) -> crate::restrict::ValueLayerSemantics {
        crate::restrict::ValueLayerSemantics {
            domain: "panproto-reference/fused-add-field-default",
            version: 1,
            canonical_payload: Vec::new(),
        }
    }

    fn survives(&self, _: &Graph, _: &Node) -> Result<bool, crate::restrict::PredicateRefusal> {
        Ok(true)
    }

    fn transform(
        &self,
        _: &Graph,
        node: &Node,
    ) -> Result<
        (BTreeMap<String, Value>, Option<crate::value::Presence>),
        crate::restrict::LayerRefusal,
    > {
        let mut fields = node.fields.clone();
        if node.anchor == "p" {
            fields
                .entry(BOUNDED_LENS_FIELD.to_owned())
                .or_insert(BOUNDED_LENS_VALUE);
        }
        Ok((fields, node.value.clone()))
    }

    fn restore(
        &self,
        view: &Node,
        original_fields: Option<&BTreeMap<String, Value>>,
        _: Option<&Option<crate::value::Presence>>,
    ) -> crate::restrict::Restored {
        if view.anchor != "p" {
            return crate::restrict::Restored::admitted(view.fields.clone(), view.value.clone());
        }
        default_field_restored(view, original_fields)
    }
}

/// The value layer a fused-carrier term is instantiated with:
/// [`FusedAddFieldDefault`] for a defaulted term, none otherwise.
#[must_use]
pub fn fused_protolens_layer(
    term: &crate::lens::ProtolensTerm,
) -> &'static dyn crate::restrict::ValueLayer {
    if matches!(term, crate::lens::ProtolensTerm::Defaulted { .. }) {
        &FusedAddFieldDefault
    } else {
        &crate::restrict::NoValueLayer
    }
}

/// The views a put case of a lens instance puts back: the get view itself,
/// then its one-step edits ([`bounded_lens_graph_edits`]) over the target.
#[must_use]
pub fn put_views_of(
    view: &Graph,
    target: &Schema,
    complement: &crate::restrict::Complement,
) -> Vec<Graph> {
    std::iter::once(view.clone())
        .chain(
            bounded_lens_graph_edits(view, target, complement)
                .into_iter()
                .map(|edit| edit.view),
        )
        .collect()
}

/// Census of a protolens instance carrier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProtolensCarrierCertificate {
    /// Terms (or term pairs) in the alphabet.
    pub kinds: usize,
    /// Schemas in the carrier.
    pub schemas: usize,
    /// Source states summed over the schemas.
    pub source_states: usize,
    /// `(kind, schema, source)` get cases.
    pub get_cases: usize,
    /// `(kind, schema)` pairs some precondition refuses.
    pub inapplicable: usize,
    /// `(kind, schema)` pairs refused for identifying two edges.
    pub identifying: usize,
    /// `(kind, schema)` pairs that instantiate.
    pub instantiated: usize,
    /// Instantiated get cases whose get refuses.
    pub get_refusals: usize,
    /// `(kind, schema, source, view)` put cases: the view and each of its
    /// one-step edits, for every instantiated get case whose get succeeds.
    pub put_cases: usize,
}

impl ProtolensCarrierCertificate {
    const fn tally(&mut self, refusal: &crate::lens::TermRefusal) {
        match refusal {
            crate::lens::TermRefusal::Inapplicable => self.inapplicable += 1,
            crate::lens::TermRefusal::Elementary(_) => self.identifying += 1,
        }
    }
}

/// One put case's count: the get view and its one-step edits, from the
/// closed-form edit count.
fn put_case_count(
    view: &Graph,
    target: &Schema,
    complement: &crate::restrict::Complement,
) -> usize {
    1 + bounded_lens_graph_edit_count(view, target, complement)
}

/// Count the fused protolens carrier: closed-form source counts, the
/// reference's instantiation verdicts, and per source the closed-form count
/// of one-step edits of the reference view.
#[must_use]
pub fn fused_protolens_count_certificate() -> ProtolensCarrierCertificate {
    let alphabet = fused_protolens_alphabet();
    let schemas = fused_protolens_schemas();
    let (nodes, edges) = FUSED_SOURCE_BOUND;
    let mut certificate = ProtolensCarrierCertificate {
        kinds: alphabet.len(),
        schemas: schemas.len(),
        source_states: schemas
            .iter()
            .map(|schema| graph_state_count_up_to(schema, nodes, edges))
            .sum(),
        ..ProtolensCarrierCertificate::default()
    };
    certificate.get_cases = certificate.kinds * certificate.source_states;
    for term in &alphabet {
        for schema in &schemas {
            let protolens = match term.at(schema) {
                Ok(protolens) => protolens,
                Err(refusal) => {
                    certificate.tally(&refusal);
                    continue;
                }
            };
            certificate.instantiated += 1;
            let Ok(plan) =
                crate::restrict::compile(schema, &protolens.target, &protolens.migration)
            else {
                certificate.get_refusals += graph_state_count_up_to(schema, nodes, edges);
                continue;
            };
            let Ok(lens) = crate::lens::GraphLens::new(
                schema,
                &protolens.target,
                &protolens.migration,
                &plan,
                &BTreeMap::new(),
                fused_protolens_layer(term),
            ) else {
                unreachable!("a plan binds the schemas it was compiled for")
            };
            for source in graph_states_up_to(schema, nodes, edges) {
                match lens.get(&source) {
                    Ok((view, complement)) => {
                        certificate.put_cases +=
                            put_case_count(&view, &protolens.target, &complement);
                    }
                    Err(_) => certificate.get_refusals += 1,
                }
            }
        }
    }
    certificate
}

/// The two-step composites of the composite carrier, as pairs of indexes
/// into [`elementary_protolens_alphabet`]: every ordered pair.
#[must_use]
pub fn composite_protolens_pairs() -> Vec<(usize, usize)> {
    let kinds = elementary_protolens_alphabet().len();
    (0..kinds)
        .flat_map(|first| (0..kinds).map(move |second| (first, second)))
        .collect()
}

/// Census of the two-step composite carrier, sequential and fused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompositeCarrierCertificate {
    /// The sequential composites, as [`crate::lens::CompositeLens`].
    pub sequential: ProtolensCarrierCertificate,
    /// The same pairs fused into one lens, as
    /// [`crate::lens::ProtolensTerm::Fused`].
    pub fused: ProtolensCarrierCertificate,
}

/// Count the two-step composite carrier.
///
/// The carrier is the elementary carrier's schemas with sources of at most
/// [`COMPOSITE_SOURCE_BOUND`]. The count uses closed-form source counts, the
/// reference's instantiation verdicts and the closed-form edit counts of the
/// reference views, the sequential put views being edits over the second
/// part's target against its complement.
#[must_use]
pub fn composite_protolens_count_certificate() -> CompositeCarrierCertificate {
    use crate::lens::{CompositeInstantiationError, CompositeLens, ProtolensTerm};
    let alphabet = elementary_protolens_alphabet();
    let pairs = composite_protolens_pairs();
    let schemas = elementary_protolens_schemas();
    let (nodes, edges) = COMPOSITE_SOURCE_BOUND;
    let source_states: usize = schemas
        .iter()
        .map(|schema| graph_state_count_up_to(schema, nodes, edges))
        .sum();
    let base = ProtolensCarrierCertificate {
        kinds: pairs.len(),
        schemas: schemas.len(),
        source_states,
        get_cases: pairs.len() * source_states,
        ..ProtolensCarrierCertificate::default()
    };
    let mut out = CompositeCarrierCertificate {
        sequential: base,
        fused: base,
    };
    for (first, second) in pairs {
        let parts = [
            ProtolensTerm::Elementary(alphabet[first].clone()),
            ProtolensTerm::Elementary(alphabet[second].clone()),
        ];
        for schema in &schemas {
            let sources = graph_states_up_to(schema, nodes, edges);
            match CompositeLens::instantiate(&parts, schema) {
                Err(refusal) => match refusal.error {
                    CompositeInstantiationError::Term(term) => out.sequential.tally(&term),
                    CompositeInstantiationError::Plan(_) => {
                        out.sequential.instantiated += 1;
                        out.sequential.get_refusals += sources.len();
                    }
                },
                Ok(composite) => {
                    out.sequential.instantiated += 1;
                    let Some(target) = composite.target() else {
                        unreachable!("a two-step composite has a target")
                    };
                    for source in &sources {
                        match composite.get(source) {
                            Ok((view, complements)) => {
                                out.sequential.put_cases +=
                                    put_case_count(&view, target, &complements[1]);
                            }
                            Err(_) => out.sequential.get_refusals += 1,
                        }
                    }
                }
            }
            let fused = ProtolensTerm::Fused(parts.to_vec());
            match fused.at(schema) {
                Err(refusal) => out.fused.tally(&refusal),
                Ok(protolens) => {
                    out.fused.instantiated += 1;
                    let Ok(plan) =
                        crate::restrict::compile(schema, &protolens.target, &protolens.migration)
                    else {
                        out.fused.get_refusals += sources.len();
                        continue;
                    };
                    let Ok(lens) = crate::lens::GraphLens::new(
                        schema,
                        &protolens.target,
                        &protolens.migration,
                        &plan,
                        &BTreeMap::new(),
                        &crate::restrict::NoValueLayer,
                    ) else {
                        unreachable!("a plan binds the schemas it was compiled for")
                    };
                    for source in &sources {
                        match lens.get(source) {
                            Ok((view, complement)) => {
                                out.fused.put_cases +=
                                    put_case_count(&view, &protolens.target, &complement);
                            }
                            Err(_) => out.fused.get_refusals += 1,
                        }
                    }
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Sort coercions
// ---------------------------------------------------------------------------

/// The vertices of the sort coercion carrier that carry the coerced kind.
pub const COERCION_VERTICES: [&str; 2] = ["a", "b"];
/// The coerced kind.
pub const COERCED_SORT: &str = "integer";
/// Most nodes and edges in a sort coercion source state.
pub const COERCION_SOURCE_BOUND: (usize, usize) = (2, 2);

/// The schemas of the sort coercion carrier.
///
/// They are `a` of the coerced kind alone, with an edge to `s` of another
/// kind, and with an edge to `b` of the coerced kind. Every vertex of the
/// coerced kind is one of [`COERCION_VERTICES`].
#[must_use]
pub fn coercion_schemas() -> Vec<Schema> {
    let with = |vertex: &str, kind: &str| {
        Schema::default()
            .vertex("a", COERCED_SORT)
            .vertex(vertex, kind)
            .edge("a", vertex, "prop", Some("x"))
    };
    vec![
        Schema::default().vertex("a", COERCED_SORT),
        with("s", "string"),
        with("b", COERCED_SORT),
    ]
}

fn integer_to_string(value: &Value) -> Option<Value> {
    match value {
        Value::Int(integer) => Some(Value::Str(integer.to_string())),
        _ => None,
    }
}

fn string_to_integer(value: &Value) -> Option<Value> {
    match value {
        Value::Str(text) => text.parse::<i64>().ok().map(Value::Int),
        _ => None,
    }
}

fn successor(value: &Value) -> Option<Value> {
    match value {
        Value::Int(integer) => integer.checked_add(1).map(Value::Int),
        _ => None,
    }
}

fn predecessor(value: &Value) -> Option<Value> {
    match value {
        Value::Int(integer) => integer.checked_sub(1).map(Value::Int),
        _ => None,
    }
}

/// The sort coercion alphabet, each a value layer on the coerced kind.
///
/// In order: integer to string with its parse as inverse, declared an
/// isomorphism; successor with predecessor as inverse, declared a
/// retraction; successor with no inverse, declared a projection; and
/// successor with no inverse, declared opaque. The maps are written here
/// on the reference's values, independently of the expression language.
#[must_use]
pub fn coercion_alphabet() -> Vec<crate::lens::SortCoercion> {
    let coercion = |name, forward, inverse| crate::lens::SortCoercion {
        name,
        sort: COERCED_SORT,
        vertices: &COERCION_VERTICES,
        forward,
        inverse,
    };
    vec![
        coercion(
            "iso integer to string",
            integer_to_string as crate::lens::ValueMap,
            Some(string_to_integer as crate::lens::ValueMap),
        ),
        coercion(
            "retraction successor",
            successor,
            Some(predecessor as crate::lens::ValueMap),
        ),
        coercion("projection successor", successor, None),
        coercion("opaque successor", successor, None),
    ]
}

/// Count the sort coercion carrier: closed-form source counts, and per
/// source the closed-form count of one-step edits of the reference view.
#[must_use]
pub fn coercion_count_certificate() -> ProtolensCarrierCertificate {
    let alphabet = coercion_alphabet();
    let schemas = coercion_schemas();
    let (nodes, edges) = COERCION_SOURCE_BOUND;
    let mut certificate = ProtolensCarrierCertificate {
        kinds: alphabet.len(),
        schemas: schemas.len(),
        source_states: schemas
            .iter()
            .map(|schema| graph_state_count_up_to(schema, nodes, edges))
            .sum(),
        ..ProtolensCarrierCertificate::default()
    };
    certificate.get_cases = certificate.kinds * certificate.source_states;
    for coercion in &alphabet {
        for schema in &schemas {
            let (target, migration) = coercion.target_and_migration(schema);
            let Ok(plan) = crate::restrict::compile(schema, &target, &migration) else {
                certificate.get_refusals += graph_state_count_up_to(schema, nodes, edges);
                continue;
            };
            certificate.instantiated += 1;
            let Ok(lens) = crate::lens::GraphLens::new(
                schema,
                &target,
                &migration,
                &plan,
                &BTreeMap::new(),
                coercion,
            ) else {
                unreachable!("a plan binds the schemas it was compiled for")
            };
            for source in graph_states_up_to(schema, nodes, edges) {
                match lens.get(&source) {
                    Ok((view, complement)) => {
                        certificate.put_cases += put_case_count(&view, &target, &complement);
                    }
                    Err(_) => certificate.get_refusals += 1,
                }
            }
        }
    }
    certificate
}

// ---------------------------------------------------------------------------
// Value-level steps
// ---------------------------------------------------------------------------

/// The vertex the value-level steps run at.
pub const VALUE_STEP_PARENT: &str = "p";
/// The fields of the value-level carrier: the read field and the written
/// one.
pub const VALUE_STEP_FIELDS: [&str; 2] = ["n", "d"];
/// The values a source field takes.
pub const VALUE_STEP_SOURCE_VALUES: [i64; 2] = [0, 1];
/// The values an edit writes into a view field.
pub const VALUE_STEP_EDIT_VALUES: [i64; 3] = [0, 1, 2];
/// Most nodes in a value-level source state.
pub const VALUE_STEP_SOURCE_NODES: u32 = 2;

/// The schemas of the value-level carrier: `p` with its attribute `n`, and
/// with its attributes `n` and `d`, each a `prop` edge to a leaf named by
/// the field.
#[must_use]
pub fn value_step_schemas() -> Vec<Schema> {
    let with = |schema: Schema, field: &str| {
        let leaf = format!("{VALUE_STEP_PARENT}.{field}");
        schema
            .vertex(&leaf, "integer")
            .edge(VALUE_STEP_PARENT, &leaf, "prop", Some(field))
    };
    let base = with(
        Schema::default().vertex(VALUE_STEP_PARENT, "object"),
        VALUE_STEP_FIELDS[0],
    );
    vec![base.clone(), with(base, VALUE_STEP_FIELDS[1])]
}

/// Every field map over [`VALUE_STEP_FIELDS`] with values in `values`, in
/// order: each field absent or one of the values.
fn value_step_field_maps(values: &[i64]) -> Vec<BTreeMap<String, Value>> {
    let choices: Vec<Option<i64>> = std::iter::once(None)
        .chain(values.iter().copied().map(Some))
        .collect();
    let mut out = vec![BTreeMap::new()];
    for field in VALUE_STEP_FIELDS {
        out = out
            .into_iter()
            .flat_map(|fields| {
                choices.iter().map(move |choice| {
                    let mut fields = fields.clone();
                    if let Some(value) = choice {
                        fields.insert(field.to_owned(), Value::Int(*value));
                    }
                    fields
                })
            })
            .collect();
    }
    out
}

/// The source states of the value-level carrier: up to
/// [`VALUE_STEP_SOURCE_NODES`] nodes `0, 1, ...` at the parent, each with
/// one of the field maps over [`VALUE_STEP_SOURCE_VALUES`], and no edge.
#[must_use]
pub fn value_step_sources() -> Vec<Graph> {
    let maps = value_step_field_maps(&VALUE_STEP_SOURCE_VALUES);
    let mut out = vec![Graph::default()];
    let mut layer = vec![Graph::default()];
    for id in 0..VALUE_STEP_SOURCE_NODES {
        layer = layer
            .into_iter()
            .flat_map(|graph| {
                maps.iter().map(move |fields| {
                    let mut graph = graph.clone();
                    let mut node = Node::new(id, VALUE_STEP_PARENT);
                    node.fields.clone_from(fields);
                    graph.nodes.insert(id, node);
                    graph
                })
            })
            .collect();
        out.extend(layer.iter().cloned());
    }
    out
}

/// The views a value-level put case puts back.
///
/// Each view node is left as it is or takes one of its edits: a field set
/// to another choice (absent or a value of [`VALUE_STEP_EDIT_VALUES`]), in
/// field and choice order, or the node removed. The views are every
/// combination of these per-node alternatives, in lexicographic order over
/// the nodes in id order, first without and then with a fresh node at the
/// parent; the first is the get view itself.
#[must_use]
pub fn value_step_views(view: &Graph, complement: &crate::restrict::Complement) -> Vec<Graph> {
    let choices: Vec<Option<Value>> = std::iter::once(None)
        .chain(
            VALUE_STEP_EDIT_VALUES
                .iter()
                .map(|value| Some(Value::Int(*value))),
        )
        .collect();
    let mut edited = vec![view.clone()];
    for (id, node) in &view.nodes {
        let mut alternatives: Vec<Option<Node>> = vec![Some(node.clone())];
        for field in VALUE_STEP_FIELDS {
            for choice in &choices {
                if node.fields.get(field) == choice.as_ref() {
                    continue;
                }
                let mut changed = node.clone();
                match choice {
                    Some(value) => {
                        changed.fields.insert(field.to_owned(), value.clone());
                    }
                    None => {
                        changed.fields.remove(field);
                    }
                }
                alternatives.push(Some(changed));
            }
        }
        alternatives.push(None);
        edited = edited
            .into_iter()
            .flat_map(|graph| {
                alternatives.iter().map(move |alternative| {
                    let mut graph = graph.clone();
                    if let Some(changed) = alternative {
                        graph.nodes.insert(*id, changed.clone());
                    } else {
                        graph.nodes.remove(id);
                        graph
                            .edges
                            .retain(|_, edge| edge.src != *id && edge.tgt != *id);
                    }
                    graph
                })
            })
            .collect();
    }
    let fresh = fresh_id(
        view.nodes
            .keys()
            .chain(complement.dropped_nodes.keys())
            .chain(complement.synthesized_nodes.keys()),
        complement.floor.0,
    );
    let added: Vec<Graph> = edited
        .iter()
        .map(|graph| {
            let mut graph = graph.clone();
            graph
                .nodes
                .insert(fresh, Node::new(fresh, VALUE_STEP_PARENT));
            graph
        })
        .collect();
    edited.extend(added);
    edited
}

/// The number of views [`value_step_views`] lists for a view of `nodes`
/// nodes.
///
/// Each node is unchanged, takes one of three other choices for each of two
/// fields or is removed, so eight alternatives per node, with and without
/// the fresh node.
#[must_use]
pub const fn value_step_view_count(nodes: u32) -> usize {
    2 * (VALUE_STEP_FIELDS.len() * VALUE_STEP_EDIT_VALUES.len() + 2).pow(nodes)
}

/// The number of views [`value_step_views`] lists for `view`.
///
/// Each node is unchanged, takes one of the choices for each field other
/// than the one it shows (absent or a value of [`VALUE_STEP_EDIT_VALUES`])
/// or is removed, with and without the fresh node. A node whose fields
/// show only choices has [`value_step_view_count`]'s eight alternatives.
#[must_use]
pub fn value_step_view_count_of(view: &Graph) -> usize {
    let choices = 1 + VALUE_STEP_EDIT_VALUES.len();
    let alternatives = |node: &Node| {
        2 + VALUE_STEP_FIELDS
            .iter()
            .map(|field| {
                let shown_is_a_choice = node.fields.get(*field).is_none_or(|value| {
                    VALUE_STEP_EDIT_VALUES
                        .iter()
                        .any(|edit| *value == Value::Int(*edit))
                });
                choices - usize::from(shown_is_a_choice)
            })
            .sum::<usize>()
    };
    2 * view.nodes.values().map(alternatives).product::<usize>()
}

/// A value-level step as the lens DSL compiles it, on the reference.
#[derive(Clone, Debug)]
pub struct ValueStepTerm {
    /// The step, for diagnostics.
    pub name: &'static str,
    /// Whether the step is an `add_field` of `d` with default `0`, whose
    /// structure is the fused addition of the field vertex and its edge and
    /// whose default is written where it adds the field vertex.
    pub adds_field: bool,
    /// The field steps the step declares beyond that default.
    pub steps: Vec<crate::lens::FieldStep>,
}

/// The field `add_field` adds, with its default.
const VALUE_STEP_DEFAULT: (&str, Value) = ("d", Value::Int(0));

impl ValueStepTerm {
    /// The target, migration and field program of the step at a schema.
    ///
    /// An `add_field` step's structure is the fused chain of
    /// [`crate::lens::ProtolensTerm`] that adds the field vertex `p.d` and
    /// the edge `d` to it; its program writes the default first when the
    /// schema lacks that vertex. Every other step is the identity on the
    /// schema. The program runs at the parent.
    #[must_use]
    pub fn at(&self, schema: &Schema) -> (Schema, Migration, crate::lens::FieldProgram) {
        let mut steps = Vec::new();
        let (target, mut migration) = if self.adds_field {
            use crate::lens::ElementaryProtolens as E;
            use crate::lens::ProtolensTerm as T;
            let (field, default) = VALUE_STEP_DEFAULT;
            let leaf = format!("{VALUE_STEP_PARENT}.{field}");
            if !schema.vertices.contains_key(&leaf) {
                steps.push(crate::lens::FieldStep::Default {
                    key: field,
                    value: default,
                });
            }
            let term = T::Fused(vec![
                T::Elementary(E::AddSort {
                    sort: leaf.clone(),
                    kind: "integer".to_owned(),
                }),
                T::Elementary(E::AddEdge(SEdge::new(
                    VALUE_STEP_PARENT,
                    &leaf,
                    "prop",
                    Some(field),
                ))),
            ]);
            let Ok(protolens) = term.at(schema) else {
                unreachable!("an addition applies at every schema")
            };
            (protolens.target, protolens.migration)
        } else {
            (
                schema.clone(),
                Migration {
                    surviving_verts: schema.vertices.keys().cloned().collect(),
                    surviving_edges: schema.edges.clone(),
                    ..Migration::default()
                },
            )
        };
        steps.extend(self.steps.iter().cloned());
        let program = crate::lens::FieldProgram {
            name: self.name,
            vertices: vec![VALUE_STEP_PARENT.to_owned()],
            steps,
        };
        if !program.steps.is_empty() {
            migration.transformed.insert(VALUE_STEP_PARENT.to_owned());
            migration
                .output_fields
                .insert(VALUE_STEP_PARENT.to_owned(), program.output_fields());
        }
        (target, migration, program)
    }
}

/// The value-level alphabet of the L-lenses-27 certificate.
///
/// In order: `apply_expr` of `n` by successor with predecessor as inverse,
/// and with no inverse; `compute_field` of `d` as the successor of `n`, with
/// no inverse and with predecessor as inverse; `add_field` of `d` with
/// default `0`, without and with the computation of `d` as the successor of
/// `n`; and the directed equations `n(x) -> n(x)` implemented by successor,
/// with predecessor as inverse and with none, and `x -> succ(x)`, whose left
/// side names no field. The maps are written here on the reference's
/// values, independently of the expression language.
#[must_use]
pub fn value_step_alphabet() -> Vec<ValueStepTerm> {
    use crate::lens::{FieldStep, ValueMap};
    let rewrite = |inverse: Option<ValueMap>| FieldStep::Rewrite {
        key: "n",
        forward: successor,
        inverse,
    };
    let compute = |inverse: Option<ValueMap>| FieldStep::Compute {
        target: "d",
        source: "n",
        forward: successor,
        inverse,
    };
    let term = |name, adds_field, steps| ValueStepTerm {
        name,
        adds_field,
        steps,
    };
    vec![
        term(
            "apply_expr with inverse",
            false,
            vec![rewrite(Some(predecessor))],
        ),
        term("apply_expr without inverse", false, vec![rewrite(None)]),
        term("compute_field without inverse", false, vec![compute(None)]),
        term(
            "compute_field with inverse",
            false,
            vec![compute(Some(predecessor))],
        ),
        term("add_field", true, Vec::new()),
        term("add_field with expr", true, vec![compute(None)]),
        term(
            "directed equation with inverse",
            false,
            vec![rewrite(Some(predecessor))],
        ),
        term(
            "directed equation without inverse",
            false,
            vec![rewrite(None)],
        ),
        term("directed equation on a variable", false, Vec::new()),
    ]
}

/// Count the value-level carrier: the sources, the reference's plan and get
/// verdicts, and per source whose get succeeds the closed-form count of its
/// put views.
#[must_use]
pub fn value_step_count_certificate() -> ProtolensCarrierCertificate {
    let alphabet = value_step_alphabet();
    value_layer_count_certificate(alphabet.len(), |kind, schema| alphabet[kind].at(schema))
}

/// Count a value-level carrier of `kinds` terms, each instantiated at a
/// schema by `at`: the sources, the reference's plan and get verdicts, and
/// per source whose get succeeds the closed-form count of its put views.
fn value_layer_count_certificate<L: crate::restrict::ValueLayer>(
    kinds: usize,
    at: impl Fn(usize, &Schema) -> (Schema, Migration, L),
) -> ProtolensCarrierCertificate {
    let schemas = value_step_schemas();
    let sources = value_step_sources();
    let mut certificate = ProtolensCarrierCertificate {
        kinds,
        schemas: schemas.len(),
        source_states: schemas.len() * sources.len(),
        ..ProtolensCarrierCertificate::default()
    };
    certificate.get_cases = certificate.kinds * certificate.source_states;
    for kind in 0..kinds {
        for schema in &schemas {
            let (target, migration, program) = at(kind, schema);
            let Ok(plan) = crate::restrict::compile(schema, &target, &migration) else {
                certificate.inapplicable += 1;
                continue;
            };
            certificate.instantiated += 1;
            let Ok(lens) = crate::lens::GraphLens::new(
                schema,
                &target,
                &migration,
                &plan,
                &BTreeMap::new(),
                &program,
            ) else {
                unreachable!("a plan binds the schemas it was compiled for")
            };
            for source in &sources {
                match lens.get(source) {
                    Ok((view, _)) => certificate.put_cases += value_step_view_count_of(&view),
                    Err(_) => certificate.get_refusals += 1,
                }
            }
        }
    }
    certificate
}

/// A case step as the lens DSL compiles it, on the reference.
#[derive(Clone, Debug)]
pub struct CaseStepTerm {
    /// The step, for diagnostics.
    pub name: &'static str,
    /// The arms of the case, in order.
    pub arms: Vec<crate::lens::CaseArm>,
}

impl CaseStepTerm {
    /// The target, migration and case program of the step at a schema: the
    /// identity on the schema, with the case running at the parent and
    /// declaring the fields its arms write.
    #[must_use]
    pub fn at(&self, schema: &Schema) -> (Schema, Migration, crate::lens::CaseProgram) {
        let mut migration = Migration {
            surviving_verts: schema.vertices.keys().cloned().collect(),
            surviving_edges: schema.edges.clone(),
            ..Migration::default()
        };
        let program = crate::lens::CaseProgram {
            name: self.name,
            vertices: vec![VALUE_STEP_PARENT.to_owned()],
            arms: self.arms.clone(),
        };
        migration.transformed.insert(VALUE_STEP_PARENT.to_owned());
        migration
            .output_fields
            .insert(VALUE_STEP_PARENT.to_owned(), program.output_fields());
        (schema.clone(), migration, program)
    }
}

/// Whether the integer field `field` is `value`; undefined where the node
/// lacks the field.
fn field_is(fields: &BTreeMap<String, Value>, field: &str, value: i64) -> Option<bool> {
    fields.get(field).map(|found| *found == Value::Int(value))
}

/// The case alphabet of the L-lenses-29 certificate.
///
/// In order: arms guarded by `d = 0` and `d = 1` rewriting `n` by
/// successor and by predecessor, each the other's inverse; an arm guarded
/// by `n = 0` rewriting `n` by successor before an unguarded arm rewriting
/// it by predecessor; an arm guarded by `d = 0` rewriting `n` twice by
/// successor before an unguarded arm rewriting it by successor with no
/// inverse; an arm guarded by `n = 0` computing `d` as the successor of
/// `n` with no inverse; and an arm guarded by `d = 0` computing `d` as the
/// successor of `n` with predecessor as inverse. The first, third and
/// fourth read only fields no arm writes; the second and fifth read a
/// field an arm writes.
#[must_use]
pub fn case_step_alphabet() -> Vec<CaseStepTerm> {
    use crate::lens::{CaseArm, FieldStep, Guard, ValueMap};
    let rewrite = |forward: ValueMap, inverse: Option<ValueMap>| FieldStep::Rewrite {
        key: "n",
        forward,
        inverse,
    };
    let compute = |inverse: Option<ValueMap>| FieldStep::Compute {
        target: "d",
        source: "n",
        forward: successor,
        inverse,
    };
    let arm = |reads: Vec<&'static str>, guard: Guard, steps| CaseArm {
        reads,
        guard,
        steps,
    };
    let d_is_0: Guard = |fields| field_is(fields, "d", 0);
    let d_is_1: Guard = |fields| field_is(fields, "d", 1);
    let n_is_0: Guard = |fields| field_is(fields, "n", 0);
    let always: Guard = |_| Some(true);
    let term = |name, arms| CaseStepTerm { name, arms };
    vec![
        term(
            "arms on d rewriting n",
            vec![
                arm(
                    vec!["d"],
                    d_is_0,
                    vec![rewrite(successor, Some(predecessor))],
                ),
                arm(
                    vec!["d"],
                    d_is_1,
                    vec![rewrite(predecessor, Some(successor))],
                ),
            ],
        ),
        term(
            "an arm on n rewriting n before an unguarded arm",
            vec![
                arm(
                    vec!["n"],
                    n_is_0,
                    vec![rewrite(successor, Some(predecessor))],
                ),
                arm(
                    Vec::new(),
                    always,
                    vec![rewrite(predecessor, Some(successor))],
                ),
            ],
        ),
        term(
            "a two-step arm on d and an unguarded arm without inverse",
            vec![
                arm(
                    vec!["d"],
                    d_is_0,
                    vec![
                        rewrite(successor, Some(predecessor)),
                        rewrite(successor, Some(predecessor)),
                    ],
                ),
                arm(Vec::new(), always, vec![rewrite(successor, None)]),
            ],
        ),
        term(
            "an arm on n computing d",
            vec![arm(vec!["n"], n_is_0, vec![compute(None)])],
        ),
        term(
            "an arm on d computing d",
            vec![arm(vec!["d"], d_is_0, vec![compute(Some(predecessor))])],
        ),
    ]
}

/// Count the case carrier as [`value_step_count_certificate`] counts the
/// value-level one.
#[must_use]
pub fn case_step_count_certificate() -> ProtolensCarrierCertificate {
    let alphabet = case_step_alphabet();
    value_layer_count_certificate(alphabet.len(), |kind, schema| alphabet[kind].at(schema))
}

// ---------------------------------------------------------------------------
// Edited derived fields beside a refusal of the next get
// ---------------------------------------------------------------------------

/// Where the get of the restored source of a replay case refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReplayRefusalStage {
    /// The get does not refuse.
    None,
    /// The survival predicate of node 0 is not a boolean.
    Predicate,
    /// The computation of node 0 reads an absent field.
    Transform,
    /// A view node in a dropped node's place makes a dropped edge one whose
    /// fate has no target edge.
    Edge,
    /// A re-anchored node reaches another through a dropped node, and the
    /// pair has no target edge.
    Contraction,
    /// An inserted fan child takes the label of the other child.
    Fan,
}

impl ReplayRefusalStage {
    /// Every stage, in the order get evaluates them.
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Predicate,
        Self::Transform,
        Self::Edge,
        Self::Contraction,
        Self::Fan,
    ];
}

/// An edit of the fields the replay program writes or reads at one node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReplayFieldEdit {
    /// No edit.
    Unchanged,
    /// The default `f` is set to another value.
    First,
    /// The default `g` is set to another value.
    Second,
    /// Both defaults and the computed `s` are set to other values.
    Every,
    /// The default `f` is removed.
    Removed,
    /// The field `n` that the computed `s` reads is edited, and `s` is not.
    Read,
    /// The computed `s` is set to another value.
    Computed,
}

impl ReplayFieldEdit {
    /// Every edit.
    pub const ALL: [Self; 7] = [
        Self::Unchanged,
        Self::First,
        Self::Second,
        Self::Every,
        Self::Removed,
        Self::Read,
        Self::Computed,
    ];

    /// Apply the edit to the fields of a view node.
    pub fn apply(self, fields: &mut BTreeMap<String, Value>) {
        let mut set = |field: &str, value: i64| {
            fields.insert(field.to_owned(), Value::Int(value));
        };
        match self {
            Self::Unchanged => {}
            Self::First => set("f", 7),
            Self::Second => set("g", 7),
            Self::Every => {
                set("f", 7);
                set("g", 8);
                set("s", 9);
            }
            Self::Removed => {
                fields.remove("f");
            }
            Self::Read => set("n", 4),
            Self::Computed => set("s", 9),
        }
    }

    /// The derived fields the edit refuses where the program replays, the
    /// latest written first.
    #[must_use]
    pub const fn refused(self) -> &'static [&'static str] {
        match self {
            Self::Unchanged => &[],
            Self::First | Self::Removed => &["f"],
            Self::Second => &["g"],
            Self::Every => &["s", "g", "f"],
            Self::Read | Self::Computed => &["s"],
        }
    }
}

/// The value layer of the replay carrier: a field program whose nodes
/// survive where their field `keep` is true.
#[derive(Clone, Debug)]
pub struct KeptFieldProgram(pub crate::lens::FieldProgram);

impl crate::restrict::ValueLayer for KeptFieldProgram {
    fn canonical_semantics(&self) -> crate::restrict::ValueLayerSemantics {
        crate::restrict::ValueLayerSemantics {
            domain: "panproto-reference/kept-field-program",
            ..self.0.canonical_semantics()
        }
    }

    fn survives(&self, _: &Graph, node: &Node) -> Result<bool, crate::restrict::PredicateRefusal> {
        use crate::restrict::PredicateRefusal;
        match node.fields.get("keep") {
            Some(Value::Bool(keep)) => Ok(*keep),
            Some(Value::Int(_)) => Err(PredicateRefusal::NotBoolean {
                got: "int".to_owned(),
            }),
            other => Err(PredicateRefusal::EvaluationFailed {
                message: format!("keep is {other:?}"),
            }),
        }
    }

    fn transform(
        &self,
        source: &Graph,
        node: &Node,
    ) -> Result<
        (BTreeMap<String, Value>, Option<crate::value::Presence>),
        crate::restrict::LayerRefusal,
    > {
        self.0.transform(source, node)
    }

    fn restore(
        &self,
        view: &Node,
        original_fields: Option<&BTreeMap<String, Value>>,
        original_value: Option<&Option<crate::value::Presence>>,
    ) -> crate::restrict::Restored {
        self.0.restore(view, original_fields, original_value)
    }
}

/// The lens and the source of the replay carrier.
#[derive(Clone, Debug)]
pub struct ReplayRefusalCarrier {
    /// Source schema.
    pub source: Schema,
    /// Target schema.
    pub target: Schema,
    /// Migration.
    pub migration: Migration,
    /// The defaults `f` and `g` and the computed `s := n + 1`, with the
    /// predicate `keep`.
    pub layer: KeptFieldProgram,
    /// The source.
    pub graph: Graph,
}

fn replay_successor(value: &Value) -> Option<Value> {
    match value {
        Value::Int(value) => Some(Value::Int(value + 1)),
        _ => None,
    }
}

/// The source and target schemas of the replay carrier.
fn replay_refusal_schemas() -> (Schema, Schema) {
    let fan = |labels: &[&str]| crate::schema::HyperEdge {
        kind: "fan".to_owned(),
        signature: labels
            .iter()
            .map(|label| ((*label).to_owned(), "c".to_owned()))
            .collect(),
        parent_label: "parent".to_owned(),
    };
    let fields = ["f", "g", "s", "n", "keep"];
    let mut source = Schema::default();
    for vertex in ["a", "b", "c", "d", "cell"] {
        source = source.vertex(vertex, "object");
    }
    for vertex in ["a", "c", "d"] {
        for field in fields {
            source = source.edge(vertex, "cell", "prop", Some(field));
        }
    }
    let mut target = source.clone();
    target.vertices.remove("b");
    target = target
        .vertex("m", "object")
        .edge("a", "c", "rel", Some("ac"));
    let source = source
        .edge("a", "b", "rel", Some("ab"))
        .edge("b", "c", "rel", Some("bc"))
        .edge("a", "d", "rel", Some("ad"));
    let (mut source, mut target) = (source, target);
    source.hyper_edges.insert("h".to_owned(), fan(&["x", "y"]));
    target
        .hyper_edges
        .insert("h".to_owned(), fan(&["x", "y", "z"]));
    (source, target)
}

/// The program of the replay carrier.
fn replay_refusal_program() -> crate::lens::FieldProgram {
    crate::lens::FieldProgram {
        name: "default f, default g, compute s",
        vertices: vec!["a".to_owned(), "c".to_owned()],
        steps: vec![
            crate::lens::FieldStep::Default {
                key: "f",
                value: Value::Int(0),
            },
            crate::lens::FieldStep::Default {
                key: "g",
                value: Value::Int(0),
            },
            crate::lens::FieldStep::Compute {
                target: "s",
                source: "n",
                forward: replay_successor,
                inverse: None,
            },
        ],
    }
}

/// The migration of the replay carrier.
fn replay_refusal_migration(
    source: &Schema,
    target: &Schema,
    program: &crate::lens::FieldProgram,
) -> Migration {
    let label_map = |pairs: &[(&str, &str)]| {
        (
            "h".to_owned(),
            pairs
                .iter()
                .map(|(from, to)| ((*from).to_owned(), (*to).to_owned()))
                .collect::<BTreeMap<_, _>>(),
        )
    };
    let shape = |labels: &[&str]| {
        (
            "h".to_owned(),
            labels
                .iter()
                .map(|label| (*label).to_owned())
                .collect::<BTreeSet<_>>(),
        )
    };
    Migration {
        surviving_verts: target
            .vertices
            .keys()
            .filter(|vertex| source.vertices.contains_key(*vertex))
            .cloned()
            .collect(),
        surviving_edges: target
            .edges
            .iter()
            .filter(|edge| source.edges.contains(edge))
            .cloned()
            .collect(),
        expansion_path: [(("a".to_owned(), "d".to_owned()), vec!["m".to_owned()])].into(),
        hyper_resolver: [
            (shape(&["x"]), label_map(&[("x", "x")])),
            (shape(&["x", "y"]), label_map(&[("x", "z"), ("y", "z")])),
        ]
        .into(),
        conditional: ["a", "c", "d"].map(str::to_owned).into(),
        transformed: program.vertices.iter().cloned().collect(),
        output_fields: program
            .vertices
            .iter()
            .map(|vertex| (vertex.clone(), program.output_fields()))
            .collect(),
        ..Migration::default()
    }
}

/// The source graph of the replay carrier.
fn replay_refusal_graph() -> Graph {
    use crate::restrict::{HYPER_LABEL, HYPER_PARENT};
    let mut graph = Graph::default();
    for (id, anchor) in [
        (0, "a"),
        (1, "b"),
        (2, "c"),
        (3, "d"),
        (4, "h"),
        (5, "a"),
        (6, "b"),
        (7, "c"),
    ] {
        let mut node = Node::new(id, anchor);
        match anchor {
            "h" => node.shape = NodeShape::HyperEdge,
            "b" => {}
            _ => {
                node.fields
                    .insert("keep".to_owned(), Value::Bool(anchor != "d"));
                node.fields.insert("n".to_owned(), Value::Int(0));
            }
        }
        graph.nodes.insert(id, node);
    }
    for (id, src, tgt, kind, name) in [
        (10, 0, 1, "rel", "ab"),
        (11, 1, 2, "rel", "bc"),
        (12, 0, 3, "rel", "ad"),
        (13, 4, 0, HYPER_PARENT, "parent"),
        (14, 4, 2, HYPER_LABEL, "x"),
        (15, 5, 6, "rel", "ab"),
        (16, 6, 7, "rel", "bc"),
    ] {
        let label = SEdge::new(
            &graph.nodes[&src].anchor,
            &graph.nodes[&tgt].anchor,
            kind,
            Some(name),
        );
        graph.edges.insert(
            id,
            GEdge {
                src,
                tgt,
                label,
                position: None,
            },
        );
    }
    graph
}

/// Definition: The replay carrier.
///
/// The vertices `a` and `c` run the program, and they and `d` survive where
/// `keep` is true; `b` is dropped. The source has nodes `0: a -> 1: b ->
/// 2: c` and `5: a -> 6: b -> 7: c`, which get contracts, a node `3: d` that
/// its predicate drops under the edge `12` from node 0, whose fate has no
/// target edge, and a fan `4` with parent 0 and child 2 under `x`.
///
/// Book anchors: `L-lenses-4`.
#[must_use]
pub fn replay_refusal_carrier() -> ReplayRefusalCarrier {
    let (source, target) = replay_refusal_schemas();
    let program = replay_refusal_program();
    ReplayRefusalCarrier {
        migration: replay_refusal_migration(&source, &target, &program),
        source,
        target,
        layer: KeptFieldProgram(program),
        graph: replay_refusal_graph(),
    }
}

/// One view of the replay carrier.
#[derive(Clone, Debug)]
pub struct ReplayRefusalCase {
    /// Where the next get refuses.
    pub stage: ReplayRefusalStage,
    /// The edit of node 0.
    pub first: ReplayFieldEdit,
    /// The edit of node 2.
    pub second: ReplayFieldEdit,
    /// Whether node 2 is hidden from the next get.
    pub hidden: bool,
    /// The edited view.
    pub view: Graph,
}

/// Edit a view of the replay carrier so that the next get refuses at `stage`.
pub fn refuse_replay_at(stage: ReplayRefusalStage, view: &mut Graph) {
    let mut set = |id: u32, field: &str, value: Option<Value>| {
        if let Some(node) = view.nodes.get_mut(&id) {
            match value {
                Some(value) => node.fields.insert(field.to_owned(), value),
                None => node.fields.remove(field),
            };
        }
    };
    match stage {
        ReplayRefusalStage::None => {}
        ReplayRefusalStage::Predicate => set(0, "keep", Some(Value::Int(1))),
        ReplayRefusalStage::Transform => set(0, "n", None),
        ReplayRefusalStage::Edge => {
            let mut node = Node::new(3, "d");
            node.fields.insert("keep".to_owned(), Value::Bool(true));
            view.nodes.insert(3, node);
        }
        ReplayRefusalStage::Contraction => {
            if let Some(node) = view.nodes.get_mut(&5) {
                "c".clone_into(&mut node.anchor);
            }
        }
        ReplayRefusalStage::Fan => {
            view.edges.insert(
                100,
                GEdge {
                    src: 4,
                    tgt: 2,
                    label: SEdge::new("h", "c", crate::restrict::HYPER_LABEL, Some("y")),
                    position: None,
                },
            );
        }
    }
}

/// Visit every case of the replay carrier over `view`, the get of its source:
/// each stage with each pair of edits of nodes 0 and 2, node 2 hidden or not.
pub fn for_each_replay_refusal_case(view: &Graph, mut visit: impl FnMut(&ReplayRefusalCase)) {
    for stage in ReplayRefusalStage::ALL {
        for first in ReplayFieldEdit::ALL {
            for second in ReplayFieldEdit::ALL {
                for hidden in [false, true] {
                    let mut edited = view.clone();
                    for (id, edit) in [(0, first), (2, second)] {
                        if let Some(node) = edited.nodes.get_mut(&id) {
                            edit.apply(&mut node.fields);
                        }
                    }
                    if hidden && let Some(node) = edited.nodes.get_mut(&2) {
                        node.fields.insert("keep".to_owned(), Value::Bool(false));
                    }
                    refuse_replay_at(stage, &mut edited);
                    visit(&ReplayRefusalCase {
                        stage,
                        first,
                        second,
                        hidden,
                        view: edited,
                    });
                }
            }
        }
    }
}

/// The number of cases [`for_each_replay_refusal_case`] visits.
#[must_use]
pub const fn replay_refusal_case_count() -> usize {
    ReplayRefusalStage::ALL.len() * ReplayFieldEdit::ALL.len() * ReplayFieldEdit::ALL.len() * 2
}
