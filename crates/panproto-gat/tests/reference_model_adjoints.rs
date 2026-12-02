//! The free extension and the right Kan extension of models, checked
//! against their universal properties on the reference algebras.
//!
//! `Σ_F` is left adjoint to the reduct `Δ_F` and `Π_F` right adjoint to it,
//! which determines each up to isomorphism: for every model `N` of the
//! codomain, `Hom(Σ_F M, N) ≅ Hom(M, Δ_F N)` through `h ↦ Δ_F(h) ∘ η`, and
//! `Hom(Δ_F N, M) ≅ Hom(N, Π_F M)` through `k ↦ ε ∘ Δ_F(k)`. Each test
//! runs the production construction, converts its result to a
//! `panproto_reference::algebra::Algebra`, and checks, for every model `N`
//! of the codomain over carriers of at most two elements (enumerated
//! exhaustively by the reference and filtered by its equation check), that
//! the two hom-sets the reference enumerates by brute force have the same
//! size and that the transpose is injective, so it is a bijection. The
//! production result is also checked to be a model of the codomain.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

use panproto_gat::{
    Equation, GatError, Model, ModelBudget, ModelValue, OpAssignment, Operation, Sort, SortExpr,
    Term, Theory, TheoryMorphism, pi_model, sigma_model,
};
use panproto_reference::algebra as r;

fn app(op: &str, args: Vec<Term>) -> Term {
    Term::App {
        op: Arc::from(op),
        args,
    }
}

fn var(name: &str) -> Term {
    Term::Var(Arc::from(name))
}

fn binary(name: &str, sort: &str) -> Operation {
    Operation::new(
        name,
        vec![
            (Arc::from("a"), SortExpr::from(sort)),
            (Arc::from("b"), SortExpr::from(sort)),
        ],
        sort,
    )
}

/// A canonical rendering of a model value, with map entries in key order.
fn render(value: &ModelValue) -> String {
    let mut out = String::new();
    render_into(value, &mut out);
    out
}

fn render_into(value: &ModelValue, out: &mut String) {
    match value {
        ModelValue::Str(s) => {
            let _ = write!(out, "{s:?}");
        }
        ModelValue::Int(i) => {
            let _ = write!(out, "{i}");
        }
        ModelValue::Bool(b) => {
            let _ = write!(out, "{b}");
        }
        ModelValue::Null => out.push_str("null"),
        ModelValue::List(items) => {
            out.push('[');
            for item in items {
                render_into(item, out);
                out.push(',');
            }
            out.push(']');
        }
        ModelValue::Map(entries) => {
            let mut keys: Vec<&String> = entries.keys().collect();
            keys.sort();
            out.push('{');
            for key in keys {
                let _ = write!(out, "{key:?}:");
                if let Some(v) = entries.get(key) {
                    render_into(v, out);
                }
                out.push(',');
            }
            out.push('}');
        }
        ModelValue::Constructor { tag, args } => {
            let _ = write!(out, "{tag}(");
            for arg in args {
                render_into(arg, out);
                out.push(',');
            }
            out.push(')');
        }
        other => {
            let _ = write!(out, "{other:?}");
        }
    }
}

fn signature(theory: &Theory) -> r::Signature {
    r::Signature {
        sorts: theory.sorts.iter().map(|s| s.name.to_string()).collect(),
        ops: theory
            .ops
            .iter()
            .map(|o| {
                (
                    o.name.to_string(),
                    o.inputs
                        .iter()
                        .map(|(_, s, _)| s.head().to_string())
                        .collect(),
                    o.output.head().to_string(),
                )
            })
            .collect(),
    }
}

fn reference_term(term: &Term, vars: &[Arc<str>]) -> r::Term {
    match term {
        Term::Var(name) => r::Term::Arg(vars.iter().position(|v| v == name).unwrap_or(usize::MAX)),
        Term::App { op, args } => r::Term::App(
            op.to_string(),
            args.iter().map(|a| reference_term(a, vars)).collect(),
        ),
        other => panic!("not a first-order term: {other}"),
    }
}

