# Install the Swift SDK

Use this page to build the Swift package in [`bindings/swift/`](https://github.com/panproto/panproto/tree/main/bindings/swift). You need [Swift](https://www.swift.org/) 6.1 or later.

Most products in the package call `libpanproto_c`, the C library built from [`panproto-c`](https://github.com/panproto/panproto/tree/main/crates/panproto-c). `PanprotoStructural` is pure Swift and needs no library.

## Download a prebuilt library

```sh
git clone https://github.com/panproto/panproto.git
cd panproto/bindings/swift
./bootstrap/fetch-bindist.sh
swift build
swift test
```

`fetch-bindist.sh [version] [variant]` downloads the library for your platform (macOS or Linux, ARM64 or x86-64). The version defaults to the one your checkout declares. The variant is `default` or `full`.

## Build the library from source

With a [Rust](https://www.rust-lang.org/) toolchain, run `./bootstrap/dev-link.sh` in place of the fetch script. It builds `panproto-c` and stages the library and header under `.panproto-c/`, where `Package.swift` looks by default. Set `PANPROTO_C_LIB_DIR` to use another directory. Run the script again after any change to `panproto-c`.

## Build for iOS

iOS builds use the XCFramework, which contains macOS, iOS device, and iOS simulator slices:

```sh
./bootstrap/fetch-bindist.sh --xcframework
PANPROTO_SWIFT_XCFRAMEWORK=.panproto-c/panproto_c.xcframework swift build
```

To depend on the package from another project, set `PANPROTO_SWIFT_XCFRAMEWORK_URL` and `PANPROTO_SWIFT_XCFRAMEWORK_CHECKSUM` to the artifact and checksum attached to a release.

## Enable parsing, projects, and git

The default library omits source parsing, project assembly, and the git bridge. The products `PanprotoParse`, `PanprotoProject`, and `PanprotoGit` are empty modules unless you use a `full` library and turn on the matching package traits:

```sh
./bootstrap/fetch-bindist.sh full
swift build --traits PANPROTO_PARSE,PANPROTO_PROJECT,PANPROTO_GIT
```

From source, the first command is `PANPROTO_C_FEATURES=full ./bootstrap/dev-link.sh`.

## Check the installation

This program parses a small ATProto Lexicon and validates the result:

```swift
import Foundation
import Panproto
import PanprotoStructural

let lexicon = Data("""
    {"lexicon": 1, "id": "com.example.note",
     "defs": {"main": {"type": "record", "record": {
       "type": "object", "properties": {"text": {"type": "string"}}}}}}
    """.utf8)

let atproto = try await ProtocolHandle.builtin("atproto")
let schema = try await SchemaHandle.parseAtprotoLexicon(lexicon)
let value = try await schema.schema()
print(value.protocolName, value.vertexCount, "vertices")

let messages = try await schema.violations(against: atproto)
print(messages.isEmpty ? "valid" : messages.joined(separator: "\n"))
```

The [Swift SDK reference](../../reference/sdk-swift.md) describes the products, handles, and errors.
