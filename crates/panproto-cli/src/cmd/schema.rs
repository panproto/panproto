use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use miette::{Context, IntoDiagnostic, Result};
use panproto_core::{
    gat::Name,
    inst,
    mig::{self, Migration},
    protocols::config::ansible::FileClass,
    schema::Schema,
    vcs::{self, Store as _},
};

use super::helpers::{
    build_schema_model, build_theory_registry, load_json, open_repo, print_stored_theory_diff,
    print_theory_diff, resolve_protocol,
};
use super::load;
use crate::format;

const WTYPE_RESTRICT_ERROR: &str = "filtered source-to-target W-type lift failed";
const FUNCTOR_RESTRICT_ERROR: &str = "filtered source-to-target functor lift failed";

pub fn cmd_validate(
    protocol_name: &str,
    schema_path: &Path,
    file_class: Option<FileClass>,
    verbose: bool,
) -> Result<()> {
    let schema = load::load_protocol_schema(schema_path, protocol_name, file_class, verbose)?;
    let protocol = resolve_protocol(protocol_name)?;

    if verbose {
        eprintln!(
            "Validating schema {} ({} vertices, {} edges) against protocol '{}'",
            inst::identity::schema_digest(&schema).to_hex(),
            schema.vertex_count(),
            schema.edge_count(),
            protocol_name
        );
    }

    let errors = panproto_core::schema::validate(&schema, &protocol);

    if !errors.is_empty() {
        println!("Validation found {} error(s):", errors.len());
        for (i, err) in errors.iter().enumerate() {
            println!("  {}. {err}", i + 1);
        }
        miette::bail!("schema validation failed with {} error(s)", errors.len());
    }

    // Also type-check the protocol's theory equations.
    let theory_registry = build_theory_registry(protocol_name)?;
    let mut type_errors = Vec::new();
    for (name, theory) in &theory_registry {
        let diag = vcs::gat_validate::validate_theory_equations(theory);
        if diag.has_errors() {
            for e in diag.all_errors() {
                type_errors.push(format!("theory '{name}': {e}"));
            }
        }
    }

    report_theory_typecheck(&type_errors)
}

/// Report the outcome of the protocol theory type-check.
///
/// Returns `Ok(())` (a zero exit status) when no type errors were collected,
/// printing a success line. When one or more theory type errors are present,
/// returns an `Err` (a non-zero exit status) whose diagnostic names every
/// offending theory and error, so CI gates that trust the non-zero exit fail
/// loudly on broken theories rather than passing silently.
fn report_theory_typecheck(type_errors: &[String]) -> Result<()> {
    if type_errors.is_empty() {
        println!("Schema is valid. Theory type-check: OK.");
        return Ok(());
    }

    let mut report = String::from("schema is structurally valid but theory type-check failed:");
    for e in type_errors {
        report.push_str("\n  ");
        report.push_str(e);
    }
    miette::bail!("{report}");
}

pub fn cmd_check(
    src_path: &Path,
    tgt_path: &Path,
    mapping_path: &Path,
    verbose: bool,
    typecheck: bool,
) -> Result<()> {
    let src_schema: Schema = load_json(src_path)?;
    let tgt_schema: Schema = load_json(tgt_path)?;
    let migration: Migration = load_json(mapping_path)?;

    if verbose {
        eprintln!(
            "Checking migration: {} vertices -> {} vertices",
            src_schema.vertex_count(),
            tgt_schema.vertex_count()
        );
    }

    let protocol = resolve_protocol(&src_schema.protocol)?;
    let theory_registry = build_theory_registry(&src_schema.protocol)?;

    let report = mig::check_existence(
        &protocol,
        &src_schema,
        &tgt_schema,
        &migration,
        &theory_registry,
    );

    if report.valid {
        println!("Migration is valid. All existence conditions satisfied.");
    } else {
        println!("Migration check found {} error(s):", report.errors.len());
        for (i, err) in report.errors.iter().enumerate() {
            println!("  {}. {err}", i + 1);
        }
    }

    // GAT-level type-checking of the migration morphism.
    if typecheck {
        let diag = vcs::gat_validate::validate_migration(&src_schema, &tgt_schema, &migration);
        if diag.is_clean() && diag.migration_warnings.is_empty() {
            println!("Migration type-check: OK");
        } else {
            for w in &diag.migration_warnings {
                println!("  warning: {w}");
            }
            for e in &diag.all_errors() {
                println!("  error: {e}");
            }
            if diag.has_errors() {
                miette::bail!("migration type-check failed");
            }
        }
    }

    let json = serde_json::to_string_pretty(&report)
        .into_diagnostic()
        .wrap_err("failed to serialize report")?;
    if verbose {
        eprintln!("---\n{json}");
    }

    if report.valid {
        Ok(())
    } else {
        miette::bail!(
            "migration check failed with {} error(s)",
            report.errors.len()
        );
    }
}

pub fn cmd_lift(
    migration_path: &Path,
    src_schema_path: &Path,
    tgt_schema_path: &Path,
    record_path: &Path,
    direction: &str,
    instance_type: &str,
    verbose: bool,
) -> Result<()> {
    let migration: Migration = load_json(migration_path)?;
    let record_json: serde_json::Value = load_json(record_path)?;

    if verbose {
        eprintln!(
            "Lifting record through migration ({} vertex mappings, direction: {direction}, instance_type: {instance_type})",
            migration.vertex_map.len()
        );
    }

    let src_schema: Schema = load_json(src_schema_path)?;
    let tgt_schema: Schema = load_json(tgt_schema_path)?;

    let compiled = mig::compile(&src_schema, &tgt_schema, &migration)
        .into_diagnostic()
        .wrap_err("failed to compile migration")?;

    match instance_type {
        "functor" => {
            return cmd_lift_functor(&compiled, &src_schema, &tgt_schema, &record_json, direction);
        }
        "wtype" => {}
        other => {
            miette::bail!("unknown instance type: {other:?}. Use: wtype or functor");
        }
    }

    let root_vertex = {
        let domain_vertices: std::collections::BTreeSet<&Name> =
            migration.vertex_map.keys().collect();
        let targets: std::collections::HashSet<&Name> = migration
            .edge_map
            .keys()
            .map(|e| &e.tgt)
            .filter(|t| domain_vertices.contains(t))
            .collect();
        (*domain_vertices
            .iter()
            .find(|v| !targets.contains(*v))
            .or_else(|| domain_vertices.iter().next())
            .ok_or_else(|| miette::miette!("migration has no vertex mappings"))?)
        .clone()
    };

    let src_protocol = resolve_protocol(&src_schema.protocol)?;
    let instance = inst::parse_json(&src_schema, &src_protocol, &root_vertex, &record_json)
        .into_diagnostic()
        .wrap_err("failed to parse record as W-type instance")?;
    let tgt_protocol = resolve_protocol(&tgt_schema.protocol)?;
    let protocols = inst::BoundaryProtocols {
        src: &src_protocol,
        tgt: &tgt_protocol,
    };

    if verbose {
        eprintln!(
            "Parsed instance: {} nodes, {} arcs",
            instance.node_count(),
            instance.arc_count()
        );
    }

    let lifted = match direction {
        "restrict" => mig::lift_wtype(&compiled, &src_schema, &tgt_schema, &instance, protocols)
            .into_diagnostic()
            .wrap_err(WTYPE_RESTRICT_ERROR)?,
        "sigma" => {
            { mig::lift_wtype_sigma(&compiled, &src_schema, &tgt_schema, &instance, protocols) }
                .into_diagnostic()
                .wrap_err("source-to-target W-type `Sigma_F` lift failed")?
        }
        "pi" => mig::lift_wtype_pi(&compiled, &tgt_schema, &instance, 10_000)
            .into_diagnostic()
            .wrap_err("source-to-target W-type `pi` relabeling failed")?,
        other => {
            miette::bail!("unknown lift direction: {other:?}. Use: restrict, sigma, or pi");
        }
    };

    let output = inst::to_json(&tgt_schema, &lifted)
        .into_diagnostic()
        .wrap_err("failed to write the instance as JSON")?;
    let pretty = serde_json::to_string_pretty(&output)
        .into_diagnostic()
        .wrap_err("failed to serialize output")?;

    println!("{pretty}");
    Ok(())
}