fn equations(theory: &Theory) -> Result<Vec<r::Equation>, GatError> {
    theory
        .eqs
        .iter()
        .map(|eq| {
            let ctx = panproto_gat::infer_var_sorts(eq, theory)?;
            let mut vars: Vec<(Arc<str>, String)> = ctx
                .iter()
                .map(|(v, s)| (Arc::clone(v), s.head().to_string()))
                .collect();
            vars.sort();
            let names: Vec<Arc<str>> = vars.iter().map(|(v, _)| Arc::clone(v)).collect();
            Ok(r::Equation {
                vars: vars.into_iter().map(|(_, s)| s).collect(),
                lhs: reference_term(&eq.lhs, &names),
                rhs: reference_term(&eq.rhs, &names),
            })
        })
        .collect()
}

/// A production model as a reference algebra, its tables read by
/// evaluating every operation on every argument tuple.
fn algebra(model: &Model, theory: &Theory) -> Result<r::Algebra, GatError> {
    let mut out = r::Algebra::default();
    let mut by_render: BTreeMap<String, BTreeMap<String, ModelValue>> = BTreeMap::new();
    for sort in &theory.sorts {
        let carrier = model
            .sort_interp
            .get(sort.name.as_ref())
            .ok_or_else(|| GatError::SortNotFound(sort.name.to_string()))?;
        let rendered: BTreeMap<String, ModelValue> =
            carrier.iter().map(|v| (render(v), v.clone())).collect();
        out.carriers
            .insert(sort.name.to_string(), rendered.keys().cloned().collect());
        by_render.insert(sort.name.to_string(), rendered);
    }
    for op in &theory.ops {
        let domains: Vec<Vec<String>> = op
            .inputs
            .iter()
            .map(|(_, s, _)| {
                out.carriers
                    .get(s.head().as_ref())
                    .map(|c| c.iter().cloned().collect())
                    .unwrap_or_default()
            })
            .collect();
        let mut table = BTreeMap::new();
        for args in r::tuples(&domains) {
            let values: Vec<ModelValue> = args
                .iter()
                .zip(&op.inputs)
                .map(|(a, (_, s, _))| by_render[s.head().as_ref()][a].clone())
                .collect();
            table.insert(args, render(&model.eval(&op.name, &values)?));
        }
        out.tables.insert(op.name.to_string(), table);
    }
    Ok(out)
}

/// Every model of `theory` over carriers of the given sizes, by
/// enumerating every table of every operation and keeping the models.
fn all_models(theory: &Theory, sizes: &BTreeMap<String, usize>) -> Vec<r::Algebra> {
    let sig = signature(theory);
    let eqs = equations(theory).unwrap_or_default();
    let mut carriers = BTreeMap::new();
    for sort in &sig.sorts {
        let n = sizes.get(sort).copied().unwrap_or(0);
        let elems: BTreeSet<String> = (0..n).map(|i| format!("{sort}{i}")).collect();
        carriers.insert(sort.clone(), elems);
    }
    let mut partial = vec![r::Algebra {
        carriers,
        tables: BTreeMap::new(),
    }];
    for (op, inputs, output) in &sig.ops {
        let mut next = Vec::new();
        for a in &partial {
            let domains: Vec<Vec<String>> = inputs
                .iter()
                .map(|s| a.carriers[s].iter().cloned().collect())
                .collect();
            let arg_tuples = r::tuples(&domains);
            let outputs: Vec<String> = a.carriers[output].iter().cloned().collect();
            for results in r::tuples(&vec![outputs; arg_tuples.len()]) {
                let mut b = a.clone();
                b.tables.insert(
                    op.clone(),
                    arg_tuples.iter().cloned().zip(results).collect(),
                );
                next.push(b);
            }
        }
        partial = next;
    }
    partial
        .into_iter()
        .filter(|a| r::is_model(&sig, &eqs, a))
        .collect()
}

/// Every assignment of sizes in `0..=max` to the sorts of `theory`.
fn size_assignments(theory: &Theory, max: usize) -> Vec<BTreeMap<String, usize>> {
    let mut out = vec![BTreeMap::new()];
    for sort in &theory.sorts {
        let mut next = Vec::new();
        for partial in &out {
            for n in 0..=max {
                let mut m: BTreeMap<String, usize> = partial.clone();
                m.insert(sort.name.to_string(), n);
                next.push(m);
            }
        }
        out = next;
    }
    out
}

