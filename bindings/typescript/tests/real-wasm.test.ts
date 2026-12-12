/**
 * Real-WASM regression tests.
 *
 * Unlike the other suites in this directory, these tests load the actual
 * compiled WASM binary via `Panproto.init()` and exercise the live
 * `wasm_bindgen` boundary. They exist to catch msgpack struct-encoding
 * drift: every fixed `rmp_serde::to_vec_named` site here is asserted by
 * reading named fields — if any of them regresses to tuple-encoded
 * `to_vec`, the named access returns `undefined` and the assertion fails.
 *
 * Also covers the JSON-native migration wrappers (liftJson / getJson /
 * putJson) and the lens-DSL compile entry point.
 */

import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { decode } from '@msgpack/msgpack';
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
import { packToWasm } from '../src/msgpack.js';
import {
  Panproto,
  PROTOCOL_CATEGORIES,
  ExprBuilder,
  TheoryBuilder,
  checkMorphism,
  evalExpr,
  executeQuery,
  getBuiltinProtocol,
  parseExpr,
} from '../src/index.js';
import type { TheoryMorphism } from '../src/index.js';

/**
 * The TS source points `DEFAULT_GLUE_URL` at `./panproto_wasm.js`
 * relative to `src/wasm.ts`; tests run against source, so resolve the
 * glue module in `dist/` explicitly.
 */
const DIST_GLUE_URL = pathToFileURL(
  resolve(__dirname, '..', 'dist', 'panproto_wasm.js'),
);

let pp: Panproto;

beforeAll(async () => {
  pp = await Panproto.init(DIST_GLUE_URL);
});

afterAll(() => {
  // Best-effort dispose; ignore failures (some handles may already be gone).
  try {
    pp[Symbol.dispose]?.();
  } catch {
    /* ignore */
  }
});

// ---------------------------------------------------------------------------
// schema_metadata — fixed site: api/schema.rs (SchemaMeta)
// ---------------------------------------------------------------------------

describe('schema_metadata', () => {
  it('parseLexicon exposes vertices and edges by name, not by position', () => {
    const lex = {
      lexicon: 1,
      id: 'local.regression.post',
      defs: {
        main: {
          type: 'record',
          key: 'tid',
          record: {
            type: 'object',
            required: ['text'],
            properties: { text: { type: 'string' } },
          },
        },
      },
    };
    const schema = pp.parseLexicon(lex);
    expect(schema.protocol).toBe('atproto');
    expect(Object.keys(schema.vertices)).toContain('local.regression.post');
    expect(schema.edges.length).toBeGreaterThan(0);
    // Edge objects must be readable by field name.
    for (const e of schema.edges) {
      expect(typeof e.src).toBe('string');
      expect(typeof e.tgt).toBe('string');
      expect(typeof e.kind).toBe('string');
    }
    // At least one `prop` edge must carry its JSON property name: this
    // is the `EdgeMeta.name` field whose encoding is independent of the
    // `src/tgt/kind` trio, and was the one most likely to be silently
    // dropped by a tuple-encoded `SchemaMeta`.
    const propEdge = schema.edges.find((e) => e.kind === 'prop');
    expect(propEdge?.name).toBe('text');
  });
});

// ---------------------------------------------------------------------------
// Migration JSON round-trip — fixed sites: lift_json / get_json / put_json
// and the GetJsonResult struct.
// ---------------------------------------------------------------------------

describe('CompiledMigration JSON wrappers', () => {
  const buildPair = () => {
    const atp = pp.protocol('atproto');
    const mk = (nsid: string) =>
      atp
        .schema()
        .vertex('r', 'record', { nsid })
        .vertex('r:body', 'object')
        .vertex('r:body.text', 'string')
        .vertex('r:body.createdAt', 'string')
        .edge('r', 'r:body', 'record-schema')
        .edge('r:body', 'r:body.text', 'prop', { name: 'text' })
        .edge('r:body', 'r:body.createdAt', 'prop', { name: 'createdAt' })
        .build();
    const src = mk('local.regression.src');
    const tgt = mk('local.regression.tgt');
    const mig = pp
      .migration(src, tgt)
      .map('r', 'r')
      .map('r:body', 'r:body')
      .map('r:body.text', 'r:body.text')
      .map('r:body.createdAt', 'r:body.createdAt')
      .compile();
    return { src, tgt, mig };
  };

  it('liftJson transforms a JS object and returns a JS object', () => {
    const { mig } = buildPair();
    const record = { text: 'hello', createdAt: '2026-04-16T00:00:00Z' };
    const out = mig.liftJson(record, 'r:body') as Record<string, unknown>;
    expect(out.text).toBe('hello');
    expect(out.createdAt).toBe('2026-04-16T00:00:00Z');
  });

  it('liftJson accepts a JSON string input', () => {
    const { mig } = buildPair();
    const out = mig.liftJson('{"text":"hi","createdAt":"2026-04-16T00:00:00Z"}', 'r:body') as Record<
      string,
      unknown
    >;
    expect(out.text).toBe('hi');
  });

  it('getJson returns { view, complement } by named fields', () => {
    const { mig } = buildPair();
    const record = { text: 'hello', createdAt: '2026-04-16T00:00:00Z' };
    const result = mig.getJson(record, 'r:body');
    expect(result.view).toBeDefined();
    expect(result.complement).toBeInstanceOf(Uint8Array);
    // The view must read as an object, not undefined.
    expect((result.view as Record<string, unknown>).text).toBe('hello');
  });

  it('putJson round-trips through getJson → putJson without data loss', () => {
    const { mig } = buildPair();
    const record = { text: 'hello', createdAt: '2026-04-16T00:00:00Z' };
    const { view, complement } = mig.getJson(record, 'r:body');
    const restored = mig.putJson(view, complement, 'r:body') as Record<string, unknown>;
    expect(restored.text).toBe('hello');
    expect(restored.createdAt).toBe('2026-04-16T00:00:00Z');
  });
});

// ---------------------------------------------------------------------------
// get_record — fixed site: api/schema.rs (GetResult struct)
// ---------------------------------------------------------------------------

