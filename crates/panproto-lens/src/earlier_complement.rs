//! What a complement taken without records of shadowed children determines
//! about the fields its release wrote over them.
//!
//! The release that took such a complement ran a node's program on the
//! node's fields: a computation writes a field, a default writes one where
//! the key is not yet a field, a rename moves a field (a key that is only a
//! child is not moved), a drop and a keep remove fields, and a rewrite
//! rewrites the field of its key where there is one and the child's value
//! otherwise. A field shadows the child of its name in the view. The
//! complement records the node's fields before the program ran, and records
//! them exactly where the program wrote a field at the node.
//!
//! Running that program forward from the recorded fields over every way its
//! guards may go tells which keys may end as a field not computed from the
//! child of their name alone, over which put cannot give the child back. A
//! way the guards go is left out when the values it determines decide one of
//! its guards the other way, or give a field another value than the view
//! shows: a child that ends unshadowed and that no rewrite touches holds the
//! value the view shows, a child whose field ends computed from it through
//! computations that each declare an inverse holds the value those inverses
//! carry the view's back to, last first, and a field computed from known
//! values holds the computed value.

use std::collections::{BTreeMap, BTreeSet};

use panproto_expr::{Env, EvalConfig, Expr, Literal};
use panproto_inst::FieldTransform;

/// The most ways the guards of a program are followed; past it the program
/// is not analysed and every key it may write counts as written over.
const MOST_WAYS: usize = 64;

/// What a field at the node is computed from.
#[derive(Clone)]
enum Field {
    /// The child of `from` alone, through the inverses listed where every
    /// computation on the way declares one.
    From {
        from: String,
        inverses: Option<Vec<Expr>>,
    },
    /// Anything else: a default, a computation reading several keys or
    /// none, or a field of the node before the program ran.
    Elsewhere,
}

/// One way the guards go: the fields it ends with, and the branch taken at
/// each guard in order, `None` where no branch is.
#[derive(Clone)]
struct Way {
    fields: BTreeMap<String, Field>,
    taken: Vec<Option<usize>>,
}

/// The keys of the children shown in `shown` that `program`, run from the
/// fields `original`, may end with as a field not computed from that child
/// alone. `None` where the program holds an operation this does not follow
/// or its guards go more than [`MOST_WAYS`] ways.
pub fn written_over_from_elsewhere(
    program: &[FieldTransform],
    original: &BTreeSet<String>,
    shown: &BTreeMap<String, Literal>,
) -> Option<BTreeSet<String>> {
    let start = Way {
        fields: original
            .iter()
            .map(|key| (key.clone(), Field::Elsewhere))
            .collect(),
        taken: Vec::new(),
    };
    let ways = follow(program, vec![start])?;
    let mut rewritten = BTreeSet::new();
    rewrites(program, &mut rewritten);
    let mut over = BTreeSet::new();
    for way in ways {
        let known = source_values(&way, shown, &rewritten);
        if consistent(program, original, &way.taken, &known, shown) {
            over.extend(
                way.fields
                    .iter()
                    .filter(
                        |(key, field)| !matches!(field, Field::From { from, .. } if from == *key),
                    )
                    .map(|(key, _)| key.clone()),
            );
        }
    }
    Some(
        over.into_iter()
            .filter(|key| shown.contains_key(key))
            .collect(),
    )
}

/// Every way `program` may go from each of `ways`.
fn follow(program: &[FieldTransform], mut ways: Vec<Way>) -> Option<Vec<Way>> {
    for transform in program {
        let mut next = Vec::new();
        for way in ways {
            next.extend(step(transform, way)?);
            if next.len() > MOST_WAYS {
                return None;
            }
        }
        ways = next;
    }
    Some(ways)
}

