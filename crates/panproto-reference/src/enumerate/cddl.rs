//! A complete finite scope for the CDDL page.
//!
//! A document of the scope is five parts written one after another: the
//! rule `a` ([`TYPES`]), the rule `b` ([`MAPS`]), the rule `c` and its
//! extensions ([`GROUPS`]), the generic and socket rules ([`GENERICS`]),
//! and a trailing line ([`TRAILERS`]). Each part lists forms the page
//! reads and forms that break one of its rules, so the scope holds every
//! class of refusal the page states before a later part's refusal. The
//! forms a part reads come first in its list, and [`READ`] counts them.

/// The forms of the rule `a`: types, ranges, controls, tags, literals and
/// a choice from a group, then a number with a leading zero, an unknown
/// control operator and a tag with no number.
pub const TYPES: [&str; 9] = [
    "a = uint\n",
    "a = 1..10 / -1.5...0x1p3\n",
    "a = tstr .size (1..3)\n",
    "a = #6.32(tstr) / #7.25 / #\n",
    "a = h'0a 0b' / b64'AQ==' / \"x\\u00e9\" / -2.5e3\n",
    "a = &(red: 1, blue: 2)\n",
    "a = 01\n",
    "a = tstr .foo 3\n",
    "a = #6.(tstr)\n",
];

/// The forms of the rule `b`: maps, arrays, a cut and an unwrap, then an
/// undefined name and a cut before a colon.
pub const MAPS: [&str; 7] = [
    "b = {name: tstr, ? age: uint}\n",
    "b = {* tstr => any}\n",
    "b = [+ uint // tstr]\n",
    "b = {\"k\" ^ => int, 1: a}\n",
    "b = ~c\n",
    "b = {x: zz}\n",
    "b = {a ^: int}\n",
];

/// The forms of the rule `c`: a group, a group extended by `//=`, a bare
/// entry and a repeated identical definition, then a `/=` on a group and
/// a redefinition.
pub const GROUPS: [&str; 6] = [
    "c = (x: int, y: int)\n",
    "c = (x: int)\nc //= (y: int)\n",
    "c = x: int\n",
    "c = (x: int)\nc = (x: int)\n",
    "c = (x: int)\nc /= int\n",
    "c = int\nc = uint\n",
];

/// The generic and socket rules: none, a generic rule and its use, and
/// sockets, one of them extended, then a use with the wrong number of arguments.
pub const GENERICS: [&str; 4] = [
    "",
    "pair<k, v> = [k, v]\nd = pair<int, tstr>\n",
    "d = {$$ext} / $sock\n$$ext //= (y: int, z: tstr)\n",
    "pair<k> = [k]\nd = pair<int, tstr>\n",
];

/// The trailing line: none, a comment, a rule with a trailing comment,
/// then a tab.
pub const TRAILERS: [&str; 4] = ["", "; a comment\n", "e = text ; trailing\n", "e = int\t\n"];

/// How many forms of each part, in the order of the parts, are read.
pub const READ: [usize; 5] = [6, 5, 4, 3, 3];

/// Every document of the scope, in the lexicographic order of its parts.
#[must_use]
pub fn documents() -> Vec<String> {
    let mut out = Vec::new();
    for a in TYPES {
        for b in MAPS {
            for c in GROUPS {
                for d in GENERICS {
                    for e in TRAILERS {
                        out.push(format!("{a}{b}{c}{d}{e}"));
                    }
                }
            }
        }
    }
    out
}

/// The number of documents of the scope, the product of the sizes of the
/// parts.
#[must_use]
pub const fn document_count() -> usize {
    TYPES.len() * MAPS.len() * GROUPS.len() * GENERICS.len() * TRAILERS.len()
}

/// The number of documents of the scope the page reads: a document reads
/// exactly when each of its parts is a form that reads, since no form
/// that reads names a rule another part may leave out.
#[must_use]
pub const fn accepted_count() -> usize {
    READ[0] * READ[1] * READ[2] * READ[3] * READ[4]
}
