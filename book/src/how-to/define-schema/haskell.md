# Define a schema from Haskell

Use this page to build a schema as a Haskell value and validate it with the engine. You need the [`panproto` package](../install/haskell.md).

## Build the value

```haskell
{-# LANGUAGE DuplicateRecordFields #-}
{-# LANGUAGE OverloadedStrings #-}

import Panproto.Schema (Schema)
import qualified Panproto.Schema as S

postSchema :: Schema
postSchema = S.buildSchema "posts" $ do
    S.vertex S.Vertex {S.id = "post", S.kind = "record", S.nsid = Nothing}
    S.vertex S.Vertex {S.id = "text", S.kind = "string", S.nsid = Nothing}
    S.edge S.Edge {S.src = "post", S.tgt = "text", S.kind = "prop", S.name = Just "text"}
    S.constraint "text" S.Constraint {S.sort = "maxLength", S.value = "300"}
```

`buildSchema` runs the actions in the `do` block and returns an immutable `Schema`. No engine code runs, so this works without the Rust backend.

## Describe the protocol

A `CanonicalProtocol` lists the allowed vertex kinds, edge rules, and constraint sorts. Start from `defaultProtocol` and fill them in:

```haskell
{-# LANGUAGE OverloadedStrings #-}

import Panproto.Canonical (CanonicalProtocol (..), EdgeRule (..), defaultProtocol)

postProtocol :: CanonicalProtocol
postProtocol =
    defaultProtocol
        { name = "posts"
        , objKinds = ["record", "string"]
        , edgeRules = [EdgeRule "prop" ["record"] ["string"]]
        , constraintSorts = ["maxLength"]
        }
```

`defaultProtocol` itself has empty lists, and an empty list imposes no restriction. A protocol that sets only the name thus accepts every schema, and does not load the rules of a registered protocol of that name.

## Validate

Validation needs the Rust backend. Make a handle for each value and call `validateSchema`:

```haskell
{-# LANGUAGE TypeApplications #-}

import Control.Exception (bracket)
import Data.Proxy (Proxy (..))
import Data.Text (Text)
import Panproto.Class (Rust, ProtocolBackend (..), SchemaBackend (..), SchemaValidate (..))
import Panproto.Rust ()

check :: IO [Text]
check =
    bracket (fromCanonical (Proxy @Rust) postProtocol) releaseProtocol $ \protocol ->
        bracket (fromSchema (Proxy @Rust) postSchema) releaseSchema $ \schema ->
            validateSchema schema protocol
```

An empty list means that no violation was found. Each handle refers to a slot in the engine, so do not use one after its `bracket` has released it. `toSchema` reads a handle back into a `Schema` value.
