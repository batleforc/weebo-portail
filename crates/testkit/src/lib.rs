//! Test harness of weebo-portail. **Tests only**: no crate may depend on it
//! outside `[dev-dependencies]`, and it is the only crate that impersonates
//! (both checked by `task rust:guard`). The portal and the operator never
//! borrow an identity (RFC 0007 §5.1).

pub mod alerts;
pub mod chart;
pub mod crds;
pub mod envtest;
pub mod eol;
pub mod forgejo;
pub mod forgejo_oauth;
pub mod github;
pub mod gitlab;
pub mod oidc;
pub mod world;
