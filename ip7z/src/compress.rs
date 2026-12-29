use std::{error::Error, path::Path};

use windows_core::ComObjectInner;

use crate::com::{
    archive::{ArchiveUpdateCallback, IArchiveUpdateCallback, IOutArchive},
    ffi::{Z7, Z7Formats},
    progress::ProgressFn,
    stream::{FileOutStream, ISequentialOutStream},
};

/// Compresses `source`, a file or a folder's contents, into a new archive.
/// Overwrites `archive` if it already exists.
pub fn compress(
    source: impl AsRef<Path>,
    archive: impl AsRef<Path>,
    format: Z7Formats,
    on_progress: Option<ProgressFn>,
) -> Result<(), Box<dyn Error>> {
    let source = source.as_ref();
    let callback = if source.is_dir() {
        ArchiveUpdateCallback::from_folder(source, on_progress)?
    } else {
        ArchiveUpdateCallback::from_file(source, on_progress)?
    };
    let count = callback.items.len() as u32;
    let callback = callback.into_object();

    let z7 = Z7::new()?;
    let out_archive = z7.CreateInterface::<IOutArchive>(format.handler_clsid())?;
    let stream = FileOutStream::new(archive)?.into_object();

    unsafe {
        out_archive
            .UpdateItems(
                stream.as_interface::<ISequentialOutStream>(),
                count,
                callback.as_interface::<IArchiveUpdateCallback>(),
            )
            .ok()?;
    }

    Ok(())
}