pub fn cmd_lift_functor(
    compiled: &inst::CompiledMigration,
    src_schema: &Schema,
    tgt_schema: &Schema,
    record_json: &serde_json::Value,
    direction: &str,
) -> Result<()> {
    let instance: inst::FInstance = serde_json::from_value(record_json.clone())
        .into_diagnostic()
        .wrap_err("failed to parse record as functor instance")?;
    let src_protocol = super::helpers::resolve_protocol(&src_schema.protocol)?;
    let tgt_protocol = super::helpers::resolve_protocol(&tgt_schema.protocol)?;
    let protocols = inst::BoundaryProtocols {
        src: &src_protocol,
        tgt: &tgt_protocol,
    };

    let lifted = match direction {
        "restrict" => mig::lift_functor(compiled, src_schema, tgt_schema, &instance, protocols)
            .into_diagnostic()
            .wrap_err(FUNCTOR_RESTRICT_ERROR)?,
        "sigma" => inst::functor_extend(&instance, src_schema, tgt_schema, compiled, protocols)
            .into_diagnostic()
            .wrap_err("source-to-target functor `Sigma_F` lift failed")?,
        "pi" => mig::lift_functor_pi(
            compiled,
            src_schema,
            &src_protocol,
            tgt_schema,
            &tgt_protocol,
            &instance,
            10_000,
        )
        .into_diagnostic()
        .wrap_err("source-to-target functor `Pi_F` lift failed")?,
        other => {
            miette::bail!("unknown lift direction: {other:?}. Use: restrict, sigma, or pi");
        }
    };

    let output = serde_json::to_string_pretty(&lifted)
        .into_diagnostic()
        .wrap_err("failed to serialize output")?;
    println!("{output}");
    Ok(())
}

/// How much of an answer `schema auto-migrate` accepts.
///
/// The span search never refuses for want of a match, so what `--total` and
/// `--span` select is not which search runs but which of its answers counts as
/// one. The three form a strictness ladder, which is why they are one value
/// here rather than two flags that would have to be checked against each other.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum SpanAcceptance {
    /// Only a span whose left leg is onto, i.e. a total morphism.
    Total,
    /// Any span covering at least one source vertex.
    #[default]
    NonEmpty,
    /// Any span at all, including one whose empty apex reports that the two
    /// schemas share nothing.
    Any,
}

/// What `schema auto-migrate` was asked for.
#[derive(Copy, Clone, Debug, Default)]
pub struct AutoMigrateOptions {
    /// Require the vertex map to be injective.
    pub monic: bool,
    /// Which answers count as answers.
    pub acceptance: SpanAcceptance,
    /// Emit the right leg as JSON rather than a human report.
    pub json: bool,
}

pub fn cmd_auto_migrate(
    old_path: &Path,
    new_path: &Path,
    options: AutoMigrateOptions,
    verbose: bool,
) -> Result<()> {
    let old_schema: Schema = load_json(old_path)?;
    let new_schema: Schema = load_json(new_path)?;

    // The apex is a schema, and a schema is well formed only against a
    // protocol, so inducing it re-validates the result rather than assuming it.
    let protocol = resolve_protocol(&old_schema.protocol)?;

    if verbose {
        let shape = if options.acceptance == SpanAcceptance::Total {
            "total morphism"
        } else {
            "span"
        };
        eprintln!(
            "Searching for a {shape}: {} vertices -> {} vertices{}",
            old_schema.vertex_count(),
            new_schema.vertex_count(),
            if options.monic { " (monic)" } else { "" }
        );
    }

    let opts = mig::SearchOptions {
        monic: options.monic,
        ..mig::SearchOptions::default()
    };

    // The span search never refuses for want of a match: dropping every source
    // vertex is always feasible, so there is no `None` to bail on. What the
    // flags select is how much of an answer counts as one.
    let found = mig::find_span(&old_schema, &new_schema, &protocol, &opts)
        .into_diagnostic()
        .wrap_err("span search failed")?;

    // `--total` asks whether a total morphism *exists*, and the span search
    // answers a different question: it returns the best span, and a span that
    // drops a vertex can score strictly better than a total morphism that keeps
    // it, because span quality excludes the drop count while the objective is
    // lexicographic in `(quality, drops)`. So an optimal span that is not total
    // is no evidence at all about existence, and reading it as such reports "no
    // total morphism exists" on pairs that have one.
    //
    // The total-morphism search is the entry point that answers the question
    // asked. It runs only on the bail path, so a pair whose optimal span is
    // already total pays nothing, and a successful `find_span` above proves the
    // network poses — the two calls build the same network from the same
    // inputs — so an empty answer here means what it says.
    let total = if options.acceptance == SpanAcceptance::Total && !found.is_total() {
        let recovered = mig::find_best_morphism(&old_schema, &new_schema, &opts)
            .into_diagnostic()
            .wrap_err("total morphism search failed")?;
        match recovered {
            Some(morphism) => Some(morphism),
            None => {
                miette::bail!(
                    "no total morphism exists: the optimal span covers {} of {} source vertices \
                     ({:.1}%), and no total morphism was found either. Drop --total to accept the \
                     partial answer",
                    found.apex.vertices.len(),
                    old_schema.vertex_count(),
                    found.apex_coverage * 100.0
                );
            }
        }
    } else {
        None
    };
    if options.acceptance != SpanAcceptance::Any && found.apex.vertices.is_empty() {
        miette::bail!(
            "the two schemas share nothing: the optimal span has an empty apex, so no vertex \
             of {} has an image in {}. Pass --span to report that as the answer",
            old_path.display(),
            new_path.display()
        );
    }

    // A right leg that identifies two source vertices is an ordinary answer
    // from the default search, and it is not a migration a lift can carry out:
    // the two fields' data would both arrive under the survivor's name. Say so
    // on stderr, which keeps stdout pipeable on the `--json` path.
    if !found.certificate.shape.right_is_mono {
        eprintln!(
            "warning: the right leg is not injective on vertices, so this migration \
             identifies two source vertices. Lifting it has no well-defined answer \
             without a rule for combining them; pass --monic to search for a leg \
             that embeds."
        );
    }

    if let Some(morphism) = total {
        // The recovered answer is a total morphism rather than a span, so it
        // carries no apex and no certificate; it is reported as the migration
        // it is.
        let migration = mig::hom_search::morphism_to_migration(&morphism);
        if options.json {
            let output = serde_json::to_string_pretty(&migration)
                .into_diagnostic()
                .wrap_err("failed to serialize migration")?;
            println!("{output}");
        } else {
            print_total_morphism(&morphism, &old_schema);
        }
        return Ok(());
    }

    if options.json {
        let output = serde_json::to_string_pretty(&found.right)
            .into_diagnostic()
            .wrap_err("failed to serialize migration")?;
        println!("{output}");
    } else {
        print_span(&found, &old_schema);
    }

    Ok(())
}

