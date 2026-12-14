# CDDL

A [CDDL](https://www.rfc-editor.org/rfc/rfc8610) document describes the CBOR or JSON data an application accepts: a set of rules, each naming a type (a choice of values, ranges, maps, arrays, tags and controlled types) or a group (a sequence of entries that a map or an array is built from). Reading a CDDL document into panproto is what lets a migration or a lens be written against it. This page states which documents panproto reads, how a document becomes a schema graph, what the reader refuses, what the writer prints, and the laws the two satisfy.

## Standard and shapes

The reader follows RFC 8610 as [RFC 9682](https://www.rfc-editor.org/rfc/rfc9682) updates it (the collected ABNF of its Section 3, with the updated string, byte string, tag and top-level rules), and reads the control operators of RFC 8610 Section 3.8 and of [RFC 9165](https://www.rfc-editor.org/rfc/rfc9165). The prelude is RFC 8610 Appendix D. The data a CDDL document describes, CBOR or JSON, is a tree: the `cddl` protocol declares a tree syntactic and a tree semantic shape. The schema a document reads as need not be a tree, since a rule may name any rule, itself included. The reader is [`read_cddl`](https://docs.rs/panproto-io/latest/panproto_io/data_schema/cddl/fn.read_cddl.html) in `panproto-io` (feature `tree-sitter`), and the writer [`write_cddl`](https://docs.rs/panproto-io/latest/panproto_io/data_schema/cddl/fn.write_cddl.html). The reader parses with the bundled tree-sitter grammar [zed-cddl](https://github.com/nodeve-com/zed-cddl) (feature `lang-cddl` of `panproto-grammars`), and then checks the parse against the ABNF, since the grammar accepts text the ABNF does not admit and does not parse some text it admits. `panproto-protocols` does not parse CDDL; its `cddl` protocol names this reader.

| Supported | Read as |
|---|---|
| A rule `name = type`, `name = group`, and the generic rules `name<p, q> = ...` | A vertex named by the rule, and an entry of the schema |
| A type choice `a / b`, a group choice `a // b` | A `choice` vertex with a `variant` edge per alternative, or an `alternative` edge per group alternative to a `group` vertex |
| A map `{...}`, an array `[...]`, a parenthesised group `(...)` | A `map`, `array` or `group` vertex with an `entry` edge per entry, named by its position |
| An entry with an occurrence (`?`, `*`, `+`, `n*m`), a bareword, text or value key (`name:`), a type key (`type =>`), a cut (`^ =>`) | An `entry` vertex with `occurrence`, `key` and `cut` constraints, a `key` edge for a type key, and a `value` edge |
| A literal number, text string or byte string (`h''`, `b64''`, `'...'`), as written | A `value` vertex with a `value` constraint |
| A range `a..b`, `a...b` | A `range` vertex with a `range` constraint and `min` and `max` edges |
| The control operators `.size`, `.bits`, `.regexp`, `.cbor`, `.cborseq`, `.within`, `.and`, `.lt`, `.le`, `.gt`, `.ge`, `.eq`, `.ne`, `.default` (RFC 8610), `.plus`, `.cat`, `.det`, `.abnf`, `.abnfb`, `.feature` (RFC 9165) | A `control` vertex with an `operator` constraint and `target` and `controller` edges |
| Tags `#6.n(type)`, `#6(type)`, `#6.<type>(type)`; major types `#n`, `#n.m`, `#7.<type>`, `#` | A `tagged` vertex with an `argument` constraint and `number` and `content` edges, or a `major` vertex with `major` and `argument` constraints and a `number` edge |
| Unwrap `~name`, choice from a group `&name`, `&(group)` | An `unwrap` vertex with a `content` edge, a `choice-from` vertex with a `group` edge |
| A generic use `name<a, b>` | A `generic` vertex with a `generic` edge to the rule and an `argument` edge per argument |
| The extensions `/=` and `//=`, in any order of the rules | The alternatives of the rule, collected in the order of the rules |
| Sockets `$name` and `$$name` that no rule defines | A `choice` or `group` vertex with no alternative (the empty choice RFC 8610 Section 3.9 gives them) |
| The 40 prelude types | A vertex whose kind is the prelude name |
| Comments | Dropped |

| Not supported | Refusal | Reason |
|---|---|---|
| An upper-case `0X`, `0B`, `H'`, `B64'` or hexadecimal exponent `P` | `NotRead(UpperCase)` | The ABNF strings are case-insensitive, and the grammar parses only the lower-case forms |
| A tag number written in hexadecimal or binary (`#6.0x20(tstr)`) | `NotRead(TagNumberBase)` | The grammar parses only decimal tag numbers |
| An empty group choice (`[int // // tstr]`, `(// int)`) | `NotRead(EmptyGroupChoice)` | The grammar parses no empty alternative |
| A control operator outside RFC 8610 and RFC 9165 | `ControlOperator` | An operator registered later, or a document's own, has no meaning the reader can keep |
| A rule that defines a prelude type, among them the prelude itself (RFC 8610 Figures 14 and 15) | `Prelude` | The prelude is part of every document, so a second definition would make two meanings for one name |
| A `/=` or `//=` of a generic rule, a name extended both with `/=` and with `//=`, and a `/=` of a group | `Extension` | None of these has a single reading as a type choice or a group choice |
| Types or groups nested more than 256 deep | `Nesting` | A limit of this reader, which keeps its stack bounded |

## The CDDL graph

The rules are merged before they are read. A rule defined with `=` twice by the same expression is defined once; by different expressions it is refused (`Redefined`). The right-hand sides of a name's `/=` rules, and of its `=` rule when it has one, are the alternatives of one type choice, and those of its `//=` rules, with its `=` rule, the alternatives of one group choice, in the order of the rules. A rule's right-hand side is a group when it is an entry with a key or an occurrence, or a parenthesised group of more than one entry or of one entry with a key or an occurrence; parentheses around one entry with neither are dropped, and the rule is the type the entry holds. The schema's entries are the merged rules in the order their names first appear.

Each merged rule is a vertex whose id is its name, and each part of its right-hand side that is not a name alone is a vertex whose id extends the id of the vertex holding it: `/i` for the `i`th variant of a choice, `//j` for the `j`th alternative of a group choice, `[i]` for the `i`th entry of a group, `/key` and `/value` for an entry's key and value, `/min` and `/max` for a range's bounds, `/target` and `/controller` for a control's operands, `/content`, `/number` and `/group` for the parts of a tag, an unwrap and a choice from a group, `<i>` for a generic argument, and `<p>` after the rule's name for its parameter `p`. A name alone is an edge to the vertex of the rule, parameter or socket it names, so a rule may name any rule, in any order; a prelude name alone is a vertex of the prelude kind. A rule that is a name alone is a `choice` vertex with one `variant` edge. Parentheses around a type are dropped, and a parenthesised group stands only where an entry stands. A rule's parameters are `parameter` vertices with a `parameter` edge, named by the parameter, from the rule. Every literal is kept as written, never normalised: the number `0x10` stays `0x10`, and the text and byte strings keep their quotes and escapes. Literals, keys, occurrences, cuts, range and control operators, majors and tag numbers are kept as constraints, which validation keeps as annotations; validation does not evaluate a CDDL type against data.

## What the reader refuses

Every refusal is a [`CddlError`](https://docs.rs/panproto-io/latest/panproto_io/data_schema/cddl/struct.CddlError.html) carrying the rule at fault (empty outside every rule), the byte offset and a [`CddlErrorKind`](https://docs.rs/panproto-io/latest/panproto_io/data_schema/cddl/enum.CddlErrorKind.html). The reader returns the first fault in this order.

1. Text that is not UTF-8 (`Encoding`). Text the grammar cannot parse is refused as `NotRead` when it holds one of the constructs the grammar does not parse, else as `Syntax`; types nested more than 256 deep are refused as `Nesting`.
2. The lexical rules of the ABNF, in document order: white space is space, LF and CR LF, so a tab, a lone CR and a form feed are refused, and a comment holds only printable characters and ends with a line end (`Lexical(Space)`); a number has no leading zero, a hexadecimal fraction has an exponent, and an occurrence bound is a `uint` (`Lexical(Number)`); a text string holds no control character and only the escapes of RFC 9682, with a high surrogate escape followed by a low one (`Lexical(Text)`); a byte string holds the same escapes and `\'`, and the content of `h''` (pairs of hexadecimal digits) and of `b64''` (one base64 alphabet, padding only at the end), white space and comments left out, is well formed (`Lexical(Bytes)`).
3. The structural rules the grammar does not check, first by offset: a tag has one of the forms `#`, `#d`, `#d.n`, `#6(type)`, `#6.n(type)`, `#6.<type>(type)` and `#7.<type>` (`Lexical(Tag)`); generic parameters and arguments follow the name with no space (`Lexical(Generic)`); a cut stands before `=>`, not before `:` (`Lexical(Cut)`).
4. A document with no rule (`NoRule`).
5. The rules in order: a rule defining a prelude type (`Prelude`), an extension the reader does not read (`Extension`), a second `=` by another expression (`Redefined`).
6. The merged rules in the order their names first appear, each depth first: a name no rule, parameter, prelude type or socket defines (`Undefined`), a generic given another number of arguments than its parameters (`Arity`), an operator outside the two RFCs (`ControlOperator`), and a group where a type is required (`GroupAsType`).

## Canonical output

`write_cddl` writes a `cddl` schema as one line per entry of the schema, in order: the rule's name, its parameters in angle brackets, ` = `, and its right-hand side, then a line feed. A group rule is written in parentheses. Choices are separated by ` / ` and group alternatives by ` // `, entries by `, `; a key is followed by `: ` or by ` => ` (` ^ => ` with a cut), an occurrence by a space; ranges and controls are written with a space around the operator. Parentheses are written only where the ABNF needs them: around a choice that is an operand, a choice argument or a choice key, and around a range or control that is an operand. Every literal is written as it was read. The writer refuses, with a [`CddlWriteError`](https://docs.rs/panproto-io/latest/panproto_io/data_schema/cddl/enum.CddlWriteError.html), a schema whose entries or edges do not have the form a reading gives. The reader claims no format preservation: the canonical text keeps every rule, literal and comment-free construct, but not the layout of the source, its comments, its extension rules (which are merged) or its redundant parentheses.

## Conformance corpus

The corpus under `crates/panproto-io/tests/fixtures/conformance/cddl` holds the 31 CDDL examples of RFC 8610, RFC 9165 and RFC 9682 (Code Components under the Revised BSD License; `UPSTREAM.md` records how each was carved out of the RFC text), and 22 cases written for panproto, each breaking one rule. Every example must read, write its canonical text, read back from it as the same schema, and write the same text again, unless the `MANIFEST` lists the refusal it draws; every written case must draw the refusal the `MANIFEST` lists, at its rule (`conformance_cddl.rs`). Four examples are refused, each for the reason the `MANIFEST` gives: RFC 8610 Figure 3 names `pii`, which Figure 2 defines (`Undefined`); Figures 14 and 15 define the prelude (`Prelude`); and RFC 9165 Figure 6 writes `...` for elided text (`Syntax`). `cddl-limits.txt` declares no limit.

## A document reads as the page defines it {#L-cddl-1}

### Statement

For a document $d$ of the bounded scope, write $R(d)$ for `read(d)`. When $R(d)$ is a reading, `read_cddl` reads $d$ as a schema with exactly the vertices and kinds of $R(d)$, the out-edges of each vertex in the same order with the same kinds, targets and names, the same constraints in the same order with the same values, and the same entries in the same order. When $R(d)$ refuses $d$ with class $k$ at rule $r$, `read_cddl` refuses $d$ with class $k$, and at rule $r$ unless $k$ is `Syntax` or `NotRead`.

### Outside the domain

A refusal's byte offset and its message are not compared; the rule and class are. Where the grammar fails, the reference only decides whether the text holds a construct the grammar does not parse, so the rule is not compared for those two classes. Text that is not UTF-8 is the subject of the reader's fixed tests.

### Definitions used

$R$ tokenizes and parses $d$ by recursive descent from the ABNF, written for the reference with no use of the grammar, then applies the rules of the two sections above in their order. The scope is five parts written one after another: the rule `a` in one of 9 forms (a prelude type, two ranges, a control, three tags, four literals, a choice from a group; then a number with a leading zero, an unknown control operator and a tag with no number), the rule `b` in one of 7 (maps, an array of a group choice, a cut, an unwrap; then an undefined name and a cut before a colon), the rule `c` in one of 6 (a group, a group extended by `//=`, a bare entry, a repeated identical definition; then a `/=` of a group and a redefinition), the generic and socket rules in one of 4 (none, a generic rule and its use, sockets one of which `//=` extends; then a wrong number of arguments), and a trailing line in one of 4 (none, a comment, a rule with a trailing comment; then a tab): $9 \cdot 7 \cdot 6 \cdot 4 \cdot 4 = 6048$ documents.

### Proof

1. Production parses with the grammar and then applies the same lexical and structural checks as $R$, in the same order, to the same tokens: the grammar's tokens are the ABNF's, and where the grammar accepts more the checks refuse it. Where the grammar fails, both look for the same three constructs the grammar does not parse.
2. Both merge the rules the same way and check the rules, then the merged rules depth first, in the same order, so the first condition that fails is the same, at the same rule, with the same class.
3. On a document both accept, both create a vertex for each part of a right-hand side at the same id, an edge for each name alone to the vertex it names, and the constraints in the same order, so the readings agree.
4. The exhaustive differential checks the agreement on all 6048 documents, of which 1080 are accepted: a document reads exactly when each part is one of the forms that reads, and $6 \cdot 5 \cdot 4 \cdot 3 \cdot 3 = 1080$. The property differential adds a rule holding a generated text string, byte string and comment, which exercises the escapes, the byte string content and the comment characters.

### Executable counterpart

- Law ID: `cddl.reading`
- Reference: `panproto_reference::pages::cddl::read`
- Enumerator: `panproto_reference::enumerate::cddl::documents; bound: documents=6048`
- Exhaustive differential test: `cddl_reading_and_canonical_writing_match_the_reference_on_every_bounded_document; command: cargo nextest run -p panproto-io --features tree-sitter --test reference_cddl --no-tests=fail -E 'test(=cddl_reading_and_canonical_writing_match_the_reference_on_every_bounded_document)'`
- Property differential test: `randomized_cddl_documents_read_and_write_as_the_reference; command: cargo nextest run -p panproto-io --features tree-sitter --test reference_cddl --no-tests=fail -E 'test(=randomized_cddl_documents_read_and_write_as_the_reference)'`
- Reference test: `a_document_reads_as_its_rules_vertices_edges_and_constraints; command: cargo nextest run -p panproto-reference --test cddl --no-tests=fail -E 'test(=a_document_reads_as_its_rules_vertices_edges_and_constraints)'`
- Reference test: `every_breaking_form_is_refused_by_its_rule; command: cargo nextest run -p panproto-reference --test cddl --no-tests=fail -E 'test(=every_breaking_form_is_refused_by_its_rule)'`
- Reference test: `lexical_refusals_follow_the_abnf; command: cargo nextest run -p panproto-reference --test cddl --no-tests=fail -E 'test(=lexical_refusals_follow_the_abnf)'`
- Randomized input scope: one form of each of the five parts, followed by a rule `t` holding a text string of up to 8 characters from letters, digits, space, tab, `"`, `\`, `u`, `{`, `}` and `é`, a byte string of up to 8 characters from hexadecimal digits, space, `=`, `;`, line feed, `\` and `'`, and a comment of up to 6 characters from letters, space, tab, DEL and `é`.
- File: `crates/panproto-io/src/data_schema/cddl.rs`
- File: `crates/panproto-reference/src/pages/cddl.rs`

## The writer prints the canonical text, which reads back as the same schema {#L-cddl-2}

### Statement

For a document $d$ of the bounded scope that $R$ accepts, write $C(d)$ for `canonical_text(d)`. `write_cddl` writes the schema `read_cddl` reads from $d$ as exactly $C(d)$, and `read_cddl` reads $C(d)$ as a schema with the same reading.

### Outside the domain

Schemas that no document reads as (an entry that is not a rule vertex, a vertex missing an edge its kind requires) are refused by the writer; the reference, which writes from documents, does not model them.

### Definitions used

$C(d)$ is the merged rules of $d$ in the order their names first appear, each written as the canonical-output section states, with the parentheses of the source dropped and put back only where the ABNF needs them.

### Proof

1. Production writes each rule from its vertex, each part from the vertex or edge [L-cddl-1](#L-cddl-1) makes of it, in the order of the edges, which is source order, and each literal from its constraint, which is the literal as written; it parenthesises where $C$ does.
2. $C(d)$ is a document whose merged rules are those of $d$ with no extension left and no redundant parentheses; the reading of a rule does not depend on either, since merging and the dropping of parentheses are the first steps of the reading. The reading of $C(d)$ is therefore the reading of $d$.
3. The exhaustive differential checks both equalities on all 1080 accepted documents, and the property differential on generated ones.

### Executable counterpart

- Law ID: `cddl.canonical-writing`
- Reference: `panproto_reference::pages::cddl::canonical_text`
- Enumerator: `panproto_reference::enumerate::cddl::documents; bound: documents=6048`
- Exhaustive differential test: `cddl_reading_and_canonical_writing_match_the_reference_on_every_bounded_document; command: cargo nextest run -p panproto-io --features tree-sitter --test reference_cddl --no-tests=fail -E 'test(=cddl_reading_and_canonical_writing_match_the_reference_on_every_bounded_document)'`
- Property differential test: `randomized_cddl_documents_read_and_write_as_the_reference; command: cargo nextest run -p panproto-io --features tree-sitter --test reference_cddl --no-tests=fail -E 'test(=randomized_cddl_documents_read_and_write_as_the_reference)'`
- Reference test: `the_canonical_text_of_every_read_document_reads_as_it; command: cargo nextest run -p panproto-reference --test cddl --no-tests=fail -E 'test(=the_canonical_text_of_every_read_document_reads_as_it)'`
- Reference test: `the_cddl_document_scope_has_its_closed_form_count; command: cargo nextest run -p panproto-reference --test cddl --no-tests=fail -E 'test(=the_cddl_document_scope_has_its_closed_form_count)'`
- File: `crates/panproto-io/src/data_schema/cddl.rs`
- File: `crates/panproto-reference/src/pages/cddl.rs`
- File: `crates/panproto-reference/src/enumerate/cddl.rs`