describe('CompiledMigration.get', () => {
  const buildIdentity = () => {
    const atp = pp.protocol('atproto');
    const schema = atp
      .schema()
      .vertex('r', 'record', { nsid: 'local.regression.get' })
      .vertex('r:body', 'object')
      .vertex('r:body.x', 'string')
      .edge('r', 'r:body', 'record-schema')
      .edge('r:body', 'r:body.x', 'prop', { name: 'x' })
      .build();
    const mig = pp
      .migration(schema, schema)
      .map('r', 'r')
      .map('r:body', 'r:body')
      .map('r:body.x', 'r:body.x')
      .compile();
    return { schema, mig };
  };

  it('returns { view, complement } by named fields for WInstance input', () => {
    const { schema, mig } = buildIdentity();
    const inst = pp.parseJson(schema, JSON.stringify({ x: 'hi' }));
    const result = mig.get(inst);
    expect(result.view).toBeDefined();
    expect(result.complement).toBeInstanceOf(Uint8Array);
  });
});

// ---------------------------------------------------------------------------
// execute_query — preserve the raw schema-byte ABI alongside the SDK's
// schema-handle path; query/result fields cross in Rust's wire shape.
// ---------------------------------------------------------------------------

describe('executeQuery', () => {
  it('supports both the wrapper handle path and the published raw schema-byte ABI', () => {
    const atp = pp.protocol('atproto');
    const schema = atp
      .schema()
      .vertex('r', 'record', { nsid: 'local.regression.query' })
      .vertex('r:body', 'object')
      .vertex('r:body.x', 'string')
      .edge('r', 'r:body', 'record-schema')
      .edge('r:body', 'r:body.x', 'prop', { name: 'x' })
      .build();
    const instance = pp.parseJson(schema, JSON.stringify({ x: 'hi' }));

    const matches = executeQuery(
      {
        anchor: 'r:body',
        predicate: ExprBuilder.builtin(
          'Eq',
          ExprBuilder.var_('x'),
          ExprBuilder.lit({ type: 'str', value: 'hi' }),
        ),
        projection: ['x'],
      },
      instance,
      pp._wasm,
    );

    expect(matches).toHaveLength(1);
    expect(matches[0]?.nodeId).toEqual(expect.any(Number));
    expect(matches[0]?.anchor).toBe('r:body');
    expect(matches[0]?.fields).toHaveProperty('x');
    expect(matches[0]).not.toHaveProperty('node_id');

    const rawSchemaBytes = packToWasm({
      protocol: 'atproto',
      vertices: {
        'r:body': { id: 'r:body', kind: 'object', nsid: null },
      },
      edges: [],
      hyper_edges: {},
      constraints: {},
      required: {},
      nsids: {},
      outgoing: { 'r:body': [] },
      incoming: { 'r:body': [] },
      between: [],
    });
    const rawMatches = decode(
      pp._wasm.exports.execute_query(
        packToWasm({ anchor: 'r:body', path: [] }),
        instance._bytes,
        rawSchemaBytes,
      ),
    ) as readonly { readonly node_id: number; readonly anchor: string }[];

    expect(rawMatches).toHaveLength(1);
    expect(rawMatches[0]?.node_id).toEqual(expect.any(Number));
    expect(rawMatches[0]?.anchor).toBe('r:body');
  });
});

describe('expression wire boundary', () => {
  it('parses Rust enums and evaluates a public expression with an environment', () => {
    const parsed = parseExpr('x + 1', pp._wasm);

    expect(parsed).toEqual({
      type: 'builtin',
      op: 'Add',
      args: [
        { type: 'var', name: 'x' },
        { type: 'lit', value: { type: 'int', value: 1 } },
      ],
    });
    expect(evalExpr(parsed, { x: { type: 'int', value: 41 } }, pp._wasm)).toEqual({
      type: 'int',
      value: 42,
    });

    const closure = evalExpr(parseExpr('\\y -> y + 1', pp._wasm), undefined, pp._wasm);
    expect(closure).toMatchObject({ type: 'closure', param: 'y', env: [] });
  });

  it('evaluates the minimum and maximum i64 without rounding', () => {
    const min = -(1n << 63n);
    const max = (1n << 63n) - 1n;

    expect(evalExpr(ExprBuilder.lit({ type: 'int', value: min }), undefined, pp._wasm)).toEqual({
      type: 'int',
      value: min,
    });
    expect(evalExpr(ExprBuilder.lit({ type: 'int', value: max }), undefined, pp._wasm)).toEqual({
      type: 'int',
      value: max,
    });
    expect(parseExpr(max.toString(), pp._wasm)).toEqual(
      ExprBuilder.lit({ type: 'int', value: max }),
    );
  });
});

describe('Panproto.convert', () => {
  it('uses the JSON path and applies defaults without replacing converted fields', async () => {
    const atp = pp.protocol('atproto');
    const schema = atp
      .schema()
      .vertex('r', 'record', { nsid: 'local.regression.convert' })
      .vertex('r:body', 'object')
      .vertex('r:body.x', 'string')
      .edge('r', 'r:body', 'record-schema')
      .edge('r:body', 'r:body.x', 'prop', { name: 'x' })
      .build();

    const converted = await pp.convert(
      { x: 'from-lens' },
      {
        from: schema,
        to: schema,
        rootVertex: 'r:body',
        defaults: { x: 'fallback', added: 42 },
      },
    );

    expect(converted).toEqual({ x: 'from-lens', added: 42 });
  });
});

// ---------------------------------------------------------------------------
// invert_migration — fixed site: api/lens.rs (Migration, snake_case in Rust)
// The TS wrapper must remap snake_case wire fields to camelCase
// `MigrationSpec`; otherwise consumers see `undefined` when they reach for
// `.vertexMap` / `.edgeMap`.
// ---------------------------------------------------------------------------