/// Report a total morphism the span search did not return.
///
/// Deliberately not `print_span`'s output: there is no apex, no coverage and no
/// certificate here, and printing headings for them with invented values would
/// be worse than printing fewer.
fn print_total_morphism(morphism: &mig::FoundMorphism, old_schema: &Schema) {
    println!("Found total morphism (quality: {:.3}):\n", morphism.quality);
    println!(
        "Maps all {} source vertices; the optimal span was partial, so this was \
         found by the total-morphism search rather than read off the span.",
        old_schema.vertex_count()
    );

    println!("\nVertex map:");
    let mut vertex_entries: Vec<_> = morphism.vertex_map.iter().collect();
    vertex_entries.sort_by_key(|(k, _)| k.as_str());
    for (src, tgt) in &vertex_entries {
        println!("  {src} -> {tgt}");
    }

    if !morphism.edge_map.is_empty() {
        println!("\nEdge map:");
        let mut edge_entries: Vec<_> = morphism.edge_map.iter().collect();
        edge_entries.sort_by_key(|(k, _)| (k.src.clone(), k.tgt.clone(), k.name.clone()));
        for (src_e, tgt_e) in &edge_entries {
            let src_label = src_e.name.as_deref().unwrap_or("");
            let tgt_label = tgt_e.name.as_deref().unwrap_or("");
            println!(
                "  {}->{} ({}) {src_label} -> {}->{} ({}) {tgt_label}",
                src_e.src, src_e.tgt, src_e.kind, tgt_e.src, tgt_e.tgt, tgt_e.kind
            );
        }
    }
}

/// Report a span on the human path: what it covers, how good it is, how well
/// that is known, and the two maps of its right leg.
fn print_span(span: &mig::SchemaSpan, old_schema: &Schema) {
    let (lower, upper) = span.quality_bounds;
    println!(
        "Found {} (quality: {:.3}, bounds: [{lower:.3}, {upper:.3}]):\n",
        if span.is_total() {
            "total morphism"
        } else {
            "span"
        },
        span.quality,
    );
    let edges = span.apex.edge_count();
    println!(
        "Apex: {} of {} vertices ({:.1}% coverage), {edges} {}",
        span.apex.vertices.len(),
        old_schema.vertex_count(),
        span.apex_coverage * 100.0,
        if edges == 1 { "edge" } else { "edges" },
    );
    if !span.certificate.proven_optimal {
        println!(
            "The search stopped before it could rule out a better span; the bounds above are \
             what it did establish."
        );
    }

    if span.right.vertex_map.is_empty() {
        println!("\nVertex map: empty");
    } else {
        println!("\nVertex map:");
        let mut vertex_entries: Vec<_> = span.right.vertex_map.iter().collect();
        vertex_entries.sort_by_key(|(k, _)| k.as_str());
        for (src, tgt) in &vertex_entries {
            println!("  {src} -> {tgt}");
        }
    }

    if !span.right.edge_map.is_empty() {
        println!("\nEdge map:");
        let mut edge_entries: Vec<_> = span.right.edge_map.iter().collect();
        edge_entries.sort_by_key(|(k, _)| (k.src.clone(), k.tgt.clone(), k.name.clone()));
        for (src_e, tgt_e) in &edge_entries {
            let src_label = src_e.name.as_deref().unwrap_or("");
            let tgt_label = tgt_e.name.as_deref().unwrap_or("");
            println!(
                "  {}->{} ({}) {src_label} -> {}->{} ({}) {tgt_label}",
                src_e.src, src_e.tgt, src_e.kind, tgt_e.src, tgt_e.tgt, tgt_e.kind
            );
        }
    }
}

pub fn cmd_integrate(
    left_path: &Path,
    right_path: &Path,
    auto_overlap: bool,
    json: bool,
    verbose: bool,
) -> Result<()> {
    use panproto_core::schema::{SchemaOverlap, schema_pushout};

    let left: Schema = load_json(left_path)?;
    let right: Schema = load_json(right_path)?;

    if verbose {
        eprintln!(
            "Integrating schemas: {} vertices / {} edges vs {} vertices / {} edges",
            left.vertex_count(),
            left.edge_count(),
            right.vertex_count(),
            right.edge_count()
        );
    }

    // Overlap discovery induces a sub-schema, and a schema is only well
    // formed relative to a protocol, so the apex is re-validated against the
    // one the left schema names.
    let protocol = super::helpers::resolve_protocol(&left.protocol)?;
    let overlap = if auto_overlap {
        let o = mig::discover_overlap(&left, &right, &protocol)
            .into_diagnostic()
            .wrap_err("overlap discovery failed")?;
        if verbose {
            eprintln!(
                "Discovered overlap: {} vertex pairs, {} edge pairs",
                o.vertex_pairs.len(),
                o.edge_pairs.len()
            );
        }
        o
    } else {
        SchemaOverlap::default()
    };

    let (pushout, left_morphism, right_morphism) = schema_pushout(&left, &right, &overlap)
        .into_diagnostic()
        .wrap_err("schema pushout failed")?;

    if json {
        let output = serde_json::to_string_pretty(&pushout)
            .into_diagnostic()
            .wrap_err("failed to serialize pushout schema")?;
        println!("{output}");
    } else {
        println!(
            "Integrated schema: {} vertices, {} edges",
            pushout.vertex_count(),
            pushout.edge_count()
        );
        println!(
            "  Left input:  {} vertices, {} edges",
            left.vertex_count(),
            left.edge_count()
        );
        println!(
            "  Right input: {} vertices, {} edges",
            right.vertex_count(),
            right.edge_count()
        );

        println!("\nLeft morphism (left -> pushout):");
        let mut left_entries: Vec<_> = left_morphism.vertex_map.iter().collect();
        left_entries.sort_by_key(|(k, _)| k.as_str());
        for (src, tgt) in &left_entries {
            println!("  {src} -> {tgt}");
        }

        println!("\nRight morphism (right -> pushout):");
        let mut right_entries: Vec<_> = right_morphism.vertex_map.iter().collect();
        right_entries.sort_by_key(|(k, _)| k.as_str());
        for (src, tgt) in &right_entries {
            println!("  {src} -> {tgt}");
        }
    }

    Ok(())
}

