//! The end-of-life source (RFC 0008 §6.3, threat T8): endoflife.date's
//! `GET {eol_url}/api/v1/products/{product}`, without credential. The host
//! is the configured one (`https://`, checked at start), redirects are not
//! followed, 10 s per call, 512 KiB at most, conditional requests; the
//! answer is refused unless its `schema_version` is `1.x`. The product is
//! one of the closed table of `catalog_domain::technologies`.

use catalog_application::components::ForgeFailure;
use catalog_application::technologies::EolSource;
use catalog_domain::technologies::eol::{self, EolRelease};
use reqwest::header::{ACCEPT, HeaderMap, HeaderValue};

pub use crate::http::ForgeError;
use crate::http::{Body, ReadHttp};

pub struct EndOfLife {
    client: ReadHttp,
}

impl EndOfLife {
    pub fn new(eol_url: &str, ca_pem: Option<&[u8]>) -> Result<Self, ForgeError> {
        Ok(Self {
            client: ReadHttp::new(eol_url, ca_pem)?,
        })
    }
}

impl EolSource for EndOfLife {
    async fn product(&self, product: &str) -> Result<Vec<EolRelease>, String> {
        let ok = !product.is_empty()
            && product.len() <= 63
            && product
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !ok {
            return Err("not a product name".into());
        }
        let url = self
            .client
            .url(&format!("/api/v1/products/{product}"))
            .map_err(|_| "URL left the configured host".to_owned())?;
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        match self.client.get(url, headers, eol::MAX_BYTES).await {
            Ok(Body::Ok(bytes)) => eol::parse(&bytes).map_err(|e| e.to_string()),
            Ok(Body::NotFound) => Err("HTTP 404".into()),
            Ok(Body::TooLarge) => Err(eol::EolError::TooLarge.to_string()),
            Err(ForgeFailure::Unreachable(m) | ForgeFailure::Down(m)) => Err(m),
            Err(ForgeFailure::Forbidden) => Err("HTTP 403".into()),
            Err(ForgeFailure::Quota { .. }) => Err("rate limited".into()),
        }
    }
}
