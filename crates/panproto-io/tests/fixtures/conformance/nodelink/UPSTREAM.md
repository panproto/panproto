# Node-link JSON conformance set

Not vendored: every case of this directory was written for panproto from
the rules it names, which `MANIFEST` cites for each case (RFC 8259 and the
node-link JSON vocabulary of the book's node-link JSON correctness page).
No standard suite exists for this vocabulary. Each `.expected` file was
computed from its case with Python's `json` module, independently of the
codec, by filling in the defaults of the vocabulary and writing the result
compactly with sorted members. No case is copied from another corpus, and
the set is under the repository's MIT licence.