pub fn cmd_scaffold(
    protocol_name: &str,
    schema_path: &Path,
    depth: usize,
    max_terms: usize,
    json: bool,
    file_class: Option<FileClass>,
    verbose: bool,
) -> Result<()> {
    let schema = load::load_protocol_schema(schema_path, protocol_name, file_class, verbose)?;
    let theory_registry = build_theory_registry(protocol_name)?;

    if verbose {
        eprintln!(
            "Scaffolding test data for schema ({} vertices, {} edges), depth={depth}, max_terms={max_terms}",
            schema.vertex_count(),
            schema.edge_count(),
        );
    }

    let config = panproto_core::gat::FreeModelConfig {
        max_depth: depth,
        max_terms_per_sort: max_terms,
    };

    // Build a model seeded from the schema's actual structure.
    // Map schema vertex IDs as carrier elements for "Vertex"-like sorts,
    // and schema edges as carrier elements for "Edge"-like sorts.
    let vertex_ids: Vec<String> = schema.vertices.keys().map(ToString::to_string).collect();
    let edge_strs: Vec<String> = schema
        .edges
        .keys()
        .map(|e| {
            let label = e.name.as_deref().unwrap_or("");
            format!("{}→{} {label}", e.src, e.tgt)
        })
        .collect();

    for (name, theory) in &theory_registry {
        // Build a free model from the theory to get the abstract structure.
        let free = panproto_core::gat::free_model(theory, &config)
            .into_diagnostic()
            .wrap_err_with(|| format!("free model construction failed for theory '{name}'"))?;
        if !free.is_complete {
            eprintln!(
                "warning: free model for theory '{name}' truncated at depth {depth}; scaffolded \
                 data may be incomplete (increase --depth for a complete model)"
            );
        }
        let model = free.model;

        if json {
            // Merge free model carriers with schema elements for richer output.
            let mut carriers: HashMap<String, Vec<String>> = HashMap::new();

            for (sort, values) in &model.sort_interp {
                let mut sort_values: Vec<String> =
                    values.iter().map(|v| format!("{v:?}")).collect();

                // Augment with schema data when the sort name suggests vertices/edges.
                let sort_lower = sort.to_lowercase();
                if sort_lower.contains("vertex")
                    || sort_lower.contains("node")
                    || sort_lower.contains("object")
                {
                    for vid in &vertex_ids {
                        sort_values.push(format!("Str(\"{vid}\")"));
                    }
                } else if sort_lower.contains("edge")
                    || sort_lower.contains("arrow")
                    || sort_lower.contains("morphism")
                {
                    for estr in &edge_strs {
                        sort_values.push(format!("Str(\"{estr}\")"));
                    }
                }

                carriers.insert(sort.clone(), sort_values);
            }

            let output = serde_json::to_string_pretty(&carriers)
                .into_diagnostic()
                .wrap_err("failed to serialize scaffold")?;
            println!("{output}");
        } else {
            println!("Theory '{name}':");
            println!(
                "  schema: {} vertices, {} edges",
                vertex_ids.len(),
                edge_strs.len()
            );
            for (sort, values) in &model.sort_interp {
                println!("  sort '{sort}': {} element(s)", values.len());
                if verbose {
                    for (i, v) in values.iter().enumerate() {
                        println!("    [{i}] {v:?}");
                    }
                }
            }
        }
    }

    Ok(())
}

pub fn cmd_normalize(
    protocol_name: &str,
    schema_path: &Path,
    identifications: &[String],
    json: bool,
    file_class: Option<FileClass>,
    verbose: bool,
) -> Result<()> {
    let schema = load::load_protocol_schema(schema_path, protocol_name, file_class, verbose)?;
    let theory_registry = build_theory_registry(protocol_name)?;

    if verbose {
        eprintln!(
            "Normalizing schema ({} vertices, {} edges)",
            schema.vertex_count(),
            schema.edge_count(),
        );
    }

    // Validate that identified elements exist in the schema.
    // Parse identifications: each is "A=B".
    let mut ident_pairs: Vec<(std::sync::Arc<str>, std::sync::Arc<str>)> = Vec::new();
    for ident in identifications {
        let parts: Vec<&str> = ident.split('=').collect();
        if parts.len() != 2 {
            miette::bail!("invalid identification '{ident}': expected 'A=B' format");
        }
        ident_pairs.push((parts[0].into(), parts[1].into()));
    }

    if ident_pairs.is_empty() {
        miette::bail!("at least one --identify pair is required (e.g., --identify A=B)");
    }

    // Warn if identified names don't appear in the schema as vertices.
    for (a, b) in &ident_pairs {
        if !schema.vertices.contains_key(a.as_ref())
            && !schema
                .edges
                .keys()
                .any(|e| e.name.as_deref() == Some(a.as_ref()))
        {
            eprintln!("warning: '{a}' not found as a vertex or edge name in schema");
        }
        if !schema.vertices.contains_key(b.as_ref())
            && !schema
                .edges
                .keys()
                .any(|e| e.name.as_deref() == Some(b.as_ref()))
        {
            eprintln!("warning: '{b}' not found as a vertex or edge name in schema");
        }
    }

    for (name, theory) in &theory_registry {
        match panproto_core::gat::quotient(theory, &ident_pairs) {
            Ok(simplified) => {
                if json {
                    let info = serde_json::json!({
                        "theory": name,
                        "original_sorts": theory.sorts.len(),
                        "original_ops": theory.ops.len(),
                        "simplified_sorts": simplified.sorts.len(),
                        "simplified_ops": simplified.ops.len(),
                        "sorts": simplified.sorts.iter().map(|s| s.name.to_string()).collect::<Vec<_>>(),
                        "operations": simplified.ops.iter().map(|o| o.name.to_string()).collect::<Vec<_>>(),
                    });
                    let output = serde_json::to_string_pretty(&info)
                        .into_diagnostic()
                        .wrap_err("failed to serialize")?;
                    println!("{output}");
                } else {
                    println!("Theory '{name}':");
                    println!(
                        "  {} sorts -> {} sorts",
                        theory.sorts.len(),
                        simplified.sorts.len()
                    );
                    println!(
                        "  {} operations -> {} operations",
                        theory.ops.len(),
                        simplified.ops.len()
                    );
                    if verbose {
                        println!("  Remaining sorts:");
                        for sort in simplified.sorts {
                            println!("    {}", sort.name);
                        }
                        println!("  Remaining operations:");
                        for op in simplified.ops {
                            println!("    {}", op.name);
                        }
                    }
                }
            }
            Err(e) => {
                println!("error: cannot normalize theory '{name}': {e}");
                println!("  hint: check that the identified elements have compatible arities");
            }
        }
    }

    Ok(())
}

pub fn cmd_typecheck(
    src_path: &Path,
    tgt_path: &Path,
    migration_path: &Path,
    verbose: bool,
) -> Result<()> {
    let src_schema: Schema = load_json(src_path)?;
    let tgt_schema: Schema = load_json(tgt_path)?;
    let migration: Migration = load_json(migration_path)?;

    if verbose {
        eprintln!(
            "Type-checking migration: {} vertex mappings, {} edge mappings",
            migration.vertex_map.len(),
            migration.edge_map.len()
        );
    }

    // Run GAT-level validation.
    let diag = vcs::gat_validate::validate_migration(&src_schema, &tgt_schema, &migration);

    // Also type-check any protocol theories.
    let protocol_name = &src_schema.protocol;
    let theory_diag = build_theory_registry(protocol_name).map_or_else(
        |_| Vec::new(),
        |registry| {
            let mut errors = Vec::new();
            for (name, theory) in &registry {
                let td = vcs::gat_validate::validate_theory_equations(theory);
                for e in td.all_errors() {
                    errors.push(format!("theory '{name}': {e}"));
                }
            }
            errors
        },
    );

    let mut has_errors = false;

    if !diag.migration_warnings.is_empty() {
        println!("Migration warnings:");
        for w in &diag.migration_warnings {
            println!("  warning: {w}");
        }
    }

    if diag.has_errors() {
        has_errors = true;
        println!("Migration errors:");
        for e in &diag.all_errors() {
            println!("  error: {e}");
        }
    }

    if !theory_diag.is_empty() {
        has_errors = true;
        println!("Theory type-check errors:");
        for e in &theory_diag {
            println!("  error: {e}");
        }
    }

    if has_errors {
        miette::bail!("type-check failed");
    }

    println!("Type-check passed.");
    Ok(())
}