/// The ways one operation may go from `way`.
fn step(transform: &FieldTransform, mut way: Way) -> Option<Vec<Way>> {
    match transform {
        FieldTransform::ComputeField {
            target_key,
            expr,
            inverse,
            ..
        } => {
            compute(&mut way.fields, target_key, expr, inverse.as_ref());
            Some(vec![way])
        }
        FieldTransform::ApplyExpr {
            key, expr, inverse, ..
        } => {
            if way.fields.contains_key(key) {
                compute(&mut way.fields, key, expr, inverse.as_ref());
            }
            Some(vec![way])
        }
        FieldTransform::AddField { key, .. } => {
            way.fields.entry(key.clone()).or_insert(Field::Elsewhere);
            Some(vec![way])
        }
        FieldTransform::RenameField { old_key, new_key } => {
            if let Some(field) = way.fields.remove(old_key) {
                way.fields.insert(new_key.clone(), field);
            }
            Some(vec![way])
        }
        FieldTransform::DropField { key } => {
            way.fields.remove(key);
            Some(vec![way])
        }
        FieldTransform::KeepFields { keys } => {
            way.fields.retain(|key, _| keys.contains(key));
            Some(vec![way])
        }
        FieldTransform::PathTransform { path, inner } if path.is_empty() => step(inner, way),
        FieldTransform::Case { branches } => {
            let mut ways = Vec::new();
            for (index, branch) in branches.iter().enumerate() {
                let mut taken = way.clone();
                taken.taken.push(Some(index));
                ways.extend(follow(&branch.transforms, vec![taken])?);
            }
            way.taken.push(None);
            ways.push(way);
            Some(ways)
        }
        FieldTransform::PathTransform { .. } | FieldTransform::MapReferences { .. } => None,
    }
}

/// Write the field `key` computed by `expr`, with `inverse` where declared.
fn compute(fields: &mut BTreeMap<String, Field>, key: &str, expr: &Expr, inverse: Option<&Expr>) {
    let reads = panproto_expr::free_vars(expr);
    let mut names = reads.iter().map(|name| &**name);
    let field = match (names.next(), names.next()) {
        (Some(only), None) if only == key => match fields.get(key) {
            Some(Field::Elsewhere) => Field::Elsewhere,
            Some(Field::From { from, inverses }) => Field::From {
                from: from.clone(),
                inverses: inverses.as_ref().zip(inverse).map(|(inverses, inverse)| {
                    let mut inverses = inverses.clone();
                    inverses.push(inverse.clone());
                    inverses
                }),
            },
            None => Field::From {
                from: key.to_owned(),
                inverses: inverse.map(|inverse| vec![inverse.clone()]),
            },
        },
        (Some(only), None) if !fields.contains_key(only) => Field::From {
            from: only.to_owned(),
            inverses: None,
        },
        _ => Field::Elsewhere,
    };
    fields.insert(key.to_owned(), field);
}

/// The keys `program`'s rewrites name, in any branch.
fn rewrites(program: &[FieldTransform], keys: &mut BTreeSet<String>) {
    for transform in program {
        match transform {
            FieldTransform::ApplyExpr { key, .. } => {
                keys.insert(key.clone());
            }
            FieldTransform::PathTransform { path, inner } if path.is_empty() => {
                rewrites(std::slice::from_ref(inner), keys);
            }
            FieldTransform::Case { branches } => {
                for branch in branches {
                    rewrites(&branch.transforms, keys);
                }
            }
            _ => {}
        }
    }
}

/// The source values of the shown children that `way` determines.
fn source_values(
    way: &Way,
    shown: &BTreeMap<String, Literal>,
    rewritten: &BTreeSet<String>,
) -> BTreeMap<String, Literal> {
    let mut known = BTreeMap::new();
    for (key, value) in shown {
        if rewritten.contains(key) {
            continue;
        }
        match way.fields.get(key) {
            None => {
                known.insert(key.clone(), value.clone());
            }
            Some(Field::From {
                from,
                inverses: Some(inverses),
            }) if from == key => {
                let mut value = Some(value.clone());
                for inverse in inverses.iter().rev() {
                    value = value.and_then(|value| {
                        evaluate(inverse, &BTreeMap::from([(key.clone(), value)]))
                    });
                }
                if let Some(value) = value {
                    known.insert(key.clone(), value);
                }
            }
            Some(_) => {}
        }
    }
    known
}

/// `expr` over `values`, `None` where it does not evaluate.
fn evaluate(expr: &Expr, values: &BTreeMap<String, Literal>) -> Option<Literal> {
    let env = values.iter().fold(Env::new(), |env, (key, value)| {
        env.extend(key.as_str().into(), value.clone())
    });
    panproto_expr::eval(expr, &env, &EvalConfig::default()).ok()
}

/// Whether `program` taking the branches `taken`, run from the fields
/// `original` over the children's source values `known`, decides each guard
/// as taken and gives each field it computes the value `shown` shows.
fn consistent(
    program: &[FieldTransform],
    original: &BTreeSet<String>,
    taken: &[Option<usize>],
    known: &BTreeMap<String, Literal>,
    shown: &BTreeMap<String, Literal>,
) -> bool {
    let mut replay = Replay {
        fields: original.clone(),
        values: BTreeMap::new(),
        known,
        taken: taken.iter(),
    };
    replay.run(program)
        && replay.values.iter().all(|(key, value)| {
            !replay.fields.contains(key) || shown.get(key).is_none_or(|shown| shown == value)
        })
}

