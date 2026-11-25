//! A lens of one or more stages, for a caller that holds a lens as one value.
//!
//! The steps of a chain of lenses need not have one migration as their
//! composite. A [`StagedLens`] runs them in order, and runs them back in the
//! opposite order against a complement with one part per stage. It is a lens
//! where its stages are: the get of each stage lies in the source of the next,
//! and the put of each stage in the target of the one before.

use std::sync::Arc;

use panproto_inst::ViewPosition;
use panproto_inst::WInstance;
use panproto_schema::Schema;

use crate::{Complement, LawViolation, Lens, LensError};

/// A lens of one or more stages, each stage's target schema the source schema
/// of the next.
#[derive(Debug, Clone)]
pub struct StagedLens {
    first: Arc<Lens>,
    rest: Vec<Arc<Lens>>,
}

impl From<Lens> for StagedLens {
    fn from(lens: Lens) -> Self {
        Self {
            first: Arc::new(lens),
            rest: Vec::new(),
        }
    }
}

impl StagedLens {
    /// The lens of `first` and then `rest`.
    ///
    /// # Errors
    ///
    /// [`LensError::CompositionMismatch`] where the target schema of a stage is
    /// not the source schema of the next.
    pub fn new(first: Lens, rest: Vec<Lens>) -> Result<Self, LensError> {
        rest.into_iter()
            .try_fold(Self::from(first), |lens, stage| lens.then(&stage.into()))
    }

    /// This lens and then `other`.
    ///
    /// # Errors
    ///
    /// [`LensError::CompositionMismatch`] where the target schema of this lens
    /// is not the source schema of `other`.
    pub fn then(&self, other: &Self) -> Result<Self, LensError> {
        crate::compose(self.last(), other.first())?;
        let rest = self.rest.iter().chain(other.stages()).cloned().collect();
        Ok(Self {
            first: Arc::clone(&self.first),
            rest,
        })
    }

    /// The composite of this lens and `other`: one stage where both have one and
    /// one migration composes them, and otherwise the stages of both.
    ///
    /// # Errors
    ///
    /// Those of [`Self::then`], and of [`compose`](crate::compose()).
    pub fn compose(&self, other: &Self) -> Result<Self, LensError> {
        if let (Some(first), Some(second)) = (self.single(), other.single()) {
            match crate::compose(first, second)?.into_single() {
                Ok(composed) => return Ok(composed.into()),
                Err(LensError::NotSingleStage { .. }) => {}
                Err(error) => return Err(error),
            }
        }
        self.then(other)
    }

    /// The stages, in the order `get` runs them.
    pub fn stages(&self) -> impl DoubleEndedIterator<Item = &Arc<Lens>> {
        std::iter::once(&self.first).chain(&self.rest)
    }

    /// The lens of the one stage, where there is one.
    #[must_use]
    pub fn single(&self) -> Option<&Lens> {
        self.rest.is_empty().then(|| self.first())
    }

    /// How many stages there are.
    #[must_use]
    pub const fn stage_count(&self) -> usize {
        1 + self.rest.len()
    }

    /// The first stage.
    #[must_use]
    pub fn first(&self) -> &Lens {
        &self.first
    }

    /// The last stage.
    #[must_use]
    pub fn last(&self) -> &Lens {
        self.rest.last().unwrap_or(&self.first)
    }

    /// The schema of the sources.
    #[must_use]
    pub fn src_schema(&self) -> &Schema {
        &self.first.src_schema
    }

    /// The schema of the views.
    #[must_use]
    pub fn tgt_schema(&self) -> &Schema {
        &self.last().tgt_schema
    }

    /// The view of `source`, and the complement, one part per stage.
    ///
    /// # Errors
    ///
    /// The error of the first stage that refuses the view it takes.
    pub fn get(&self, source: &WInstance) -> Result<(WInstance, Vec<Complement>), LensError> {
        let (mut view, complement) = crate::get(&self.first, source)?;
        let mut complements = vec![complement];
        for stage in &self.rest {
            let (next, complement) = crate::get(stage, &view)?;
            complements.push(complement);
            view = next;
        }
        Ok((view, complements))
    }

