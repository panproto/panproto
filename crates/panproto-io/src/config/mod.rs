//! Instance codecs and schema readers for configuration protocols.
//!
//! Configuration documents (playbooks, templates, manifests) are YAML or
//! JSON, and no configuration protocol reads either itself: under the
//! `tree-sitter` feature each reads through the shared YAML route
//! (`tree::read_yaml`) or the shared JSON route (`tree::read_json`). The
//! `k8s_crd` codec reads custom resources through the YAML route,
//! `k8s_crd::read_crd` reads a `CustomResourceDefinition` into a schema,
//! `cloudformation::read_template` reads a `CloudFormation` template into
//! one, and `ansible::read_ansible` reads an Ansible playbook, task file or
//! variables file into one. The `cloudformation` codec
//! (`cloudformation::TemplateCodec`) reads a JSON template through the JSON
//! route and a YAML template through the YAML route. The YAML codecs refuse
//! a document with a plain scalar that the YAML 1.1 loader of the
//! protocol's tools reads as another value than YAML 1.2. Without the
//! feature the codecs read the JSON form of a document only.

#[cfg(feature = "tree-sitter")]
pub mod ansible;
#[cfg(feature = "tree-sitter")]
pub mod cloudformation;
#[cfg(feature = "tree-sitter")]
pub mod k8s_crd;
#[cfg(feature = "tree-sitter")]
pub mod tree;
#[cfg(feature = "tree-sitter")]
mod yaml11;

use crate::registry::ProtocolRegistry;

/// Register all config protocol codecs with the registry.
#[allow(deprecated)]
pub fn register_all(registry: &mut ProtocolRegistry) {
    #[cfg(feature = "tree-sitter")]
    {
        use yaml11::{Loader, Yaml11Codec};
        registry.register_optional(cloudformation::TemplateCodec::new());
        registry.register_optional(Yaml11Codec::new("ansible", Loader::PyYaml));
        registry.register_optional(Yaml11Codec::new("k8s_crd", Loader::GoYamlV2));
    }
    #[cfg(not(feature = "tree-sitter"))]
    {
        use crate::json_codec::JsonCodec;
        registry.register(JsonCodec::new("cloudformation"));
        registry.register(JsonCodec::new("ansible"));
        registry.register(JsonCodec::new("k8s_crd"));
    }
}
