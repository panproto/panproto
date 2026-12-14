# CDDL examples of RFC 8610, RFC 9165 and RFC 9682

Source: the RFC Editor's plain-text editions of
[RFC 8610](https://www.rfc-editor.org/rfc/rfc8610.txt) (June 2019),
[RFC 9165](https://www.rfc-editor.org/rfc/rfc9165.txt) (December 2021) and
[RFC 9682](https://www.rfc-editor.org/rfc/rfc9682.txt) (November 2024).
Their CDDL examples are Code Components under the Revised BSD License
(`LICENSE`). Each file of `upstream/` is one example, named by its RFC and
its figure (or, for the unnumbered examples of RFC 8610 Section 3.5.1, by
its section and subject): the lines of the figure, with the RFC's page
headers and footers dropped, the blank lines a page break left collapsed
to one, the indentation the RFC sets the figure in removed, and nothing
else changed. RFC 8610 Figure 13, RFC 9682 Figure 11 and the other ABNF
figures are grammars, not CDDL, and are not taken; RFC 9165 Figure 4 shows
the value of a control operator and is not a document.

The files under `invalid/` were written for panproto from the RFCs, each
breaking one rule or using one construct the reader does not read;
`MANIFEST` lists the rule and the refusal expected, and lists the upstream
documents the reader refuses with the reason. `conformance_cddl.rs` runs
every case; the cases the reader does not pass are listed with their limit
in `../cddl-limits.txt`.