fn sort_map(f: &TheoryMorphism) -> BTreeMap<String, String> {
    f.sort_map
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn op_map(f: &TheoryMorphism, domain: &Theory) -> BTreeMap<String, r::OpImage> {
    f.op_map
        .iter()
        .map(|(k, v)| {
            let image = match v {
                OpAssignment::Op(name) => r::OpImage::Op(name.to_string()),
                OpAssignment::Term(t) => {
                    let params: Vec<Arc<str>> = domain
                        .find_op(k)
                        .map(|o| o.inputs.iter().map(|(n, _, _)| Arc::clone(n)).collect())
                        .unwrap_or_default();
                    r::OpImage::Term(reference_term(t, &params))
                }
            };
            (k.to_string(), image)
        })
        .collect()
}

/// A production model of `domain` from a reference algebra.
fn production_model(a: &r::Algebra, theory: &Theory) -> Model {
    let mut m = Model::new(theory.name.to_string());
    for (sort, carrier) in &a.carriers {
        m.add_sort(
            sort.clone(),
            carrier.iter().map(|e| ModelValue::Str(e.clone())).collect(),
        );
    }
    for (op, table) in &a.tables {
        let table = table.clone();
        m.add_op(op.clone(), move |args: &[ModelValue]| {
            let key: Vec<String> = args
                .iter()
                .map(|v| match v {
                    ModelValue::Str(s) => s.clone(),
                    other => render(other),
                })
                .collect();
            table
                .get(&key)
                .map(|v| ModelValue::Str(v.clone()))
                .ok_or_else(|| GatError::ModelError(format!("no entry for {key:?}")))
        });
    }
    m
}

/// Check `Hom(Σ M, N) ≅ Hom(M, Δ N)` for every model `M` of `domain` and
/// `N` of `codomain` over carriers of at most `max` elements.
fn check_sigma(
    f: &TheoryMorphism,
    domain: &Theory,
    codomain: &Theory,
    max: usize,
) -> Result<usize, GatError> {
    let dom_sig = signature(domain);
    let cod_sig = signature(codomain);
    let cod_eqs = equations(codomain)?;
    let ns: Vec<r::Algebra> = size_assignments(codomain, max)
        .iter()
        .flat_map(|sizes| all_models(codomain, sizes))
        .collect();
    let mut checked = 0;
    for sizes in size_assignments(domain, max) {
        for m_ref in all_models(domain, &sizes) {
            let m = production_model(&m_ref, domain);
            let sigma = sigma_model(f, domain, codomain, &m, &ModelBudget::default())?;
            let sigma_ref = algebra(&sigma.model, codomain)?;
            assert!(
                r::is_model(&cod_sig, &cod_eqs, &sigma_ref),
                "Σ M is not a model"
            );
            let unit: r::Hom = sigma
                .unit
                .iter()
                .map(|(s, pairs)| {
                    (
                        s.clone(),
                        pairs
                            .iter()
                            .map(|(x, y)| (render(x).trim_matches('"').to_owned(), render(y)))
                            .collect(),
                    )
                })
                .collect();
            for n in &ns {
                let delta_n = r::reduct(&dom_sig, &sort_map(f), &op_map(f, domain), n)
                    .ok_or_else(|| GatError::ModelError("reference reduct failed".into()))?;
                let left = r::homs(&cod_sig, &sigma_ref, n);
                let right = r::homs(&dom_sig, &m_ref, &delta_n);
                assert_eq!(left.len(), right.len(), "Hom(ΣM, N) and Hom(M, ΔN) differ");
                let transposes: BTreeSet<r::Hom> = left
                    .iter()
                    .filter_map(|h| {
                        let dh = r::reduct_hom(&dom_sig, &sort_map(f), h)?;
                        r::compose(&dom_sig.sorts, &unit, &dh)
                    })
                    .collect();
                assert_eq!(
                    transposes.len(),
                    left.len(),
                    "the transpose is not injective"
                );
                checked += 1;
            }
        }
    }
    Ok(checked)
}

/// Check `Hom(Δ N, M) ≅ Hom(N, Π M)` for every model `M` of `domain` and
/// `N` of `codomain` over carriers of at most `max` elements.
fn check_pi(
    f: &TheoryMorphism,
    domain: &Theory,
    codomain: &Theory,
    max: usize,
) -> Result<usize, GatError> {
    let dom_sig = signature(domain);
    let cod_sig = signature(codomain);
    let cod_eqs = equations(codomain)?;
    let ns: Vec<r::Algebra> = size_assignments(codomain, max)
        .iter()
        .flat_map(|sizes| all_models(codomain, sizes))
        .collect();
    let mut checked = 0;
    for sizes in size_assignments(domain, max) {
        for m_ref in all_models(domain, &sizes) {
            let m = production_model(&m_ref, domain);
            let pi = pi_model(f, domain, codomain, &m, &ModelBudget::default())?;
            let pi_ref = algebra(&pi, codomain)?;
            assert!(
                r::is_model(&cod_sig, &cod_eqs, &pi_ref),
                "Π M is not a model"
            );
            // The counit at domain sort s reads a family at its identity path.
            let mut counit = r::Hom::new();
            for sort in &domain.sorts {
                let image = f.sort_map[&sort.name].to_string();
                let carrier = pi
                    .sort_interp
                    .get(image.as_str())
                    .ok_or_else(|| GatError::SortNotFound(image.clone()))?;
                let mut component = BTreeMap::new();
                for value in carrier {
                    let ModelValue::Map(entries) = value else {
                        panic!("a family is a map");
                    };
                    let at = entries
                        .get(&format!("{}|x", sort.name))
                        .ok_or_else(|| GatError::ModelError("no identity entry".into()))?;
                    component.insert(render(value), render(at).trim_matches('"').to_owned());
                }
                counit.insert(sort.name.to_string(), component);
            }
            let delta_pi = r::reduct(&dom_sig, &sort_map(f), &op_map(f, domain), &pi_ref)
                .ok_or_else(|| GatError::ModelError("reference reduct failed".into()))?;
            for n in &ns {
                let delta_n = r::reduct(&dom_sig, &sort_map(f), &op_map(f, domain), n)
                    .ok_or_else(|| GatError::ModelError("reference reduct failed".into()))?;
                let left = r::homs(&dom_sig, &delta_n, &m_ref);
                let right = r::homs(&cod_sig, n, &pi_ref);
                assert_eq!(left.len(), right.len(), "Hom(ΔN, M) and Hom(N, ΠM) differ");
                let transposes: BTreeSet<r::Hom> = right
                    .iter()
                    .filter_map(|k| {
                        let dk = r::reduct_hom(&dom_sig, &sort_map(f), k)?;
                        r::compose(&dom_sig.sorts, &dk, &counit)
                    })
                    .collect();
                assert_eq!(
                    transposes.len(),
                    right.len(),
                    "the transpose is not injective"
                );
                assert!(r::is_model(&dom_sig, &[], &delta_pi));
                checked += 1;
            }
        }
    }
    Ok(checked)
}

fn morphism(
    dom: &str,
    cod: &str,
    sorts: &[(&str, &str)],
    ops: &[(&str, OpAssignment)],
) -> TheoryMorphism {
    TheoryMorphism::new(
        "F",
        dom,
        cod,
        sorts
            .iter()
            .map(|(a, b)| (Arc::from(*a), Arc::from(*b)))
            .collect(),
        ops.iter()
            .map(|(a, b)| (Arc::from(*a), b.clone()))
            .collect::<std::collections::HashMap<_, _>>(),
    )
}

fn semilattice() -> Theory {
    Theory::new(
        "Semilattice",
        vec![Sort::simple("L")],
        vec![binary("join", "L"), Operation::nullary("bottom", "L")],
        vec![
            Equation::new(
                "assoc",
                app(
                    "join",
                    vec![app("join", vec![var("x"), var("y")]), var("z")],
                ),
                app(
                    "join",
                    vec![var("x"), app("join", vec![var("y"), var("z")])],
                ),
            ),
            Equation::new(
                "comm",
                app("join", vec![var("x"), var("y")]),
                app("join", vec![var("y"), var("x")]),
            ),
            Equation::new("idem", app("join", vec![var("x"), var("x")]), var("x")),
            Equation::new(
                "unit",
                app("join", vec![app("bottom", vec![]), var("x")]),
                var("x"),
            ),
        ],
    )
}

#[test]
fn sigma_from_sets_to_semilattices_is_left_adjoint() -> Result<(), GatError> {
    let set = Theory::new("Set", vec![Sort::simple("S")], vec![], vec![]);
    let f = morphism("Set", "Semilattice", &[("S", "L")], &[]);
    let checked = check_sigma(&f, &set, &semilattice(), 2)?;
    // Three sets M (0, 1, 2 elements) against the semilattices on at most
    // two elements: the empty carrier has no bottom, one on one element,
    // and two (the two orders) on two elements.
    assert_eq!(checked, 3 * 3);
    Ok(())
}

#[test]
fn sigma_along_a_derived_term_is_left_adjoint() -> Result<(), GatError> {
    // The domain's unary op d is sent to join(x, x) composed with a
    // second unary op of the codomain.
    let dom = Theory::new(
        "D",
        vec![Sort::simple("S")],
        vec![Operation::unary("d", "x", "S", "S")],
        vec![],
    );
    let cod = Theory::new(
        "C",
        vec![Sort::simple("T")],
        vec![Operation::unary("g", "x", "T", "T")],
        vec![Equation::new(
            "inv",
            app("g", vec![app("g", vec![var("x")])]),
            var("x"),
        )],
    );
    let f = morphism(
        "D",
        "C",
        &[("S", "T")],
        &[(
            "d",
            OpAssignment::Term(app("g", vec![app("g", vec![app("g", vec![var("x")])])])),
        )],
    );
    let checked = check_sigma(&f, &dom, &cod, 2)?;
    assert!(checked > 0);
    Ok(())
}

fn arrow() -> Theory {
    Theory::new(
        "Arrow",
        vec![Sort::simple("U"), Sort::simple("V")],
        vec![Operation::unary("h", "x", "U", "V")],
        vec![],
    )
}

#[test]
fn pi_along_either_inclusion_of_a_set_is_right_adjoint() -> Result<(), GatError> {
    let set = Theory::new("Set", vec![Sort::simple("S")], vec![], vec![]);
    for target in ["U", "V"] {
        let f = morphism("Set", "Arrow", &[("S", target)], &[]);
        let checked = check_pi(&f, &set, &arrow(), 2)?;
        // Three sets M against the arrows between sets of at most two
        // elements: 1 + 1 + 1 + 1 + 2 + 4 + 1 + 4 + ... counted below.
        let arrows: usize = (0..=2usize)
            .flat_map(|u| (0..=2usize).map(move |v| v.pow(u32::try_from(u).unwrap_or(0))))
            .sum();
        assert_eq!(checked, 3 * arrows);
    }
    Ok(())
}

#[test]
fn pi_along_a_path_equation_is_right_adjoint() -> Result<(), GatError> {
    // An idempotent endomap, sent to a codomain involution squared.
    let dom = Theory::new(
        "Idem",
        vec![Sort::simple("S")],
        vec![Operation::unary("e", "x", "S", "S")],
        vec![Equation::new(
            "idem",
            app("e", vec![app("e", vec![var("x")])]),
            app("e", vec![var("x")]),
        )],
    );
    let cod = Theory::new(
        "Inv",
        vec![Sort::simple("T")],
        vec![Operation::unary("g", "x", "T", "T")],
        vec![Equation::new(
            "inv",
            app("g", vec![app("g", vec![var("x")])]),
            var("x"),
        )],
    );
    let f = morphism(
        "Idem",
        "Inv",
        &[("S", "T")],
        &[(
            "e",
            OpAssignment::Term(app("g", vec![app("g", vec![var("x")])])),
        )],
    );
    let checked = check_pi(&f, &dom, &cod, 2)?;
    assert!(checked > 0);
    Ok(())
}

// ─── randomized differentials ──────────────────────────────────────

/// A xorshift generator: every run draws the same cases.
struct Rng(u64);

impl Rng {
    const fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            usize::try_from(self.next() % n as u64).unwrap_or(0)
        }
    }
}

