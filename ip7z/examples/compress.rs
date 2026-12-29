use std::{error::Error, ops::ControlFlow, path::Path};

use indicatif::{ProgressBar, ProgressStyle};
use ip7z::Z7Formats;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [source, archive] = args.as_slice() else {
        return Err("usage: compress <source> <archive>".into());
    };

    let format = match Path::new(archive).extension().and_then(|e| e.to_str()) {
        Some("7z") => Z7Formats::Z7,
        Some("zip") => Z7Formats::Zip,
        Some("wim") => Z7Formats::Wim,
        _ => return Err("expected a .7z, .zip or .wim file".into()),
    };

    let bar = ProgressBar::new(0).with_style(ProgressStyle::with_template(
        "{bar:40} {bytes}/{total_bytes} ({bytes_per_sec}, eta {eta})",
    )?);

    let b = bar.clone();
    ip7z::compress(
        source,
        archive,
        format,
        Some(Box::new(move |p| {
            b.set_length(p.total);
            b.set_position(p.completed);
            ControlFlow::Continue(())
        })),
    )?;

    bar.finish();
    Ok(())
}