/// One theory's contribution to a `schema verify` run.
#[derive(serde::Serialize)]
struct TheoryVerification {
    /// The theory's registry name.
    theory: String,
    /// `passed`, `failed` or `incomplete`.
    status: String,
    /// Equations checked and refuted.
    violations: Vec<VerificationViolation>,
    /// Why the check did not complete, when it did not.
    #[serde(skip_serializing_if = "Option::is_none")]
    incomplete_reason: Option<String>,
}

/// A refuted equation, rendered for machine-readable output.
#[derive(serde::Serialize)]
struct VerificationViolation {
    equation: String,
    assignment: BTreeMap<String, String>,
    lhs: String,
    rhs: String,
}

/// The whole run's outcome.
#[derive(serde::Serialize)]
struct VerificationRun {
    /// `passed`, `failed` or `incomplete`: the weakest outcome any
    /// theory reported.
    status: String,
    theories: Vec<TheoryVerification>,
}

impl VerificationRun {
    /// Aggregate per-theory outcomes into the run's outcome.
    ///
    /// A run is only as strong as its weakest theory. One refutation
    /// fails the run. One theory that was never checked leaves the run
    /// unable to claim the schema verified, however many others passed,
    /// which is the whole point of keeping `incomplete` apart from
    /// `passed`.
    fn new(mut theories: Vec<TheoryVerification>) -> Self {
        // The registry is a `HashMap`, so it enumerates in hash-seed
        // order. Machine-readable output that reorders between runs is
        // a diff for every consumer, so name order decides.
        theories.sort_by(|a, b| a.theory.cmp(&b.theory));
        let status = if theories.iter().any(|t| t.status == "failed") {
            "failed"
        } else if theories.iter().any(|t| t.status == "incomplete") {
            "incomplete"
        } else {
            "passed"
        };
        Self {
            status: status.to_owned(),
            theories,
        }
    }

    /// The theories that were never checked.
    fn unchecked(&self) -> Vec<&str> {
        self.theories
            .iter()
            .filter(|t| t.status == "incomplete")
            .map(|t| t.theory.as_str())
            .collect()
    }
}

/// Verify a schema against every theory its protocol registers.
///
/// The three outcomes are kept apart. `passed` means every requested
/// theory was checked exhaustively and holds; `failed` means an
/// equation was refuted; `incomplete` means at least one theory was
/// never checked, because it does not typecheck or because its
/// assignment enumeration ran out of budget. Only `passed` exits zero,
/// unless `allow_incomplete` is set, which downgrades `incomplete`
/// (never `failed`) to a success exit while still saying so.
pub fn cmd_verify(
    protocol_name: &str,
    schema_path: &Path,
    max_assignments: usize,
    format: &str,
    allow_incomplete: bool,
    file_class: Option<FileClass>,
    verbose: bool,
) -> Result<()> {
    if format != "text" && format != "json" {
        miette::bail!("unknown --format {format:?}; expected 'text' or 'json'");
    }
    let schema = load::load_protocol_schema(schema_path, protocol_name, file_class, verbose)?;
    let theory_registry = build_theory_registry(protocol_name)?;

    if verbose {
        eprintln!(
            "Verifying schema ({} vertices, {} edges) against {} theories (max_assignments={max_assignments})",
            schema.vertex_count(),
            schema.edge_count(),
            theory_registry.len()
        );
    }

    let options = panproto_core::gat::CheckModelOptions { max_assignments };
    let mut results: Vec<TheoryVerification> = Vec::with_capacity(theory_registry.len());

    for (name, theory) in &theory_registry {
        let model = build_schema_model(&schema, name, theory);
        let report = panproto_core::gat::verify_model(&model, theory, &options);
        results.push(TheoryVerification {
            theory: name.clone(),
            status: report.status().to_string(),
            violations: report
                .violations
                .iter()
                .map(|v| VerificationViolation {
                    equation: v.equation.to_string(),
                    assignment: v
                        .assignment
                        .iter()
                        .map(|(var, val)| (var.to_string(), format!("{val:?}")))
                        .collect(),
                    lhs: format!("{:?}", v.lhs_value),
                    rhs: format!("{:?}", v.rhs_value),
                })
                .collect(),
            incomplete_reason: report.incomplete.as_ref().map(ToString::to_string),
        });
    }

    let run = VerificationRun::new(results);

    if format == "json" {
        println!("{}", serde_json::to_string_pretty(&run).into_diagnostic()?);
    } else {
        print_verification_text(&run);
    }

    match run.status.as_str() {
        "failed" => {
            let n: usize = run.theories.iter().map(|t| t.violations.len()).sum();
            miette::bail!("verification failed with {n} equation violation(s)");
        }
        "incomplete" if !allow_incomplete => {
            miette::bail!(
                "verification incomplete: {} was not checked, so this schema is \
                 neither verified nor refuted; pass --allow-incomplete to accept that",
                run.unchecked().join(", ")
            );
        }
        _ => Ok(()),
    }
}

/// Render a verification run for a terminal.
fn print_verification_text(run: &VerificationRun) {
    for t in &run.theories {
        match t.status.as_str() {
            "passed" => println!("Theory '{}': all equations satisfied.", t.theory),
            "incomplete" => println!(
                "Theory '{}': NOT CHECKED: {}",
                t.theory,
                t.incomplete_reason.as_deref().unwrap_or("unknown reason"),
            ),
            _ => {
                println!(
                    "Theory '{}': {} equation violation(s):",
                    t.theory,
                    t.violations.len()
                );
                for v in &t.violations {
                    let assignment: Vec<String> = v
                        .assignment
                        .iter()
                        .map(|(var, val)| format!("{var}={val}"))
                        .collect();
                    println!(
                        "  equation '{}' violated when {}: LHS={}, RHS={}",
                        v.equation,
                        assignment.join(", "),
                        v.lhs,
                        v.rhs
                    );
                }
            }
        }
    }

    match run.status.as_str() {
        "passed" => println!("Verification passed."),
        "failed" => println!("Verification FAILED."),
        _ => println!(
            "Verification INCOMPLETE: {} of {} theories were not checked.",
            run.theories
                .iter()
                .filter(|t| t.status == "incomplete")
                .count(),
            run.theories.len(),
        ),
    }
}

/// Options controlling diff output format.
#[allow(clippy::struct_excessive_bools)]
pub struct DiffOptions {
    pub stat: bool,
    pub name_only: bool,
    pub name_status: bool,
    pub staged: bool,
    pub verbose: bool,
    pub detect_renames: bool,
    pub theory: bool,
    pub optic_kind: bool,
}