/// A run of a program along chosen branches, with the values it determines.
struct Replay<'a, I> {
    fields: BTreeSet<String>,
    values: BTreeMap<String, Literal>,
    known: &'a BTreeMap<String, Literal>,
    taken: I,
}

impl<'a, I: Iterator<Item = &'a Option<usize>>> Replay<'a, I> {
    /// The values a guard or computation reads: a field's computed value, a
    /// child's source value.
    fn env(&self) -> BTreeMap<String, Literal> {
        let mut values: BTreeMap<String, Literal> = self
            .known
            .iter()
            .filter(|(key, _)| !self.fields.contains(*key))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        values.extend(
            self.values
                .iter()
                .filter(|(key, _)| self.fields.contains(*key))
                .map(|(key, value)| (key.clone(), value.clone())),
        );
        values
    }

    /// Run `program`; false where a guard is decided against its branch.
    fn run(&mut self, program: &[FieldTransform]) -> bool {
        program.iter().all(|transform| self.apply(transform))
    }

    fn write(&mut self, key: &str, value: Option<Literal>) {
        self.fields.insert(key.to_owned());
        match value {
            Some(value) => self.values.insert(key.to_owned(), value),
            None => self.values.remove(key),
        };
    }

    fn apply(&mut self, transform: &FieldTransform) -> bool {
        match transform {
            FieldTransform::ComputeField {
                target_key, expr, ..
            } => {
                let value = evaluate(expr, &self.env());
                self.write(target_key, value);
            }
            FieldTransform::ApplyExpr { key, expr, .. } => {
                if self.fields.contains(key) {
                    let value = evaluate(expr, &self.env());
                    self.write(key, value);
                }
            }
            FieldTransform::AddField { key, value } => {
                if !self.fields.contains(key) {
                    let value = panproto_inst::value_to_expr_literal(value).ok();
                    self.write(key, value);
                }
            }
            FieldTransform::RenameField { old_key, new_key } => {
                if self.fields.remove(old_key) {
                    let value = self.values.remove(old_key);
                    self.write(new_key, value);
                }
            }
            FieldTransform::DropField { key } => {
                self.fields.remove(key);
            }
            FieldTransform::KeepFields { keys } => {
                self.fields.retain(|key| keys.contains(key));
            }
            FieldTransform::PathTransform { inner, .. } => return self.apply(inner),
            FieldTransform::Case { branches } => {
                let Some(taken) = self.taken.next() else {
                    return false;
                };
                let env = self.env();
                let decided = |predicate: &Expr| match evaluate(predicate, &env) {
                    Some(Literal::Bool(holds)) => Some(holds),
                    _ => None,
                };
                for (index, branch) in branches.iter().enumerate() {
                    let holds = decided(&branch.predicate);
                    if Some(index) == *taken {
                        return holds != Some(false) && self.run(&branch.transforms);
                    }
                    if holds == Some(true) {
                        return false;
                    }
                }
            }
            FieldTransform::MapReferences { .. } => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use panproto_inst::CaseBranch;
    use panproto_inst::value::Value;

    /// `text`: a key, an integer, or `key op integer` with `op` one of
    /// `+ - * / >`.
    fn parsed(text: &str) -> Expr {
        let atom = |word: &str| {
            word.parse::<i64>().map_or_else(
                |_| Expr::Var(word.into()),
                |value| Expr::Lit(Literal::Int(value)),
            )
        };
        let words: Vec<&str> = text.split(' ').collect();
        match words.as_slice() {
            [word] => atom(word),
            [left, operator, right] => {
                let operator = match *operator {
                    "+" => panproto_expr::BuiltinOp::Add,
                    "-" => panproto_expr::BuiltinOp::Sub,
                    "*" => panproto_expr::BuiltinOp::Mul,
                    "/" => panproto_expr::BuiltinOp::Div,
                    ">" => panproto_expr::BuiltinOp::Gt,
                    other => panic!("operator {other}"),
                };
                Expr::Builtin(operator, vec![atom(left), atom(right)])
            }
            _ => panic!("expression {text}"),
        }
    }

    fn computed(key: &str, to: &str, from: Option<&str>) -> FieldTransform {
        FieldTransform::ComputeField {
            target_key: key.into(),
            expr: parsed(to),
            inverse: from.map(parsed),
            coercion_class: panproto_gat::CoercionClass::Iso,
        }
    }

    fn renamed(from: &str, to: &str) -> FieldTransform {
        FieldTransform::RenameField {
            old_key: from.into(),
            new_key: to.into(),
        }
    }

    fn added(key: &str, value: i64) -> FieldTransform {
        FieldTransform::AddField {
            key: key.into(),
            value: Value::Int(value),
        }
    }

    fn guarded(predicate: &str, transforms: Vec<FieldTransform>) -> FieldTransform {
        FieldTransform::Case {
            branches: vec![CaseBranch {
                predicate: parsed(predicate),
                transforms,
            }],
        }
    }

    fn shown(values: &[(&str, i64)]) -> BTreeMap<String, Literal> {
        values
            .iter()
            .map(|(key, value)| ((*key).to_owned(), Literal::Int(*value)))
            .collect()
    }

    fn over(program: &[FieldTransform], values: &[(&str, i64)]) -> Vec<String> {
        written_over_from_elsewhere(program, &BTreeSet::new(), &shown(values)).map_or_else(
            || vec!["not followed".to_owned()],
            |over| over.into_iter().collect(),
        )
    }

    #[test]
    fn a_rename_of_a_key_that_is_only_a_child_writes_nothing() {
        assert_eq!(
            over(&[renamed("k", "n")], &[("n", 0)]),
            Vec::<String>::new()
        );
        assert_eq!(
            over(
                &[computed("m", "m + 1", Some("m - 1")), renamed("k", "n")],
                &[("n", 0), ("m", 2)]
            ),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_default_writes_only_over_a_key_not_yet_a_field() {
        assert_eq!(
            over(
                &[computed("n", "n + 1", Some("n - 1")), added("n", 7)],
                &[("n", 1)]
            ),
            Vec::<String>::new()
        );
        assert_eq!(over(&[added("n", 7)], &[("n", 7)]), ["n"]);
    }

    #[test]
    fn a_guard_an_unshadowed_child_decides_is_followed_one_way() {
        let program = [guarded("m > 100", vec![computed("n", "m", None)])];
        assert_eq!(over(&program, &[("n", 3), ("m", 1)]), Vec::<String>::new());
        assert_eq!(over(&program, &[("n", 200), ("m", 200)]), ["n"]);
    }

    #[test]
    fn a_guard_is_decided_by_a_child_carried_back_through_declared_inverses() {
        // Taken, a := 2a would be renamed onto b and a := 3a would show 3a,
        // which carried back is 1, so the guard a > 3 is not taken.
        let program = [
            guarded("a > 3", vec![computed("a", "a * 2", Some("a / 2"))]),
            renamed("a", "b"),
            computed("a", "a * 3", Some("a / 3")),
        ];
        assert_eq!(over(&program, &[("a", 3), ("b", 2)]), Vec::<String>::new());
    }

    #[test]
    fn a_way_whose_computed_field_differs_from_the_view_is_left_out() {
        // Taken, b would show a + 1 = 2, not 3.
        let program = [
            guarded("b > 3", vec![computed("a", "a + 1", Some("a - 1"))]),
            computed("b", "b + 1", Some("b - 1")),
            renamed("a", "b"),
        ];
        assert_eq!(over(&program, &[("a", 1), ("b", 3)]), Vec::<String>::new());
    }

    #[test]
    fn a_field_computed_from_its_own_child_through_a_rename_is_not_written_over_it() {
        let program = [
            computed("a", "b", None),
            renamed("a", "b"),
            computed("b", "b + 1", Some("b - 1")),
        ];
        assert_eq!(over(&program, &[("a", 1), ("b", 3)]), Vec::<String>::new());
    }

    #[test]
    fn a_computation_from_another_key_writes_over_the_child() {
        assert_eq!(
            over(
                &[computed("n", "m + 1", Some("n - 1"))],
                &[("n", 2), ("m", 1)]
            ),
            ["n"]
        );
        assert_eq!(over(&[computed("n", "5", None)], &[("n", 5)]), ["n"]);
    }

    #[test]
    fn past_the_most_ways_a_program_is_not_followed() {
        let program: Vec<FieldTransform> = (0..7)
            .map(|at| guarded(&format!("m > {at}"), vec![computed("n", "m", None)]))
            .collect();
        assert!(
            written_over_from_elsewhere(&program, &BTreeSet::new(), &shown(&[("n", 1)])).is_none()
        );
        assert!(
            written_over_from_elsewhere(&program[..6], &BTreeSet::new(), &shown(&[("n", 1)]))
                .is_some()
        );
    }
}