    /// The source that `view` and `complement` determine.
    ///
    /// # Errors
    ///
    /// [`LensError::PathComplementMismatch`] for a complement of another number
    /// of parts, and the error of the first stage, from the last, that refuses
    /// the view it takes.
    pub fn put(&self, view: &WInstance, complement: &[Complement]) -> Result<WInstance, LensError> {
        self.check_parts(complement)?;
        let mut source = view.clone();
        for (stage, part) in self.stages().rev().zip(complement.iter().rev()) {
            source = crate::put(stage, &source, part)?;
        }
        Ok(source)
    }

    /// The source of which `view` is the view, where every stage is an
    /// isomorphism.
    ///
    /// # Errors
    ///
    /// [`LensError::NotAnIsomorphism`] where a stage is none, and the errors of
    /// the stages' puts.
    pub fn put_without_complement(&self, view: &WInstance) -> Result<WInstance, LensError> {
        let mut source = view.clone();
        for stage in self.stages().rev() {
            source = crate::put_without_complement(stage, &source)?;
        }
        Ok(source)
    }

    /// Why the lens is not known to be an isomorphism: the first obstruction of
    /// a stage.
    #[must_use]
    pub fn obstruction_to_isomorphism(&self) -> Option<String> {
        self.stages()
            .find_map(|stage| stage.obstruction_to_isomorphism())
    }

    /// `view` with each node given the id `get` gave the node at its position,
    /// and each computed field that a reader returned as a child moved back
    /// among its node's fields: the view a serialized reader returns, made the
    /// view [`Self::put`] reads.
    ///
    /// # Errors
    ///
    /// [`LensError::PathComplementMismatch`] for a complement of another number
    /// of parts, and the errors of
    /// [`align_view_to_complement`](crate::align_view_to_complement).
    pub fn align_view(
        &self,
        view: &WInstance,
        complement: &[Complement],
    ) -> Result<WInstance, LensError> {
        let part = self.check_parts(complement)?;
        let aligned = crate::align_view_to_complement(self.last(), view, part)?;
        Ok(crate::fold_computed_children_into_fields(
            self.last(),
            &aligned,
            part,
        ))
    }

    /// Run `check` on each stage and the view it takes.
    ///
    /// # Errors
    ///
    /// The violation of the first stage that violates the law, or the refusal
    /// of a stage to take the view of the one before.
    pub fn check_stages(
        &self,
        source: &WInstance,
        check: impl Fn(&Lens, &WInstance) -> Result<(), LawViolation>,
    ) -> Result<(), LawViolation> {
        let mut view = source.clone();
        for stage in self.stages() {
            check(stage, &view)?;
            view = crate::get(stage, &view).map_err(LawViolation::Error)?.0;
        }
        Ok(())
    }

    /// The part of `complement` of the last stage, where there is one part per
    /// stage.
    const fn check_parts<'c>(
        &self,
        complement: &'c [Complement],
    ) -> Result<&'c Complement, LensError> {
        match complement.last() {
            Some(last) if complement.len() == self.stage_count() => Ok(last),
            _ => Err(LensError::PathComplementMismatch {
                expected: self.stage_count(),
                found: complement.len(),
            }),
        }
    }
}

/// The vertex that the view `get` returned with `complement` is rooted at, as
/// the part of the last stage records it.
#[must_use]
pub fn recorded_view_root(complement: &[Complement]) -> Option<&panproto_gat::Name> {
    complement
        .last()?
        .view_positions
        .values()
        .find_map(|position| match position {
            ViewPosition::Root { anchor } => Some(anchor),
            ViewPosition::Child { .. } => None,
        })
}
