# Related work

panproto combines ideas from algebraic specification, database theory, bidirectional programming, schema matching and version control. This page lists the main sources for each part and says how panproto's version relates to them.

## Schemas as theories

Generalized algebraic theories were introduced by Cartmell [@cartmell1978generalised; @cartmell1986generalised]. They extend ordinary algebraic theories with sorts that depend on terms. panproto's theories follow this definition, with sorts, operations and equations as described in [Schemas, protocols and theories](./schemas-as-theories.md).

The construction of large specifications by gluing small ones along shared parts comes from Burstall and Goguen, who proposed it with the specification language Clear [@burstallgoguen1977putting] and later gave the language a semantics [@burstallgoguen1980semantics]. Institutions generalize the construction to other logics [@goguenburstall1992institutions; @sannella2012foundations]. panproto uses the operation for one logic, that of generalized algebraic theories. The result of its [`colimit`](./schemas-as-theories.md#composing-theories) function is a quotient when the maps identify elements, as the general construction requires. In addition, it identifies declarations that have the same name in both theories and agree, even if the shared theory does not mention them.

Several lines of work use category theory to describe databases. In Spivak's functorial data model, a schema is a category, and an instance assigns a set to each object and a function to each arrow [@spivak2012functorial]. Spivak and Wisnesky relate this model to relational databases [@spivakwisnesky2015relational]. Schultz, Wisnesky and colleagues present schemas and instances as algebraic theories [@schultzspivakvasilakopoulouwisnesky2017algebraic; @schultzwisnesky2017algebraic], and use pushouts for data integration in the language CQL [@schultzwisnesky2017algebraic]. Attributed C-sets apply the functorial view to data structures for scientific computing, with an implementation in Julia [@pattersonlynchfairbanks2022categorical]. Lu describes relational, XML and graph data in a single category, in a preprint [@lu2025categorical]. Ologs use related diagrams to record knowledge, with labels in English [@spivakkent2012ologs].

The functorial, algebraic and C-set approaches each fix one notion of schema and study schemas and instances within it. panproto has one more level. Each schema language gets its own theory, and a schema is a model of that theory. One program can thus handle SQL tables and Protobuf messages, and a new schema language can be defined as data.

## Moving data

The three operations on instances, $\Delta$, $\Sigma$ and $\Pi$, and the adjunctions between them come from the functorial data model [@spivak2012functorial]. In that work an edge of one schema may be sent to a path of edges in another. In panproto, an edge goes to a single edge. panproto implements the operations for tables, and for trees when the map is one-to-one on vertices. [Migrations and moving data](./migrations-as-morphisms.md#lift-directions) gives the conditions.

Johnson and Rosebrugh study spans whose legs are lenses, and use them to build symmetric lenses [@johnsonrosebrugh2014spans]. panproto's symmetric lenses are such spans, and it also uses spans of schema maps to state partial correspondences. Since the left leg of a panproto span is always an inclusion, a span is determined by the selected part of the source and the map out of it. Johnson, Rosebrugh and Wood relate lenses to fibrations and to universal ways of updating a view [@johnsonrosebrughwood2012lenses]. panproto's lenses are defined by their round-trip laws and are not derived from the adjunctions.

## Lenses

Foster and colleagues introduced lenses as pairs of functions `get` and `put` with round-trip laws, together with combinators for building them on trees [@foster2007combinators]. Relational lenses do the same for database views [@bohannonpiercevaughan2006relational]. An earlier theory of view updates holds a *complement* of the view constant [@bancilhonspyratos1981update].

Symmetric lenses store what is missing on either side in a complement [@hofmann2011symmetric], and edit lenses pass edits between the two sides [@hofmann2012edit]. panproto has both forms. Its symmetric lenses are pairs of ordinary lenses with a common source. Its edit lenses use a fixed set of edits on trees, with panproto's own rules for updating the complement. Delta lenses also propagate changes, which are described by the correspondence between the old and new states [@diskin2011from; @pachecocunhahu2012delta].

Profunctor optics give a uniform account of lenses, prisms, traversals and related forms [@pickeringgibbonswu2017profunctor; @clarke2020profunctor]. panproto borrows the names, and assigns one of them to a step according to the kind of edge it acts on. It does not represent lenses as profunctor transformations. The [combinator reference](../reference/lens-combinators.md#optic-kinds) has the assignment.

Cambria is the closest system in purpose. It translates documents between versions of a schema, with lenses connecting the versions [@littvanhardenberghenry2020cambria], and its authors describe an integration with Automerge for editing documents between peers [@littvanhardenberghenry2021cambria]. panproto has the same basic idea of versions connected by lenses. It adds the search for a correspondence, support for schema languages other than JSON documents, and a repository that merges schemas.

## Parsing and emitting

Augeas uses lenses to edit configuration files, presenting each file as a tree [@lutterkort2008augeas]. Boomerang is a language for lenses on strings that matches items by key when their order changes [@bohannonfosterpiercepilkiewiczschmitt2008boomerang], and quotient lenses relax the round-trip laws up to an equivalence, for instance one that ignores spacing [@fosterpilkiewiczpierce2008quotient]. BiYacc derives a parser and a printer from one description, and its printer updates an existing source text [@zhukozhanghu2015biyacc]. De Jonge and Visser reconstruct the layout of a program after a refactoring by tracking which tokens each part of the tree came from [@jongevisser2012algorithm].

With Augeas, Boomerang and BiYacc, someone writes a description of each format that determines both directions. panproto starts from grammars written for tree-sitter, which describe parsing only [@brunsfeld2018treesitter], and computes the printer from the grammar. What the grammar leaves open is settled by rules and tests, as described in [Parsing and emitting source code](./emit-pretty.md).

## Structured version control

Darcs is a version control system based on an algebra of patches [@roundy2005darcs]. Mimram and Di Giusto give a categorical theory in which files are objects, patches are maps, and a merge is a pushout [@mimramdigiusto2013categorical]. Homotopical patch theory describes patches and their laws in homotopy type theory [@angiuli2014homotopical]. panproto takes the reading of a merge as a pushout from this work. It computes the merge by a three-way comparison, and checks conditions that a pushout must satisfy. [Version control and merge](./vcs-semantics.md#merge-as-a-pushout) says when the reading applies.

The repository stores objects under the hash of their content, as git does [@chaconstraub2014pro]. The use of hashes to authenticate linked data goes back to Merkle [@merkle1987digital].

PRISM supports the evolution of database schemas with a language of schema modification operators, from which it derives the migration of data and the rewriting of queries [@curinomoonzaniolo2008graceful]. In panproto a change is stated by the two schemas and the map between them, and queries are not rewritten.

Conflict-free replicated data types restrict the operations on shared data so that all replicas converge without coordination [@shapiro2011crdt]. A panproto merge may instead stop with a conflict that a person has to resolve.

## Cross-schema translation

Data exchange studies how to construct a target database from a source database, given logical constraints that relate them. The most general solutions are called universal, and a procedure called the chase computes one. Fagin, Kolaitis and Popa show that the smallest universal solution, the core, is the best of them [@faginkolaitispopa2005data]. They also show that composing two such mappings can require a more expressive language than the one the mappings are written in [@faginkolaitispopatan2005composing]. panproto's $\Sigma$ operation on tables can be followed by a chase in the library, and introduces labelled nulls in the same role. Its migrations are maps of schemas, a much smaller language than that of the logical constraints, and one that is closed under composition.

COMA combines several matchers for schemas and compares ways of aggregating their results [@dorahm2002coma]. Meilicke and Stuckenschmidt analyze methods for selecting a final mapping from scored candidates [@meilickestuckenschmidt2007analyzing]. AgreementMakerLight is a matching system for large ontologies [@fariapesquitasantospalmonaricruzcouto2013agreementmakerlight]. panproto follows this division between collecting evidence and selecting a mapping. It selects by exact optimization where it can, and expresses the problem as a cost function network [@schiexfargierverfaillie1995valued]. Its weights have not been evaluated on the benchmarks used in this literature. [Finding correspondences](./morphism-search.md) describes the search.

[Apache Calcite](https://calcite.apache.org/) connects many data sources to one query optimizer through adapters [@begolicamachorodriguezhydemiorlemire2018calcite]. panproto's protocols play a similar part for schemas, though it does not plan or run queries.