describe('MigrationBuilder.invert', () => {
  it('returns a MigrationSpec with camelCase field names populated', () => {
    const atp = pp.protocol('atproto');
    const schema = atp
      .schema()
      .vertex('r', 'record', { nsid: 'local.regression.invert' })
      .vertex('r:body', 'object')
      .vertex('r:body.x', 'string')
      .edge('r', 'r:body', 'record-schema')
      .edge('r:body', 'r:body.x', 'prop', { name: 'x' })
      .build();

    // Edges must be mapped too; the inverter rejects migrations that
    // drop any edge (inversion would be non-bijective).
    const edges = schema.edges;
    const recordSchema = edges.find((e) => e.kind === 'record-schema')!;
    const propX = edges.find((e) => e.kind === 'prop' && e.name === 'x')!;
    const builder = pp
      .migration(schema, schema)
      .map('r', 'r')
      .map('r:body', 'r:body')
      .map('r:body.x', 'r:body.x')
      .mapEdge(recordSchema, recordSchema)
      .mapEdge(propX, propX);

    const inverted = builder.invert();

    // If the snake→camel remap inside `invert()` regresses, these keys
    // will be `undefined` and the test will fail loudly instead of
    // silently typing as a phantom `MigrationSpec`.
    expect(inverted.vertexMap).toBeDefined();
    expect(typeof inverted.vertexMap).toBe('object');
    expect(inverted.edgeMap).toBeDefined();
    expect(Array.isArray(inverted.edgeMap)).toBe(true);
    expect(inverted.resolvers).toBeDefined();

    // Inverse of an identity is still an identity on at least one vertex.
    expect(Object.keys(inverted.vertexMap).length).toBeGreaterThan(0);
  });
});

// ---------------------------------------------------------------------------
// Lens-law checkers — fixed sites: api/lens.rs (LawCheckResult struct used
// by check_lens_laws, check_get_put, check_put_get). Each returns
// `{ holds, violation }` and is read by field name in `src/lens.ts`.
// ---------------------------------------------------------------------------

describe('Lens-law checkers', () => {
  it('check_lens_laws / check_get_put / check_put_get return { holds, violation } by name', async () => {
    const { unpackFromWasm } = await import('../src/msgpack.js');
    const atp = pp.protocol('atproto');
    const schema = atp
      .schema()
      .vertex('r', 'record', { nsid: 'local.regression.laws' })
      .vertex('r:body', 'object')
      .vertex('r:body.x', 'string')
      .edge('r', 'r:body', 'record-schema')
      .edge('r:body', 'r:body.x', 'prop', { name: 'x' })
      .build();
    const mig = pp
      .migration(schema, schema)
      .map('r', 'r')
      .map('r:body', 'r:body')
      .map('r:body.x', 'r:body.x')
      .compile();
    const inst = pp.parseJson(schema, JSON.stringify({ x: 'hi' }));

    // `LawCheckResult` lives on `LensHandle` in the TS SDK today; the
    // WASM exports take a migration handle directly. We call them here
    // the same way the SDK would, so the regression signal is identical:
    // tuple-encoded `LawCheckResult` makes `.holds` undefined and the
    // assertion fires.
    for (const fn of [
      pp._wasm.exports.check_lens_laws,
      pp._wasm.exports.check_get_put,
      pp._wasm.exports.check_put_get,
    ]) {
      const bytes = fn(mig._handle.id, inst._bytes);
      const check = unpackFromWasm<{ holds: boolean; violation: string | null }>(bytes);
      expect(typeof check.holds).toBe('boolean');
      expect(check).toHaveProperty('violation');
    }
  });
});

// ---------------------------------------------------------------------------
// check_morphism — fixed site: api/gat.rs (MorphismCheckResult)
// ---------------------------------------------------------------------------

describe('check_morphism', () => {
  it('returns { valid, error } readable by name', () => {
    const dom = new TheoryBuilder('Tdom').sort('A').build(pp._wasm);
    const cod = new TheoryBuilder('Tcod').sort('B').build(pp._wasm);
    const morph: TheoryMorphism = {
      name: 'regression',
      domain: 'Tdom',
      codomain: 'Tcod',
      sort_map: { A: 'B' },
      op_map: {},
    };
    const result = checkMorphism(morph, dom, cod, pp._wasm);
    expect(typeof result.valid).toBe('boolean');
    // error is either null or string; must be readable.
    expect(result).toHaveProperty('error');
    dom[Symbol.dispose]();
    cod[Symbol.dispose]();
  });
});

// ---------------------------------------------------------------------------
// VCS ops — fixed sites: api/vcs.rs (all Vcs*Result structs)
// ---------------------------------------------------------------------------

describe('VCS operations', () => {
  it('vcs_status exposes branch and head_commit by name', () => {
    const repo = pp.initRepo('atproto');
    const status = repo.status();
    expect(status).toHaveProperty('branch');
    expect(status).toHaveProperty('head_commit');
    repo[Symbol.dispose]();
  });

  it('vcs_add exposes schema_id by name', () => {
    const atp = pp.protocol('atproto');
    const schema = atp
      .schema()
      .vertex('r', 'record', { nsid: 'local.regression.vcs' })
      .vertex('r:body', 'object')
      .edge('r', 'r:body', 'record-schema')
      .build();
    const repo = pp.initRepo('atproto');
    const addResult = repo.add(schema);
    // If vcs_add regresses to tuple encoding, `schema_id` is undefined,
    // the wrapper's `schemaId` becomes undefined, and this fails.
    expect(typeof addResult.schemaId).toBe('string');
    expect(addResult.schemaId.length).toBeGreaterThan(0);
    repo[Symbol.dispose]();
    schema[Symbol.dispose]();
  });

  it('vcs_diff exposes branches as named-field objects', () => {
    const repo = pp.initRepo('atproto');
    const diff = repo.diff();
    // diff is unknown — cast and check the shape
    const d = diff as { branches?: Array<{ name?: string; commit_id?: string }> };
    expect(d).toBeDefined();
    if (d.branches && d.branches.length > 0) {
      for (const b of d.branches) {
        expect(typeof b.name).toBe('string');
        expect(typeof b.commit_id).toBe('string');
      }
    }
    repo[Symbol.dispose]();
  });
});

// ---------------------------------------------------------------------------
// compile_lens_document — new entry point (JSON and YAML)
// ---------------------------------------------------------------------------

