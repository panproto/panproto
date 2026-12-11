//! The book driver imports these re-exports into each Rust example.
//! Cargo chooses the dependencies linked into this library, including
//! when a build script uses another build of the same crate.

pub use anyhow;
pub use miette;
pub use panproto_core;
pub use panproto_gat;
pub use panproto_inst;
pub use panproto_io;
pub use panproto_lens;
pub use panproto_mig;
pub use panproto_parse;
pub use panproto_protocols;
pub use panproto_schema;
pub use serde_json;
pub use smallvec;