/// A term of sort `sort` over `ops` and the variables `vars` (name,
/// sort), at most `depth` applications deep.
fn random_term(
    rng: &mut Rng,
    ops: &[Operation],
    sort: &str,
    vars: &[(String, String)],
    depth: usize,
) -> Option<Term> {
    let var_choices: Vec<&(String, String)> = vars.iter().filter(|(_, s)| s == sort).collect();
    let op_choices: Vec<&Operation> = ops
        .iter()
        .filter(|o| o.output.head().as_ref() == sort)
        .collect();
    for _ in 0..8 {
        let use_var =
            !var_choices.is_empty() && (depth == 0 || op_choices.is_empty() || rng.below(3) == 0);
        if use_var {
            let (name, _) = var_choices[rng.below(var_choices.len())];
            return Some(var(name));
        }
        if depth == 0 {
            let constants: Vec<&&Operation> =
                op_choices.iter().filter(|o| o.inputs.is_empty()).collect();
            if constants.is_empty() {
                return None;
            }
            return Some(app(&constants[rng.below(constants.len())].name, vec![]));
        }
        if op_choices.is_empty() {
            return None;
        }
        let op = op_choices[rng.below(op_choices.len())];
        let args: Option<Vec<Term>> = op
            .inputs
            .iter()
            .map(|(_, s, _)| random_term(rng, ops, s.head(), vars, depth - 1))
            .collect();
        if let Some(args) = args {
            return Some(app(&op.name, args));
        }
    }
    None
}

