# About the proofs

This directory holds the proofs of the laws stated in the [Correctness](https://panproto.dev/book/correctness/index.html) part of the book. You need it to check an argument or to find the test for a law. To use panproto, the Correctness pages are enough.

## What is proved

The proofs concern the functions of the reference model, [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference). They are written by hand and have not been checked by a proof assistant. Production is compared with the model by the tests at the end of each proof. Where an argument depends on a condition that is tested and not proved, the proof states the condition.

A law has one number in both places. The law at `L-values-1` on a Correctness page is proved at `P-values-1` here. Each entry has the same parts: the statement, the inputs outside its domain, the definitions it uses, the proof, and the tests.

## Assumptions

Some proofs depend on properties of the machine or the platform. They refer to these assumptions by letter.

| Name | Assumption | Stated in |
|---|---|---|
| Premise A | Every collection length that an operation needs can be represented, and every allocation succeeds. | [Canonical bytes](./values.md) |
| Assumption W | A pointer has at most 64 bits, and every natural number held in memory has fewer than `usize::MAX / 9` limbs in base $10^9$. | [Decimals](./decimals.md#P-values-10) |
| Premise D | A pointer has 32 or 64 bits, and the digits of every exact number that is converted have fewer than `usize::MAX / 9` limbs, rounded down. | [Coercion](./coercion.md#P-values-3) |
| Premise P | The bit lengths and digit counts used in rounding are below $2^{63}$. | [Floats](./floats.md#P-values-9) |
| Assumption N | Rust's `f64::is_nan` holds exactly for the bit patterns that the model reads as a NaN. | [Floats](./floats.md) |

The proof about [content hashes](./theories.md#P-theories-10) also assumes that BLAKE3 gives different digests to different canonical bytes. An assumption that belongs to one law, such as a caller's function being deterministic, is stated with that law.

## Notation

Code font marks a function or type of the model, and mathematical symbols name what it denotes.

| Notation | Meaning |
|---|---|
| $`\mathrm{get}_\ell`$, $`\mathrm{put}_\ell`$ | the two directions of the lens $\ell$ |
| $p \mathbin{;} q$ | the path $p$ followed by the path $q$ |
| $\Delta_F$, $\Sigma_F$, $\Pi_F$ | the three operations that move data along a schema map $F$ |
| $\Sigma \dashv \Delta$ | $\Sigma$ is left adjoint to $\Delta$ |
| $\cong$ | isomorphic |
| $\bot$ | an absent element, in the proofs about edits |

The symbols $\approx$, $\sim$ and $\equiv$ stand for different relations on different pages, and $\rho$ is an environment in some proofs and a renaming in others. Each proof defines the ones it uses.

## The tests

"Tests" at the end of a proof gives the name of each test and the test binary that holds it. A *differential* test compares production with the model. A *reference* test checks the model alone, and a *production* test checks production alone.

To run one, take the crate and the binary from the entry. For a test listed as `representation_is_canonical_byte_equality_on_every_pair` in `panproto-inst::reference_coercion`, the command is

```sh
cargo nextest run --cargo-profile ci-test -p panproto-inst --test reference_coercion \
  -E 'test(=representation_is_canonical_byte_equality_on_every_pair)'
```

If the entry gives a crate without a binary, the test is in the library, and `--lib` replaces `--test` and its argument. The tests of `panproto-io` that preserve source bytes also need `--features tree-sitter`.

The inputs of an exhaustive test are defined in its source file or in the model's [`enumerate`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference/src/enumerate) module. The table on the Correctness page describes them in words.