pub fn cmd_diff(
    old_path: Option<&Path>,
    new_path: Option<&Path>,
    opts: &DiffOptions,
) -> Result<()> {
    let DiffOptions {
        stat,
        name_only,
        name_status,
        staged,
        verbose,
        detect_renames,
        theory,
        optic_kind,
    } = *opts;
    if staged {
        return cmd_diff_staged(opts);
    }

    let old_path =
        old_path.ok_or_else(|| miette::miette!("old schema path is required (or use --staged)"))?;
    let new_path =
        new_path.ok_or_else(|| miette::miette!("new schema path is required (or use --staged)"))?;

    let options = load::LoadOptions {
        protocol: None,
        file_class: None,
        verbose,
    };
    let old_schema = load::load_schema(old_path, &options)?.schema;
    let new_schema = load::load_schema(new_path, &options)?.schema;

    if verbose {
        eprintln!(
            "Diffing schemas: {} vertices / {} edges vs {} vertices / {} edges",
            old_schema.vertex_count(),
            old_schema.edge_count(),
            new_schema.vertex_count(),
            new_schema.edge_count()
        );
    }

    let schema_diff = panproto_core::check::diff::diff(&old_schema, &new_schema);
    print_diff(
        &schema_diff,
        &old_schema,
        &new_schema,
        stat,
        name_only,
        name_status,
    );
    if detect_renames {
        print_detected_renames(&old_schema, &new_schema);
    }
    if theory {
        print_theory_diff(&old_schema, &new_schema);
    }
    if optic_kind {
        print_optic_kind(&old_schema, &new_schema);
    }
    Ok(())
}

/// Classify backward-compatibility between two schema versions.
///
/// Each operand is loaded through [`load::load_schema`], so the two
/// versions may be given as panproto schema JSON files, as single
/// schema documents, or as project directories: a manifest-backed
/// project is parsed as one bundle, which resolves references across
/// documents and so compares the same assembled schema that `add`
/// would stage. A directory with no manifest is parsed as a bundle in
/// `protocol_name`.
///
/// A manifest-backed operand takes its protocol from its manifest, and
/// a `--protocol` that disagrees is a usage error rather than a silent
/// override; `--protocol` still selects the classifier, and must
/// therefore agree with both operands.
///
/// Runs a structural diff, classifies it against `protocol_name` via
/// [`classify_with_schemas`](panproto_core::check::classify_with_schemas),
/// prints the changes grouped by tier, and terminates the process with a
/// CI-usable status code: `0` when no breaking changes are found, `1`
/// when at least one breaking change is found, and `2` on a usage or
/// load error (unreadable schema, unknown protocol, protocol/manifest
/// disagreement, or bad `--format`).
///
/// This command owns its exit code, so it never returns; the `!` return
/// type coerces to the `Result<()>` the dispatcher expects.
pub fn cmd_compat(
    old_path: &Path,
    new_path: &Path,
    protocol_name: &str,
    format: &str,
    file_class: Option<FileClass>,
    verbose: bool,
) -> ! {
    use panproto_core::check;

    // Load-or-usage failures must exit 2, distinct from the exit-1
    // breaking-change code, so `?` (which surfaces as exit 1) is avoided.
    let options = load::LoadOptions {
        protocol: Some(protocol_name),
        file_class,
        verbose,
    };
    let old = match load::load_schema(old_path, &options) {
        Ok(s) => s,
        Err(e) => exit_usage(&format!("{e:?}")),
    };
    let new = match load::load_schema(new_path, &options) {
        Ok(s) => s,
        Err(e) => exit_usage(&format!("{e:?}")),
    };
    let protocol = match resolve_protocol(protocol_name) {
        Ok(p) => p,
        Err(e) => exit_usage(&format!("{e:?}")),
    };
    for (path, loaded) in [(old_path, &old), (new_path, &new)] {
        if let Some(declared) = loaded.conflicting_protocol(protocol_name) {
            eprintln!(
                "warning: {} declares protocol {declared:?}; classifying it as {protocol_name:?}",
                path.display()
            );
        }
    }
    let (old_schema, new_schema) = (old.schema, new.schema);

    if verbose {
        eprintln!(
            "Classifying {} ({}) vs {} ({}) against protocol '{protocol_name}'",
            old_path.display(),
            old.kind.label(),
            new_path.display(),
            new.kind.label(),
        );
    }

    let schema_diff = check::diff::diff(&old_schema, &new_schema);
    let report = check::classify_with_schemas(&schema_diff, &protocol, &old_schema, &new_schema);

    match format {
        "text" => print!("{}", check::report_text(&report)),
        "json" => println!("{}", check::report_json(&report)),
        other => exit_usage(&format!(
            "unknown --format {other:?}; expected 'text' or 'json'"
        )),
    }

    if report.breaking.is_empty() {
        std::process::exit(0);
    }
    std::process::exit(1);
}

/// Print an error to stderr and exit with the usage/load status code (2).
fn exit_usage(msg: &str) -> ! {
    eprintln!("error: {msg}");
    std::process::exit(2);
}

/// Diff the staged schema against HEAD.
fn cmd_diff_staged(opts: &DiffOptions) -> Result<()> {
    let DiffOptions {
        stat,
        name_only,
        name_status,
        detect_renames,
        theory,
        optic_kind,
        ..
    } = *opts;

    let repo = open_repo()?;
    let index_path = repo.store().root().join("index.json");
    if !index_path.exists() {
        miette::bail!("nothing staged");
    }
    let index: vcs::Index = load_json(&index_path)?;
    let staged_entry = index
        .staged
        .ok_or_else(|| miette::miette!("nothing staged"))?;

    let head_id = vcs::store::resolve_head(repo.store())
        .into_diagnostic()?
        .ok_or_else(|| miette::miette!("no commits yet — use diff with file paths instead"))?;
    let head_obj = repo.store().get(&head_id).into_diagnostic()?;
    let vcs::Object::Commit(head_commit) = head_obj else {
        miette::bail!("HEAD does not point to a commit");
    };
    let proto = vcs::tree::project_coproduct_protocol();
    let old_schema = vcs::tree::assemble_schema_dyn(repo.store(), &head_commit.schema_id, &proto)
        .into_diagnostic()?;
    let new_schema = vcs::tree::assemble_schema_dyn(repo.store(), &staged_entry.schema_id, &proto)
        .into_diagnostic()?;

    let schema_diff = panproto_core::check::diff::diff(&old_schema, &new_schema);
    print_diff(
        &schema_diff,
        &old_schema,
        &new_schema,
        stat,
        name_only,
        name_status,
    );
    if detect_renames {
        print_detected_renames(&old_schema, &new_schema);
    }
    if theory {
        let staged_commit = vcs::CommitObject::builder(staged_entry.schema_id, "", "", "").build();
        print_stored_theory_diff(
            repo.store(),
            &head_commit,
            &staged_commit,
            &old_schema,
            &new_schema,
        );
    }
    if optic_kind {
        print_optic_kind(&old_schema, &new_schema);
    }
    Ok(())
}

/// Print the optic classification of the diff between two schemas.
///
/// Auto-generates a protolens chain and classifies it as iso, lens,
/// prism, affine, or traversal based on complement structure.
pub fn print_optic_kind(old_schema: &Schema, new_schema: &Schema) {
    let protocol = match resolve_protocol(&old_schema.protocol) {
        Ok(p) => p,
        Err(_) => {
            if let Ok(p) = resolve_protocol("atproto") {
                p
            } else {
                println!("\nCould not resolve protocol for optic classification.");
                return;
            }
        }
    };

    let config = panproto_core::lens::AutoLensConfig::default();
    match panproto_core::lens::auto_generate(old_schema, new_schema, &protocol, &config) {
        Ok(result) => {
            let kind = classify_chain_optic_kind(&result.chain);
            println!("\nOptic classification: {kind}");
        }
        Err(e) => {
            println!("\nCould not classify optic kind: {e}");
        }
    }
}

