//! `portal` (RFC 0007 §6.3). Only `portal dump-spec` exists before lot 1.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["dump-spec"] => match portal_http::openapi_spec().to_pretty_json() {
            Ok(json) => {
                println!("{json}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("serializing the OpenAPI spec: {e}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("usage: portal dump-spec");
            ExitCode::from(2)
        }
    }
}