describe('compileLensDocument', () => {
  // Define a custom protocol where each vertex id is its own kind —
  // this is what the DSL's rename_field combinators expect when they
  // evaluate HasSort preconditions.
  const buildCustomProto = () =>
    pp.defineProtocol({
      name: 'demo-dsl',
      schemaTheory: 'ThConstrainedGraph',
      instanceTheory: 'ThWType',
      edgeRules: [
        { edgeKind: 'record-schema', srcKinds: [], tgtKinds: [] },
        { edgeKind: 'prop', srcKinds: [], tgtKinds: [] },
      ],
      objKinds: ['rec', 'rec:body', 'rec:body.text', 'string', 'record', 'object'],
      constraintSorts: [],
    });

  const buildCustomSchema = (proto: ReturnType<typeof buildCustomProto>) =>
    proto
      .schema()
      .vertex('rec', 'rec')
      .vertex('rec:body', 'rec:body')
      .vertex('rec:body.text', 'rec:body.text')
      .edge('rec', 'rec:body', 'record-schema')
      .edge('rec:body', 'rec:body.text', 'prop', { name: 'text' })
      .build();

  // A value transform writes only an attribute its vertex declares, so a
  // lens computing `g` runs over a schema that declares `g` on `rec:body`.
  const buildComputedSchema = (proto: ReturnType<typeof buildCustomProto>) =>
    proto
      .schema()
      .vertex('rec', 'rec')
      .vertex('rec:body', 'rec:body')
      .vertex('rec:body.text', 'rec:body.text')
      .vertex('rec:body.g', 'object')
      .edge('rec', 'rec:body', 'record-schema')
      .edge('rec:body', 'rec:body.text', 'prop', { name: 'text' })
      .edge('rec:body', 'rec:body.g', 'prop', { name: 'g' })
      .build();

  it('compiles a JSON DSL object and produces an applicable chain', () => {
    const proto = buildCustomProto();
    const schema = buildCustomSchema(proto);

    const chain = pp.compileLensDocument(
      {
        id: 'demo.rename-inline',
        source: 'v1',
        target: 'v2',
        steps: [{ rename_field: { old: 'text', new: 'title' } }],
      },
      'rec:body',
    );

    const check = chain.checkApplicability(schema);
    expect(check.applicable).toBe(true);
    expect(check.reasons).toEqual([]);

    chain[Symbol.dispose]();
    schema[Symbol.dispose]();
    proto[Symbol.dispose]();
  });

  it('compiles a JSON string DSL source', () => {
    const proto = buildCustomProto();
    const schema = buildCustomSchema(proto);

    const source = JSON.stringify({
      id: 'demo.from-string',
      source: 'v1',
      target: 'v2',
      steps: [{ rename_field: { old: 'text', new: 'title' } }],
    });
    const chain = pp.compileLensDocument(source, 'rec:body', 'json');
    expect(chain.checkApplicability(schema).applicable).toBe(true);

    chain[Symbol.dispose]();
    schema[Symbol.dispose]();
    proto[Symbol.dispose]();
  });

  it('compiles a YAML DSL source', () => {
    const proto = buildCustomProto();
    const schema = buildCustomSchema(proto);

    const yaml = [
      'id: demo.from-yaml',
      'source: v1',
      'target: v2',
      'steps:',
      '  - rename_field:',
      '      old: text',
      '      new: title',
      '',
    ].join('\n');
    const chain = pp.compileLensDocument(yaml, 'rec:body', 'yaml');
    expect(chain.checkApplicability(schema).applicable).toBe(true);

    chain[Symbol.dispose]();
    schema[Symbol.dispose]();
    proto[Symbol.dispose]();
  });

  it('rejects an unknown format with a helpful error', () => {
    expect(() =>
      pp.compileLensDocument(
        { id: 'x', source: 'a', target: 'b', steps: [] },
        'rec:body',
        // @ts-expect-error — intentionally invalid format
        'ncl',
      ),
    ).toThrow(/unsupported lens DSL format|ncl/);
  });

  it('rejects malformed source with a parse error', () => {
    expect(() =>
      pp.compileLensDocument('not: valid: yaml: [[', 'rec:body', 'yaml'),
    ).toThrow(/compile_lens_document|yaml|parse/i);
  });

  // A chain-instantiated lens needs a JSON emit path: `get` leaves its
  // output materialized inside the instance graph, and reading it back
  // would mean walking nodes and arcs by hand. `getJson` hands it back as a
  // record, so the lens can be the mapper and not only a verified spec.
  it('getJson returns the transformed view as a record', () => {
    const proto = buildCustomProto();
    const schema = buildComputedSchema(proto);

    const chain = pp.compileLensDocument(
      {
        id: 'demo.compute',
        source: 'v1',
        target: 'v2',
        steps: [{ compute_field: { target: 'g', expr: '{ a = text }' } }],
      },
      'rec:body',
    );
    const lens = chain.instantiate(schema);

    const result = lens.getJson({ text: 'hello' }, 'rec:body');
    const view = result.view as Record<string, unknown>;

    expect(view).toBeDefined();
    expect(view.text).toBe('hello');
    expect(view.g).toEqual({ a: 'hello' });
    expect(result.complement).toBeInstanceOf(Uint8Array);

    lens[Symbol.dispose]();
    chain[Symbol.dispose]();
    schema[Symbol.dispose]();
    proto[Symbol.dispose]();
  });

  // A stored view has no in-process `getJson` behind it and so no
  // complement. Reconstructing from it is possible exactly when the lens
  // is an isomorphism, since a lens with complement decomposes its source
  // as `S ≅ V × C` and a view determines its source only when `C ≅ 1`.
  it('putJsonWithoutComplement reconstructs from a stored view', () => {
    const proto = buildCustomProto();
    const schema = buildCustomSchema(proto);

    // The identity chain: nothing dropped, nothing transformed, so the
    // complement is terminal.
    const chain = pp.compileLensDocument(
      { id: 'demo.identity', source: 'v1', target: 'v2', steps: [] },
      'rec:body',
    );
    const lens = chain.instantiate(schema);

    expect(lens.isIsomorphism()).toBe(true);
    expect(lens.isomorphismObstruction()).toBeNull();

    // No `getJson` first: this is a record as it would come back from
    // storage.
    const restored = lens.putJsonWithoutComplement(
      { text: 'hello' },
      'rec:body',
    ) as Record<string, unknown>;
    expect(restored.text).toBe('hello');

    lens[Symbol.dispose]();
    chain[Symbol.dispose]();
    schema[Symbol.dispose]();
    proto[Symbol.dispose]();
  });

  it('putJsonWithoutComplement refuses a lens that is not an isomorphism', () => {
    const proto = buildCustomProto();
    const schema = buildComputedSchema(proto);

    // A computed field with no inverse is not injective, so distinct
    // sources share a view and no reconstruction exists.
    const chain = pp.compileLensDocument(
      {
        id: 'demo.lossy',
        source: 'v1',
        target: 'v2',
        steps: [{ compute_field: { target: 'g', expr: '{ a = text }' } }],
      },
      'rec:body',
    );
    const lens = chain.instantiate(schema);

    const obstruction = lens.isomorphismObstruction();
    expect(obstruction).not.toBeNull();
    expect(lens.isIsomorphism()).toBe(false);

    // And the refusal carries the same reason rather than being opaque.
    expect(() => lens.putJsonWithoutComplement({ text: 'hello' }, 'rec:body')).toThrow();

    lens[Symbol.dispose]();
    chain[Symbol.dispose]();
    schema[Symbol.dispose]();
    proto[Symbol.dispose]();
  });

  it('putJsonWithoutComplement agrees with putJson on an isomorphism', () => {
    const proto = buildCustomProto();
    const schema = buildCustomSchema(proto);
    const chain = pp.compileLensDocument(
      { id: 'demo.agree', source: 'v1', target: 'v2', steps: [] },
      'rec:body',
    );
    const lens = chain.instantiate(schema);

    const record = { text: 'hello' };
    const { view, complement } = lens.getJson(record, 'rec:body');
    const withComplement = lens.putJson(view, complement, 'rec:body');
    const withoutComplement = lens.putJsonWithoutComplement(view, 'rec:body');

    expect(withoutComplement).toEqual(withComplement);

    lens[Symbol.dispose]();
    chain[Symbol.dispose]();
    schema[Symbol.dispose]();
    proto[Symbol.dispose]();
  });

  it('putJson restores the source record from a view and complement', () => {
    const proto = buildCustomProto();
    const schema = buildComputedSchema(proto);

    const chain = pp.compileLensDocument(
      {
        id: 'demo.compute-roundtrip',
        source: 'v1',
        target: 'v2',
        steps: [{ compute_field: { target: 'g', expr: '{ a = text }' } }],
      },
      'rec:body',
    );
    const lens = chain.instantiate(schema);

    const { view, complement } = lens.getJson({ text: 'hello' }, 'rec:body');
    expect(view).toEqual({ text: 'hello', g: { a: 'hello' } });
    const restored = lens.putJson(view, complement, 'rec:body') as Record<string, unknown>;

    expect(restored).toEqual({ text: 'hello' });
    expect(() =>
      lens.putJson({ text: 'hello', g: { a: 'bye' } }, complement, 'rec:body'),
    ).toThrow(/derived field g/);

    lens[Symbol.dispose]();
    chain[Symbol.dispose]();
    schema[Symbol.dispose]();
    proto[Symbol.dispose]();
  });

  // JSON carries no node ids, so `putJson` aligns the view it parses to the
  // positions the complement records before it puts. A lens that drops the
  // nested field `obj.d` rebuilds the target schema with `obj` before
  // `text`, so the parsed view is numbered differently from the view
  // `getJson` returned; the dropped field still comes back.
  it('putJson restores a nested dropped field, unedited and edited', () => {
    const proto = buildCustomProto();
    const schema = proto
      .schema()
      .vertex('rec', 'rec')
      .vertex('rec:body', 'rec:body')
      .vertex('rec:body.text', 'string')
      .vertex('rec:body.obj', 'object')
      .vertex('rec:body.obj.k', 'string')
      .vertex('rec:body.obj.d', 'string')
      .edge('rec', 'rec:body', 'record-schema')
      .edge('rec:body', 'rec:body.text', 'prop', { name: 'text' })
      .edge('rec:body', 'rec:body.obj', 'prop', { name: 'obj' })
      .edge('rec:body.obj', 'rec:body.obj.k', 'prop', { name: 'k' })
      .edge('rec:body.obj', 'rec:body.obj.d', 'prop', { name: 'd' })
      .build();

    const chain = pp.compileLensDocument(
      {
        id: 'demo.nested-drop',
        source: 'v1',
        target: 'v2',
        steps: [{ remove_field: 'd' }],
      },
      'rec:body.obj',
    );
    const lens = chain.instantiate(schema);

    const source = { text: 'hello', obj: { k: '1', d: '2' } };
    const { view, complement } = lens.getJson(source, 'rec:body');
    expect(view).toEqual({ text: 'hello', obj: { k: '1' } });
    expect(lens.putJson(view, complement, 'rec:body')).toEqual(source);
    expect(lens.putJson({ text: 'bye', obj: { k: '9' } }, complement, 'rec:body')).toEqual({
      text: 'bye',
      obj: { k: '9', d: '2' },
    });

    lens[Symbol.dispose]();
    chain[Symbol.dispose]();
    schema[Symbol.dispose]();
    proto[Symbol.dispose]();
  });
});

