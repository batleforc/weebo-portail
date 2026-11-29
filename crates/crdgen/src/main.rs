//! Writes the CRDs of `catalog-api` into `--out <dir>` (`task recu`).
//! No CRD exists before lot 1: it only makes sure the directory is there.

use anyhow::{Context, bail};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let out = match (args.next().as_deref(), args.next(), args.next()) {
        (Some("--out"), Some(dir), None) => dir,
        _ => bail!("usage: crdgen --out <dir>"),
    };
    std::fs::create_dir_all(&out).with_context(|| format!("creating {out}"))?;
    Ok(())
}
