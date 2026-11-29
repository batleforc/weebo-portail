//! RFC 0008 §6.3 against a recorded endoflife.date (`testkit::eol`): the
//! answer is read once and then conditionally; threat T8: a `2.x` schema,
//! a giant, invalid, redirected or failing answer gives no data, and so a
//! `runtime-eol` « inconnu », never a guess.

use catalog_adapters_outbound::eol::EndOfLife;
use catalog_application::technologies::EolSource;
use testkit::eol::RecordedEol;

#[tokio::test]
async fn the_recorded_answer_is_read_then_revalidated() {
    let source = RecordedEol::start().await;
    let eol = EndOfLife::new(&source.url, None).unwrap();
    let r = eol.product("rust").await.unwrap();
    assert!(r.iter().any(|c| c.name == "1.84" && c.is_eol));
    // 304: the cached answer.
    assert_eq!(eol.product("rust").await.unwrap(), r);
    assert_eq!(
        source.seen(),
        ["/api/v1/products/rust", "/api/v1/products/rust"]
    );
}

/// T8: each lie or failure is an error, carried as a short cause.
#[tokio::test]
async fn a_lying_source_gives_no_data() {
    let source = RecordedEol::start().await;
    let eol = EndOfLife::new(&source.url, None).unwrap();
    for (product, cause) in [
        ("python", "schema_version \"2.0.0\" is not 1.x"),
        ("go", "answer larger than 524288 bytes"),
        ("ruby", "unexpected answer"),
        ("php", "HTTP 302"),
        ("down", "HTTP 503"),
        ("deno", "HTTP 404"),
    ] {
        assert_eq!(eol.product(product).await.unwrap_err(), cause, "{product}");
    }
    // Never a path built from something else than a product name.
    assert!(eol.product("../admin").await.is_err());
    assert!(eol.product("rust?x=1").await.is_err());
    assert!(
        !source
            .seen()
            .iter()
            .any(|p| p.contains("admin") || p.contains('?'))
    );
    assert!(!source.seen().iter().any(|p| p.contains("127.0.0.1:9")));
}