/// `n` operations named `{prefix}{i}` over `sorts`, unary or of arity 0
/// to 2.
fn random_ops(
    rng: &mut Rng,
    prefix: &str,
    sorts: &[String],
    n: usize,
    unary: bool,
) -> Vec<Operation> {
    (0..n)
        .map(|i| {
            let arity = if unary { 1 } else { rng.below(3) };
            let inputs = (0..arity)
                .map(|j| {
                    let sort = sorts[rng.below(sorts.len())].as_str();
                    (Arc::from(format!("p{j}")), SortExpr::from(sort))
                })
                .collect();
            let output = sorts[rng.below(sorts.len())].as_str();
            Operation::new(format!("{prefix}{i}"), inputs, output)
        })
        .collect()
}

/// Up to `n` equations over `ops`: between two terms in the variables `x`
/// and `y`, or, for `paths`, between two paths from one variable.
fn random_eqs(
    rng: &mut Rng,
    sorts: &[String],
    ops: &[Operation],
    n: usize,
    paths: bool,
) -> Vec<Equation> {
    let mut out = Vec::new();
    for _ in 0..40 {
        if out.len() == n {
            break;
        }
        let mut vars = vec![("x".to_owned(), sorts[rng.below(sorts.len())].clone())];
        if !paths {
            vars.push(("y".to_owned(), sorts[rng.below(sorts.len())].clone()));
        }
        let target = sorts[rng.below(sorts.len())].clone();
        let (Some(lhs), Some(rhs)) = (
            random_term(rng, ops, &target, &vars, 2),
            random_term(rng, ops, &target, &vars, 2),
        ) else {
            continue;
        };
        if lhs == rhs
            || (paths && (lhs.free_vars().len() != 1 || lhs.free_vars() != rhs.free_vars()))
        {
            continue;
        }
        out.push(Equation::new(format!("e{}", out.len()), lhs, rhs));
    }
    out
}