/// Classify a protolens chain's optic kind based on complement constructors.
fn classify_chain_optic_kind(chain: &panproto_core::lens::ProtolensChain) -> &'static str {
    if chain.steps.is_empty() {
        return "iso";
    }

    let mut has_added = false;
    let mut has_dropped = false;

    for step in &chain.steps {
        classify_complement_kind(
            &step.complement_constructor,
            &mut has_added,
            &mut has_dropped,
        );
    }

    match (has_added, has_dropped) {
        (false, false) => "iso",
        (true, false) => "lens",
        (false, true) => "prism",
        (true, true) => "affine",
    }
}

/// Recursively classify a complement constructor.
fn classify_complement_kind(
    cc: &panproto_core::lens::protolens::ComplementConstructor,
    has_added: &mut bool,
    has_dropped: &mut bool,
) {
    use panproto_core::lens::protolens::ComplementConstructor;
    match cc {
        ComplementConstructor::Empty => {}
        ComplementConstructor::AddedElement { .. } => {
            *has_added = true;
        }
        ComplementConstructor::Composite(subs) => {
            for sub in subs {
                classify_complement_kind(sub, has_added, has_dropped);
            }
        }
        _ => {
            *has_dropped = true;
        }
    }
}

/// Print detected vertex and edge renames between two schemas.
pub fn print_detected_renames(old_schema: &Schema, new_schema: &Schema) {
    let vertex_renames = vcs::rename_detect::detect_vertex_renames(old_schema, new_schema, 0.3);
    let edge_renames = vcs::rename_detect::detect_edge_renames(old_schema, new_schema, 0.3);

    if vertex_renames.is_empty() && edge_renames.is_empty() {
        println!("\nNo renames detected.");
        return;
    }

    println!("\nDetected renames:");
    for r in &vertex_renames {
        println!(
            "  vertex {} -> {} (confidence: {:.2})",
            r.rename.old, r.rename.new, r.confidence
        );
    }
    for r in &edge_renames {
        println!(
            "  edge {} -> {} (confidence: {:.2})",
            r.rename.old, r.rename.new, r.confidence
        );
    }
}

pub fn print_diff(
    schema_diff: &panproto_core::check::diff::SchemaDiff,
    old_schema: &Schema,
    new_schema: &Schema,
    stat: bool,
    name_only: bool,
    name_status: bool,
) {
    if schema_diff.is_empty() {
        println!("Schemas are identical.");
        return;
    }

    if stat {
        println!("{}", format::format_diff_stat(schema_diff));
        return;
    }

    if name_only {
        println!(
            "{}",
            format::format_diff_name_only(schema_diff, old_schema, new_schema)
        );
        return;
    }

    if name_status {
        println!(
            "{}",
            format::format_diff_name_status(schema_diff, old_schema, new_schema)
        );
        return;
    }

    // Default detailed output.
    let total = schema_diff.added_vertices.len()
        + schema_diff.removed_vertices.len()
        + schema_diff.added_edges.len()
        + schema_diff.removed_edges.len()
        + schema_diff.kind_changes.len()
        + schema_diff.modified_constraints.len();
    println!("{total} change(s) detected:\n");

    for v in &schema_diff.added_vertices {
        let kind = new_schema
            .vertices
            .get(v.as_str())
            .map_or("?", |vtx| &vtx.kind);
        println!("  + vertex {v} ({kind})");
    }
    for v in &schema_diff.removed_vertices {
        let kind = old_schema
            .vertices
            .get(v.as_str())
            .map_or("?", |vtx| &vtx.kind);
        println!("  - vertex {v} ({kind})");
    }
    for kc in &schema_diff.kind_changes {
        println!(
            "  ~ vertex {}: {} -> {}",
            kc.vertex_id, kc.old_kind, kc.new_kind
        );
    }
    for e in &schema_diff.added_edges {
        let label = e.name.as_deref().unwrap_or("");
        println!("  + edge {} -> {} ({}) {label}", e.src, e.tgt, e.kind);
    }
    for e in &schema_diff.removed_edges {
        let label = e.name.as_deref().unwrap_or("");
        println!("  - edge {} -> {} ({}) {label}", e.src, e.tgt, e.kind);
    }
    for (vid, cdiff) in &schema_diff.modified_constraints {
        for c in &cdiff.added {
            println!("  + constraint {vid}: {} = {}", c.sort, c.value);
        }
        for c in &cdiff.removed {
            println!("  - constraint {vid}: {} = {}", c.sort, c.value);
        }
        for c in &cdiff.changed {
            println!(
                "  ~ constraint {vid}: {} = {} -> {}",
                c.sort, c.old_value, c.new_value
            );
        }
    }
}

fn show_commit(
    repo: &vcs::Repository,
    id: &vcs::ObjectId,
    c: &vcs::CommitObject,
    fmt: Option<&str>,
    stat: bool,
) -> Result<()> {
    if let Some(fmt_str) = fmt {
        println!("{}", format::format_commit(c, fmt_str)?);
        return Ok(());
    }

    println!("commit {id}");
    println!("Schema:    {}", c.schema_id);
    println!(
        "Parents:   {}",
        c.parents
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    );
    if let Some(mig_id) = c.migration_id {
        println!("Migration: {mig_id}");
    }
    println!("Protocol:  {}", c.protocol);
    println!("Author:    {}", c.author);
    println!(
        "Date:      {}",
        super::helpers::format_timestamp(c.timestamp)
    );
    println!("\n    {}", c.message);

    if stat && let Some(parent_id) = c.parents.first() {
        let parent_obj = repo.store().get(parent_id).into_diagnostic()?;
        if let vcs::Object::Commit(parent_commit) = parent_obj {
            let proto = vcs::tree::project_coproduct_protocol();
            if let (Ok(old_s), Ok(new_s)) = (
                vcs::tree::assemble_schema_dyn(repo.store(), &parent_commit.schema_id, &proto),
                vcs::tree::assemble_schema_dyn(repo.store(), &c.schema_id, &proto),
            ) {
                let d = panproto_core::check::diff::diff(&old_s, &new_s);
                println!("\n {}", format::format_diff_stat(&d));
            }
        }
    }
    Ok(())
}

