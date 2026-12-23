# @panproto/core

[![npm](https://img.shields.io/npm/v/@panproto/core)](https://www.npmjs.com/package/@panproto/core)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/panproto/panproto/blob/main/LICENSE)

TypeScript SDK for [panproto](https://github.com/panproto/panproto), a schematic version control system.

## Overview

The package wraps [`panproto-wasm`](https://docs.rs/panproto-wasm), a WebAssembly build of the Rust libraries. It runs on Node.js 20 or newer and in browsers.

## Installation

```sh
npm install @panproto/core
```

The package ships ES module and CommonJS builds, type declarations and the WebAssembly binary.

## Quick start

```typescript
import { Panproto } from '@panproto/core';

using panproto = await Panproto.init();
const atproto = panproto.protocol('atproto');

const postSchema = (field: string) => atproto.schema()
  .vertex('post', 'record', { nsid: 'app.test.post' })
  .vertex('post:body', 'object')
  .vertex(`post:body.${field}`, 'string')
  .edge('post', 'post:body', 'record-schema')
  .edge('post:body', `post:body.${field}`, 'prop', { name: field })
  .build();

using oldSchema = postSchema('text');
using newSchema = postSchema('content');

using lens = panproto.lens(oldSchema, newSchema);
const { view, complement } = lens.getJson({ text: 'hello' }, 'post:body');
const restored = lens.putJson(view, complement, 'post:body');
console.log(view, restored);
```

The `using` declarations release WebAssembly resources at the end of the scope. TypeScript 5.2 or newer compiles them for runtimes that lack the syntax. In plain JavaScript on such a runtime, use `const` and call `[Symbol.dispose]()`.

`getJson(record, rootVertex)` projects a JSON record to a view and returns a complement; `putJson` rebuilds the record. `get()` and `put()` take MessagePack bytes of the internal instance format.

## Migrations and synchronization

A compiled migration's `lift` moves the mapped part of a record from the source schema to the target schema. It is not the categorical `Delta` or `Sigma` transport.

`syncLeftToRight` and `syncRightToLeft` on a symmetric lens return the synchronized instance only. The updated complement is not returned, so the caller manages the complement passed to each call.

## Conversion and query details

`Panproto.convert(object, { from, to, rootVertex, defaults })` converts an
ordinary JSON object. `rootVertex` is optional; when omitted, panproto selects
an object-kind source vertex, falling back to a record-kind vertex. Specify it
when the schema has more than one possible root. `defaults` supplies shallow
fallback values for missing top-level fields. Values produced by the
conversion take precedence. A `Uint8Array` is treated as an internal
MessagePack `WInstance`, and cannot be combined with `defaults`.

`executeQuery()` keeps the public query and result fields in camel case. The
wrapper translates them to Rust's MessagePack field names and passes the
queried instance's schema handle to WASM. `QueryMatch.nodeId` is a number.

## WASM loading and resource ownership

`Panproto.init()` dynamically imports the wasm-bindgen glue. In Node.js it
reads the sibling `.wasm` file through `node:fs`. In a browser it lets the
wasm-bindgen module fetch the sibling asset. Bundlers may instead pass a
pre-imported glue module to `Panproto.init()`.

Each call to `Panproto.init()` creates a new wrapper after loading and
initializing the module. A `Panproto` instance caches built-in protocol handles
by name. The loader does not keep a module-level initialization promise.

Schema, protocol, lens, migration, theory, repository, and data-set wrappers
own WASM-side handles. These wrappers implement `Symbol.dispose`, and a
`FinalizationRegistry` frees leaked handles as a fallback. Use `using` or call
`[Symbol.dispose]()` explicitly for predictable release. `Instance` contains
MessagePack bytes and does not own a handle.

The resource table is thread-local inside the WASM module. Do not transfer raw
handle numbers between Workers. Create and use a complete Panproto object
graph within each Worker.

Expression integers have Rust's signed 64-bit range. The `Literal` API uses a
JavaScript `number` for values in the safe-integer range and a `bigint` for
larger values. Pass large integer literals as `bigint`; an unsafe
integer `number` is rejected with an error and is not rounded.

## Compatibility

The npm version follows the Rust workspace version. The package is pre-1.0, so a minor release may change the API.

## Development

From `bindings/typescript`:

```sh
pnpm install
pnpm run build
pnpm run typecheck
pnpm test
```

## Documentation

- The type declarations in `dist/index.d.ts`, the full signatures
- [The panproto book](https://panproto.dev/book/)

## License

[MIT](https://github.com/panproto/panproto/blob/main/LICENSE)