/// A domain, a codomain with one to three sorts, and a theory morphism
/// between them, all drawn from `rng`; `None` when a theory does not
/// typecheck or the drawn maps are not a theory morphism.
fn random_case(rng: &mut Rng, unary: bool) -> Option<(Theory, Theory, TheoryMorphism)> {
    let dsorts: Vec<String> = (0..=rng.below(2)).map(|i| format!("S{i}")).collect();
    let csorts: Vec<String> = (0..=rng.below(if unary { 3 } else { 2 }))
        .map(|i| format!("T{i}"))
        .collect();
    let nd = rng.below(3);
    let dops = random_ops(rng, "d", &dsorts, nd, unary);
    let nc = 1 + rng.below(if csorts.len() > 1 { 2 } else { 3 });
    let cops = random_ops(rng, "c", &csorts, nc, unary);
    let nde = rng.below(2);
    let deqs = random_eqs(rng, &dsorts, &dops, nde, unary);
    let nce = rng.below(3);
    let ceqs = random_eqs(rng, &csorts, &cops, nce, unary);
    let simple = |names: &[String]| names.iter().map(|s| Sort::simple(s.as_str())).collect();
    let domain = Theory::new("D", simple(&dsorts), dops.clone(), deqs);
    let codomain = Theory::new("C", simple(&csorts), cops.clone(), ceqs);
    panproto_gat::typecheck_theory(&domain).ok()?;
    panproto_gat::typecheck_theory(&codomain).ok()?;
    let sorts: BTreeMap<String, String> = dsorts
        .iter()
        .map(|s| (s.clone(), csorts[rng.below(csorts.len())].clone()))
        .collect();
    let mut ops = std::collections::HashMap::new();
    for d in &dops {
        let inputs: Vec<&String> = d
            .inputs
            .iter()
            .map(|(_, s, _)| &sorts[s.head().as_ref()])
            .collect();
        let output = &sorts[d.output.head().as_ref()];
        let renames: Vec<&Operation> = cops
            .iter()
            .filter(|c| {
                c.output.head().as_ref() == output.as_str()
                    && c.inputs.len() == inputs.len()
                    && c.inputs
                        .iter()
                        .zip(&inputs)
                        .all(|((_, s, _), i)| s.head().as_ref() == i.as_str())
            })
            .collect();
        let image = if !renames.is_empty() && rng.below(2) == 0 {
            OpAssignment::op(renames[rng.below(renames.len())].name.as_ref())
        } else {
            let vars: Vec<(String, String)> = d
                .inputs
                .iter()
                .zip(&inputs)
                .map(|((n, _, _), s)| (n.to_string(), (*s).clone()))
                .collect();
            OpAssignment::Term(random_term(rng, &cops, output, &vars, 2)?)
        };
        ops.insert(Arc::clone(&d.name), image);
    }
    let morphism = TheoryMorphism::new(
        "F",
        "D",
        "C",
        sorts
            .iter()
            .map(|(a, b)| (Arc::from(a.as_str()), Arc::from(b.as_str())))
            .collect(),
        ops,
    );
    panproto_gat::check_morphism(&morphism, &domain, &codomain).ok()?;
    Some((domain, codomain, morphism))
}

