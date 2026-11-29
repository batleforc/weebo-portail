//! Portal HTTP: relays to the apiserver with the caller's token (RFC 0007
//! §6.3). No route before lot 1; the OpenAPI document already exists so the
//! spec → HeyApi client chain (`task recu`) runs from day one.

use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(info(
    title = "weebo-portail",
    description = "Portail de plateforme : catalogue des briques et des projets",
    contact(
        name = "weebo-portail",
        url = "https://github.com/batleforc/weebo-portail"
    ),
))]
pub struct ApiDoc;

/// The spec alone, for `portal dump-spec` and the drift test. Needs no
/// config, cluster or network.
pub fn openapi_spec() -> utoipa::openapi::OpenApi {
    let mut doc = ApiDoc::openapi();
    doc.info.version = env!("CARGO_PKG_VERSION").to_owned();
    doc
}