// ---------------------------------------------------------------------------
// parseSchemaBundle — cross-document reference resolution.
//
// A single-document parse leaves a reference into a sibling document an
// opaque `"unknown"` placeholder carrying no fields, so a lens has nothing
// typed to bind to. The bundle entry point resolves it.
// ---------------------------------------------------------------------------

describe('chains of lens steps', () => {
  const root = 'com.example.note:body';
  const record = { a: 'A', b: 'B', c: 'C' };
  const lexicon = () =>
    pp.parseSchemaBundle('atproto', [
      {
        lexicon: 1,
        id: 'com.example.note',
        defs: {
          main: {
            type: 'record',
            key: 'any',
            record: {
              type: 'object',
              properties: {
                a: { type: 'string' },
                b: { type: 'string' },
                c: { type: 'string' },
                d: { type: 'string' },
              },
            },
          },
        },
      },
    ]);

  const viewOf = (steps: object[]) => {
    const chain = pp.compileLensDocument(
      { id: 'x', description: 'x', source: 'a', target: 'b', steps },
      root,
    );
    const lens = chain.instantiate(lexicon());
    const { view, complement } = lens.getJson(record, root);
    expect(lens.putJson(view, complement, root)).toEqual(record);
    return view;
  };

  it('two removals', () => {
    expect(viewOf([{ remove_field: 'a' }, { remove_field: 'b' }])).toEqual({ c: 'C' });
  });

  it('a rename and a removal', () => {
    expect(
      viewOf([{ rename_field: { old: 'a', new: 'z' } }, { remove_field: 'b' }]),
    ).toEqual({ z: 'A', c: 'C' });
  });

  it('a removed value does not appear in an added field', () => {
    expect(
      viewOf([
        { remove_field: 'a' },
        { add_field: { name: 'fresh', kind: 'string', default: 'NEW' } },
      ]),
    ).toEqual({ b: 'B', c: 'C', fresh: 'NEW' });
  });

  it('a step that computes a value after a rename', () => {
    const view = viewOf([
      { rename_field: { old: 'a', new: 'z' } },
      { compute_field: { target: 'd', expr: 'z ++ "!"' } },
    ]);
    expect(view).toEqual({ z: 'A', b: 'B', c: 'C', d: 'A!' });
  });
});