/// What a run of random cases did.
#[derive(Debug, Default, PartialEq, Eq)]
struct Tally {
    /// Cases whose theories did not typecheck or whose maps were not a
    /// theory morphism.
    drawn_apart: usize,
    /// Cases a construction refused within the small budget (an infinite
    /// or large free model).
    over_budget: usize,
    /// Cases whose universal property was checked.
    checked: usize,
    /// Of those, the cases whose codomain has more than one sort.
    multi_sorted: usize,
    /// Pairs `(M, N)` compared across the checked cases.
    pairs: usize,
}

/// Check the universal property of `Σ` (or `Π`, for `unary`) on every
/// case drawn from the seeds.
fn random_differential(unary: bool, seeds: std::ops::Range<u64>) -> Result<Tally, GatError> {
    let budget = ModelBudget {
        max_elements: 8,
        max_assignments: 5_000,
    };
    let mut tally = Tally::default();
    for seed in seeds {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let Some((domain, codomain, f)) = random_case(&mut rng, unary) else {
            tally.drawn_apart += 1;
            continue;
        };
        let mut over_budget = false;
        for sizes in size_assignments(&domain, 2) {
            for m in all_models(&domain, &sizes) {
                let m = production_model(&m, &domain);
                let outcome = if unary {
                    pi_model(&f, &domain, &codomain, &m, &budget).map(|_| ())
                } else {
                    sigma_model(&f, &domain, &codomain, &m, &budget).map(|_| ())
                };
                match outcome {
                    Ok(()) => {}
                    Err(GatError::ModelBudgetExhausted { .. }) => over_budget = true,
                    Err(e) => return Err(e),
                }
            }
        }
        if over_budget {
            tally.over_budget += 1;
            continue;
        }
        tally.checked += 1;
        tally.multi_sorted += usize::from(codomain.sorts.len() > 1);
        tally.pairs += if unary {
            check_pi(&f, &domain, &codomain, 2)?
        } else {
            check_sigma(&f, &domain, &codomain, 2)?
        };
    }
    Ok(tally)
}

/// `Σ` along random theory morphisms between random theories of arity at
/// most two, codomains of one or two sorts. The tally is pinned, so a
/// change in what is drawn, refused or checked is seen.
#[test]
fn sigma_along_random_morphisms_is_left_adjoint() -> Result<(), GatError> {
    let tally = random_differential(false, 1..201)?;
    assert_eq!(
        tally,
        Tally {
            drawn_apart: 152,
            over_budget: 27,
            checked: 21,
            multi_sorted: 15,
            pairs: 14_815,
        }
    );
    Ok(())
}

/// `Π` along random theory morphisms between random unary theories,
/// codomains of one to three sorts, the tally pinned.
#[test]
fn pi_along_random_morphisms_is_right_adjoint() -> Result<(), GatError> {
    let tally = random_differential(true, 1..601)?;
    assert_eq!(
        tally,
        Tally {
            drawn_apart: 90,
            over_budget: 247,
            checked: 263,
            multi_sorted: 228,
            pairs: 57_185,
        }
    );
    Ok(())
}