pub fn cmd_show(target: &str, fmt: Option<&str>, stat: bool) -> Result<()> {
    let repo = open_repo()?;
    let id = vcs::refs::resolve_ref(repo.store(), target)
        .into_diagnostic()
        .wrap_err_with(|| format!("cannot resolve '{target}'"))?;

    let object = repo.store().get(&id).into_diagnostic()?;
    match object {
        vcs::Object::Commit(c) => show_commit(&repo, &id, &c, fmt, stat)?,
        vcs::Object::Migration { src, tgt, mapping } => {
            println!("migration {id}");
            println!("Source:    {src}");
            println!("Target:    {tgt}");
            println!("Vertex mappings: {}", mapping.vertex_map.len());
            println!("Edge mappings:   {}", mapping.edge_map.len());
        }
        vcs::Object::Tag(tag) => {
            println!("tag {id}");
            println!("Target:    {}", tag.target);
            println!("Tagger:    {}", tag.tagger);
            println!(
                "Date:      {}",
                super::helpers::format_timestamp(tag.timestamp)
            );
            println!("\n    {}", tag.message);
        }
        vcs::Object::DataSet(ds) => {
            println!("dataset {id}");
            println!("Schema:    {}", ds.schema_id);
            println!("Records:   {}", ds.record_count);
            println!("Size:      {} bytes", ds.data.len());
        }
        vcs::Object::Complement(comp) => {
            println!("complement {id}");
            println!("Migration: {}", comp.migration_id);
            println!("Data:      {}", comp.data_id);
            println!("Size:      {} bytes", comp.complement.len());
        }
        vcs::Object::Protocol(proto) => {
            println!("protocol {id}");
            println!("Name:      {}", proto.name);
            println!("Schema theory: {}", proto.schema_theory);
            println!("Instance theory: {}", proto.instance_theory);
            println!("Object kinds: {}", proto.obj_kinds.len());
        }
        vcs::Object::ProtocolEnvironment(environment) => {
            println!("protocol_environment {id}");
            for (name, protocol) in environment.iter() {
                println!("{name}: {protocol}");
            }
        }
        vcs::Object::Expr(expr) => {
            println!("expr {id}");
            println!("{expr:?}");
        }
        vcs::Object::EditLog(el) => {
            println!("editlog {id}");
            println!("Schema:     {}", el.schema_id);
            println!("Data:       {}", el.data_id);
            println!("Edits:      {}", el.edit_count);
            println!("Complement: {}", el.final_complement);
            println!("Size:       {} bytes", el.edits.len());
        }
        vcs::Object::Theory(theory) => {
            println!("theory {id}");
            println!("Name:       {}", theory.name);
            println!("Sorts:      {}", theory.sorts.len());
            println!("Operations: {}", theory.ops.len());
            println!("Equations:  {}", theory.eqs.len());
        }
        vcs::Object::TheoryMorphism(morph) => {
            println!("theory_morphism {id}");
            println!("Name:      {}", morph.name);
            println!("Domain:    {}", morph.domain);
            println!("Codomain:  {}", morph.codomain);
            println!("Sort map:  {}", morph.sort_map.len());
            println!("Op map:    {}", morph.op_map.len());
        }
        vcs::Object::CstComplement(cst_comp) => {
            println!("cst_complement {id}");
            println!("Data ID:         {}", cst_comp.data_id);
            println!("Complement size: {} bytes", cst_comp.cst_complement.len());
        }
        vcs::Object::FileSchema(file) => {
            println!("file_schema {id}");
            println!("Path:     {}", file.path);
            println!("Protocol: {}", file.protocol);
            println!("Vertices: {}", file.schema.vertices.len());
            println!("Edges:    {}", file.schema.edges.len());
        }
        vcs::Object::SchemaTree(tree) => {
            println!("schema_tree {id}");
            match tree.as_ref() {
                vcs::SchemaTreeObject::SingleLeaf { file_schema_id } => {
                    println!("Entries:  1");
                    println!("  single  {file_schema_id}");
                }
                vcs::SchemaTreeObject::Directory { .. } => {
                    let sorted = tree.sorted_entries();
                    println!("Entries:  {}", sorted.len());
                    for (name, entry) in sorted {
                        let (kind, child_id) = match entry {
                            vcs::SchemaTreeEntry::File(child) => ("file", child),
                            vcs::SchemaTreeEntry::Tree(child) => ("tree", child),
                        };
                        println!("  {kind}  {child_id}  {name}");
                    }
                }
            }
        }
        vcs::Object::FlatSchema(schema) => {
            println!("flat_schema {id}");
            println!("Protocol: {}", schema.protocol);
            println!("Vertices: {}", schema.vertices.len());
            println!("Edges:    {}", schema.edges.len());
        }
        other => {
            println!("{} {id}", other.type_name());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{
        FUNCTOR_RESTRICT_ERROR, TheoryVerification, VerificationRun, VerificationViolation,
        WTYPE_RESTRICT_ERROR, report_theory_typecheck,
    };

    #[test]
    fn restrict_lift_errors_name_filtered_forward_transport() {
        assert_eq!(
            WTYPE_RESTRICT_ERROR, "filtered source-to-target W-type lift failed",
            "the W-type restrict error must state the implemented direction",
        );
        assert_eq!(
            FUNCTOR_RESTRICT_ERROR, "filtered source-to-target functor lift failed",
            "the functor restrict error must state the implemented direction",
        );
        assert!(
            !WTYPE_RESTRICT_ERROR.contains("Delta") && !FUNCTOR_RESTRICT_ERROR.contains("Delta"),
            "restrict errors must not use categorical Delta terminology",
        );
    }

    #[test]
    fn theory_typecheck_ok_when_no_errors() {
        assert!(report_theory_typecheck(&[]).is_ok());
    }

    #[test]
    fn theory_typecheck_errs_and_names_each_error() {
        let errors = vec![
            "theory 'example': sort 'Foo' is undefined".to_string(),
            "theory 'example': operation 'bar' arity mismatch".to_string(),
        ];
        let Err(err) = report_theory_typecheck(&errors) else {
            panic!("non-empty type errors must produce an Err (non-zero exit)");
        };
        let rendered = err.to_string();
        assert!(
            rendered.contains("sort 'Foo' is undefined"),
            "diagnostic must name the first error, got: {rendered}"
        );
        assert!(
            rendered.contains("operation 'bar' arity mismatch"),
            "diagnostic must name the second error, got: {rendered}"
        );
    }

    // --- verification status aggregation ---

    fn theory_result(name: &str, status: &str, violations: usize) -> TheoryVerification {
        TheoryVerification {
            theory: name.to_owned(),
            status: status.to_owned(),
            violations: (0..violations)
                .map(|i| VerificationViolation {
                    equation: format!("eq{i}"),
                    assignment: BTreeMap::new(),
                    lhs: "0".into(),
                    rhs: "1".into(),
                })
                .collect(),
            incomplete_reason: (status == "incomplete").then(|| "budget exhausted".to_owned()),
        }
    }

    #[test]
    fn every_theory_passing_passes_the_run() {
        let run = VerificationRun::new(vec![
            theory_result("ThGraph", "passed", 0),
            theory_result("ThMulti", "passed", 0),
        ]);
        assert_eq!(run.status, "passed");
        assert_eq!(run.unchecked(), Vec::<&str>::new());
    }

    #[test]
    fn one_unchecked_theory_makes_the_run_incomplete() {
        // This is the shape the command used to report as a pass: every
        // theory it managed to check was satisfied, and the one it
        // skipped contributed no violations to count.
        let run = VerificationRun::new(vec![
            theory_result("ThGraph", "passed", 0),
            theory_result("ThMeta", "incomplete", 0),
            theory_result("ThMulti", "passed", 0),
        ]);
        assert_eq!(run.status, "incomplete");
        assert_eq!(run.unchecked(), vec!["ThMeta"]);
    }

    #[test]
    fn a_refutation_outranks_an_incomplete_theory() {
        // A schema with a known violation is refuted whether or not
        // some other theory finished, so `failed` wins over
        // `incomplete`.
        let run = VerificationRun::new(vec![
            theory_result("ThGraph", "incomplete", 0),
            theory_result("ThMulti", "failed", 2),
        ]);
        assert_eq!(run.status, "failed");
    }

    #[test]
    fn an_empty_run_has_nothing_to_report_and_passes() {
        let run = VerificationRun::new(Vec::new());
        assert_eq!(run.status, "passed");
    }
}