describe('severed edges', () => {
  it('drop a field whose contents another field also uses', () => {
    const body = 'com.example.s:body';
    const schema = (withTags: boolean) =>
      pp.parseSchemaBundle('atproto', [
        {
          lexicon: 1,
          id: 'com.example.s',
          defs: {
            main: {
              type: 'record',
              key: 'any',
              record: {
                type: 'object',
                properties: {
                  text: { type: 'ref', ref: '#shared' },
                  ...(withTags ? { tags: { type: 'array', items: { type: 'ref', ref: '#shared' } } } : {}),
                },
              },
            },
            shared: { type: 'object', properties: { v: { type: 'string' } } },
          },
        },
      ]);
    const [src, tgt] = [schema(true), schema(false)];
    let builder = pp.migration(src, tgt);
    for (const vertex of Object.keys(tgt.vertices)) {
      builder = builder.map(vertex, vertex);
    }
    for (const edge of tgt.edges) {
      builder = builder.mapEdge(edge, edge);
    }
    for (const edge of src.edges) {
      if (!(edge.tgt in tgt.vertices)) {
        builder = builder.sever(edge);
      }
    }
    const migration = builder.compile();
    const record = { text: { v: 't' }, tags: [{ v: 'one' }, { v: 'two' }] };
    const { view, complement } = migration.getJson(record, body);
    expect(view).toEqual({ text: { v: 't' } });
    expect(migration.putJson(view, complement, body)).toEqual(record);
  });
});

describe('parseSchemaBundle', () => {
  const annotationLayer = {
    lexicon: 1,
    id: 'local.bundle.annotationLayer',
    defs: {
      main: {
        type: 'record',
        key: 'tid',
        record: {
          type: 'object',
          required: ['anchor'],
          properties: { anchor: { type: 'ref', ref: 'local.bundle.defs#boundingBox' } },
        },
      },
    },
  };

  const defs = {
    lexicon: 1,
    id: 'local.bundle.defs',
    defs: {
      boundingBox: {
        type: 'object',
        required: ['x'],
        properties: { x: { type: 'integer' }, y: { type: 'integer' } },
      },
    },
  };

  it('leaves a cross-document ref opaque when only one document is parsed', () => {
    const schema = pp.parseLexicon(annotationLayer);
    expect(schema.vertices['local.bundle.defs#boundingBox']?.kind).toBe('unknown');
    // The placeholder carries none of the target's own fields.
    expect(schema.vertices['local.bundle.defs#boundingBox.x']).toBeUndefined();
    schema[Symbol.dispose]();
  });

  it('resolves the ref to its typed def when both documents are bundled', () => {
    const schema = pp.parseSchemaBundle('atproto', [annotationLayer, defs]);
    expect(schema.vertices['local.bundle.defs#boundingBox']?.kind).toBe('object');
    // The nested geometry a lens needs to bind to is now present.
    expect(schema.vertices['local.bundle.defs#boundingBox.x']).toBeDefined();
    expect(schema.vertices['local.bundle.defs#boundingBox.y']).toBeDefined();
    schema[Symbol.dispose]();
  });

  it('keeps a placeholder for a target outside the bundle', () => {
    const schema = pp.parseSchemaBundle('atproto', [annotationLayer]);
    expect(schema.vertices['local.bundle.defs#boundingBox']?.kind).toBe('unknown');
    schema[Symbol.dispose]();
  });

  it('accepts documents as JSON strings', () => {
    const schema = pp.parseSchemaBundle('atproto', [
      JSON.stringify(annotationLayer),
      JSON.stringify(defs),
    ]);
    expect(schema.vertices['local.bundle.defs#boundingBox']?.kind).toBe('object');
    schema[Symbol.dispose]();
  });

  it('rejects a protocol with no registered bundle parser', () => {
    expect(() => pp.parseSchemaBundle('nonexistent', [annotationLayer])).toThrow(
      /no bundle parser registered|nonexistent/i,
    );
  });

  // The dispatch reaches protocols beyond ATProto, and it does so
  // through the same export, so a regression at the boundary shows up
  // here rather than only in the Rust tests.

  it('resolves an Avro fullname into a sibling document', () => {
    const address = {
      type: 'record',
      name: 'Address',
      namespace: 'com.example',
      fields: [{ name: 'street', type: 'string' }],
    };
    const user = {
      type: 'record',
      name: 'User',
      namespace: 'com.example',
      fields: [{ name: 'home', type: 'com.example.Address' }],
    };

    // Alone, the referring document cannot type the fullname.
    const lone = pp.parseSchemaBundle('avro', [user]);
    expect(lone.vertices['Address']).toBeUndefined();
    lone[Symbol.dispose]();

    // Bundled, the referenced record's own fields are reachable.
    const schema = pp.parseSchemaBundle('avro', [address, user]);
    expect(schema.vertices['Address']).toBeDefined();
    expect(schema.vertices['Address.street']).toBeDefined();
    schema[Symbol.dispose]();
  });

  it('refuses the grammar protocols and names the reader and the feature', () => {
    // The published module leaves the tree-sitter grammars out, so every
    // protocol read through one is refused with an error that names its
    // panproto-io reader and the build feature that provides it.
    const doc = { $id: 'https://example.com/user.json', type: 'object' };
    expect(() => pp.parseSchemaDocument('json-schema', doc)).toThrow(
      /panproto_io::data_schema::json_schema::read_schema.*format-preserving/,
    );
    expect(() => pp.parseSchemaBundle('json-schema', [doc])).toThrow(
      /panproto_io::data_schema::json_schema::read_schema.*format-preserving/,
    );
    expect(pp.listBundleParserProtocols()).toContain('json-schema');
    const readers: Array<[string, string, RegExp]> = [
      ['openapi', '{"openapi": "3.1.0"}', /panproto_io::api::openapi::read_openapi/],
      ['asyncapi', 'asyncapi: 3.0.0', /panproto_io::api::asyncapi::read_asyncapi/],
      ['k8s-crd', 'kind: CustomResourceDefinition', /panproto_io::config::k8s_crd::read_crd/],
      [
        'cloudformation',
        '{"Resources": {}}',
        /panproto_io::config::cloudformation::read_template/,
      ],
      ['ansible', '- hosts: all', /panproto_io::config::ansible::read_ansible/],
      ['postgresql', 'CREATE TABLE t (id integer);', /panproto_io::postgresql::read_ddl/],
      ['graphql', 'type Query { a: Int }', /panproto_io::api::graphql::read_graphql/],
    ];
    for (const [protocol, source, reader] of readers) {
      expect(() => pp.parseSchemaSource(protocol, source)).toThrow(reader);
      expect(() => pp.parseSchemaSource(protocol, source)).toThrow(/format-preserving/);
    }
  });
});

// ---------------------------------------------------------------------------
// Protocol resolution — the WASM registry is the only source of truth.
//
// `protocol()` used to consult a hand-written map of five specs before the
// registry, and that map had fallen behind the Rust definitions: ATProto's
// `format`, `knownValues` and `ref` constraint sorts were missing, so a
// bundle parsed by panproto's own ATProto parser failed validation against
// panproto's own ATProto protocol. The map is gone; these tests hold the
// registry and the resolved protocol together so no copy can drift again.
// ---------------------------------------------------------------------------

describe('protocol resolution', () => {
  it('resolves the ATProto constraint sorts the Rust definition declares', () => {
    const atp = pp.protocol('atproto');
    for (const sort of [
      'minLength', 'maxLength', 'minimum', 'maximum', 'maxGraphemes',
      'enum', 'const', 'default', 'closed', 'format', 'knownValues', 'ref',
    ]) {
      expect(atp.constraintSorts).toContain(sort);
    }
  });

  it('carries the feature flags across the boundary', () => {
    // ATProto sets exactly these three in `web_document::atproto::protocol`.
    const atp = pp.protocol('atproto').spec;
    expect(atp.hasOrder).toBe(true);
    expect(atp.hasCoproducts).toBe(true);
    expect(atp.hasRecursion).toBe(true);
    expect(atp.hasCausal).toBe(false);
    expect(atp.nominalIdentity).toBe(false);

    // PostgreSQL sets `nominal_identity` but no coproducts: a spec that copied
    // ATProto's flags, or dropped them all, fails here.
    const postgresql = pp.protocol('postgresql').spec;
    expect(postgresql.nominalIdentity).toBe(true);
    expect(postgresql.hasCoproducts).toBe(false);
  });

  it('lists every instance codec under a category, by its canonical name', () => {
    const categorized = Object.values(PROTOCOL_CATEGORIES).flat();
    const io = pp.io();
    try {
      for (const name of io.protocols) {
        expect(categorized, `${name} has a codec but no category`).toContain(name);
      }
    } finally {
      io[Symbol.dispose]();
    }
    const canonical = pp.listProtocols();
    for (const name of categorized) {
      expect(canonical, `${name} is not a canonical protocol name`).toContain(name);
    }
  });

  it('resolves every built-in protocol to exactly what the registry holds', () => {
    const names = pp.listProtocols();
    expect(names.length).toBeGreaterThan(50);

    // Read the registry bytes directly and restate the snake_case to
    // camelCase mapping here, so this compares the resolved protocol
    // against the Rust definition rather than against the SDK's own
    // projection of it.
    for (const name of names) {
      const bytes = pp._wasm.exports.get_builtin_protocol(new TextEncoder().encode(name));
      const wire = decode(bytes) as Record<string, unknown> & {
        edge_rules: { edge_kind: string; src_kinds: string[]; tgt_kinds: string[] }[];
      };

      expect(pp.protocol(name).spec, `${name} resolved to a different spec`).toEqual({
        name: wire.name,
        schemaTheory: wire.schema_theory,
        instanceTheory: wire.instance_theory,
        edgeRules: wire.edge_rules.map((r) => ({
          edgeKind: r.edge_kind,
          srcKinds: r.src_kinds,
          tgtKinds: r.tgt_kinds,
        })),
        objKinds: wire.obj_kinds,
        constraintSorts: wire.constraint_sorts,
        hasOrder: wire.has_order,
        hasCoproducts: wire.has_coproducts,
        hasRecursion: wire.has_recursion,
        hasCausal: wire.has_causal,
        nominalIdentity: wire.nominal_identity,
        hasDefaults: wire.has_defaults,
        hasCoercions: wire.has_coercions,
        hasMergers: wire.has_mergers,
        hasPolicies: wire.has_policies,
      });
    }
  });

  it('agrees with the standalone registry accessor', () => {
    for (const name of ['atproto', 'postgresql', 'protobuf', 'graphql', 'json-schema']) {
      expect(pp.protocol(name).spec).toEqual(getBuiltinProtocol(name, pp._wasm));
    }
  });

  it('caches the resolved protocol per name', () => {
    expect(pp.protocol('graphql')).toBe(pp.protocol('graphql'));
  });

  it('rejects a name the registry does not know', () => {
    expect(() => pp.protocol('not-a-protocol')).toThrow(/not found/);
  });
});

// ---------------------------------------------------------------------------
// A bundle parsed by panproto validates against panproto's own protocol.
// ---------------------------------------------------------------------------

describe('bundle validation against the resolved protocol', () => {
  const defsDoc = {
    lexicon: 1,
    id: 'local.validate.defs',
    defs: {
      main: {
        type: 'object',
        properties: { value: { type: 'string', format: 'datetime' } },
      },
    },
  };

  const recordDoc = {
    lexicon: 1,
    id: 'local.validate.record',
    defs: {
      main: {
        type: 'record',
        key: 'tid',
        record: {
          type: 'object',
          required: ['item'],
          properties: { item: { type: 'ref', ref: 'local.validate.defs' } },
        },
      },
    },
  };

  it('reports no issues for a datetime format and a cross-document ref', () => {
    const schema = pp.parseSchemaBundle('atproto', [recordDoc, defsDoc]);
    const result = pp.validateSchema(schema, pp.protocol('atproto'));

    // `format` on the datetime property and `ref` on the ref property are
    // both recorded by the ATProto parser and both recognized by the ATProto
    // protocol; a stale constraint-sort list reports them as
    // `invalid-constraint-sort`.
    expect(result.issues).toEqual([]);
    expect(result.isValid).toBe(true);

    schema[Symbol.dispose]();
  });

  it('reports no issues for the schema the JSON Schema reader builds', () => {
    // The schema panproto-io's JSON Schema reader builds from
    // {"type": "object", "required": ["id"], "properties": {"id":
    // {"type": "string", "format": "uuid"}, "count": {"type": "integer",
    // "minimum": 0}}}.
    const schema = pp.protocol('json-schema').schema()
      .vertex('#', 'object')
      .vertex('#/properties/id', 'string')
      .vertex('#/properties/count', 'integer')
      .edge('#', '#/properties/id', 'prop', { name: 'id' })
      .edge('#', '#/properties/count', 'prop', { name: 'count' })
      .constraint('#', 'type', '"object"')
      .constraint('#', 'required', '["id"]')
      .constraint('#/properties/id', 'type', '"string"')
      .constraint('#/properties/id', 'format', '"uuid"')
      .constraint('#/properties/count', 'type', '"integer"')
      .constraint('#/properties/count', 'minimum', '0')
      .build();
    const result = pp.validateSchema(schema, pp.protocol('json-schema'));

    expect(result.issues).toEqual([]);

    schema[Symbol.dispose]();
  });
});

// ---------------------------------------------------------------------------
// Field transforms survive the WASM boundary.
//
// A lens document's value-level steps (compute_field, apply_expr,
// hoist_field, nest_field) compile to field transforms rather than to
// structural chain steps. They must not be dropped at the boundary, or a
// value-transform lens is unreachable from JS.
// ---------------------------------------------------------------------------

describe('ProtolensChainHandle.fieldTransforms', () => {
  it('retains a compute_field step that contributes no structural step', () => {
    const doc = {
      id: 'local.bundle.computed',
      source: 'v1',
      target: 'v2',
      steps: [
        {
          compute_field: {
            target: 'temporalSpan',
            expr: '\\r -> { start = 0, ending = 1000 }',
            inverse: '\\r -> {}',
          },
        },
      ],
    };

    const chain = pp.compileLensDocument(doc, 'rec:body');

    // The structural chain is empty — this is why the transform used to
    // vanish silently rather than erroring.
    expect(JSON.parse(chain.toJson())).toEqual([]);

    const transforms = chain.fieldTransforms();
    const all = Object.values(transforms).flat();
    expect(all.length).toBeGreaterThan(0);

    chain[Symbol.dispose]();
  });

  it('reports no transforms for a purely structural document', () => {
    const doc = {
      id: 'local.bundle.structural',
      source: 'v1',
      target: 'v2',
      steps: [{ rename_field: { old: 'before', new: 'after' } }],
    };

    const chain = pp.compileLensDocument(doc, 'rec:body');
    expect(JSON.parse(chain.toJson())).toHaveLength(1);
    expect(Object.values(chain.fieldTransforms()).flat()).toHaveLength(0);

    chain[Symbol.dispose]();
  });
});

// ---------------------------------------------------------------------------
// auto_generate_span — fixed site: api/lens.rs (SpanResponse)
// The span search always answers, so the assertion that matters is the
// partial case: a target missing one of the source's fields must come back
// with an apex smaller than the source rather than as a thrown error.
// ---------------------------------------------------------------------------

describe('Panproto.span', () => {
  const buildPair = () => {
    const atp = pp.protocol('atproto');
    const wide = atp
      .schema()
      .vertex('r', 'record', { nsid: 'local.regression.span' })
      .vertex('r:body', 'object')
      .vertex('r:body.x', 'string')
      .vertex('r:body.n', 'integer')
      .edge('r', 'r:body', 'record-schema')
      .edge('r:body', 'r:body.x', 'prop', { name: 'x' })
      .edge('r:body', 'r:body.n', 'prop', { name: 'n' })
      .build();
    const narrow = atp
      .schema()
      .vertex('r', 'record', { nsid: 'local.regression.span' })
      .vertex('r:body', 'object')
      .vertex('r:body.x', 'string')
      .edge('r', 'r:body', 'record-schema')
      .edge('r:body', 'r:body.x', 'prop', { name: 'x' })
      .build();
    return { wide, narrow };
  };

  it('reads the payload by named fields, not by position', () => {
    const { wide, narrow } = buildPair();
    const span = pp.span(wide, narrow);

    expect(Array.isArray(span.apex_vertices)).toBe(true);
    expect(span.apex_edges[0]?.src).toBeDefined();
    expect(span.quality_bounds).toHaveLength(2);
    expect(typeof span.proven_optimal).toBe('boolean');
    expect(span.apex_digest).toMatch(/^[0-9a-f]{64}$/);
  });

  it('answers on a pair with no total morphism instead of throwing', () => {
    const { wide, narrow } = buildPair();
    const span = pp.span(wide, narrow);

    expect(span.is_total).toBe(false);
    expect(span.apex_vertices).not.toContain('r:body.n');
    expect(span.apex_coverage).toBeGreaterThan(0);
    expect(span.apex_coverage).toBeLessThan(1);
  });

  it('covers the whole source on an identity pair', () => {
    const { wide } = buildPair();
    const span = pp.span(wide, wide);

    expect(span.is_total).toBe(true);
    expect(span.apex_coverage).toBe(1);
  });

  it('brackets the quality, and collapses the bracket when it proved optimality', () => {
    const { wide, narrow } = buildPair();
    const span = pp.span(wide, narrow);

    const [lo, hi] = span.quality_bounds;
    expect(lo).toBeLessThanOrEqual(span.quality);
    expect(span.quality).toBeLessThanOrEqual(hi);
    if (span.proven_optimal) {
      expect(lo).toBe(hi);
    }
  });
});
