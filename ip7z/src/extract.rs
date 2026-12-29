use std::{error::Error, path::Path, sync::Mutex};

use windows_core::ComObjectInner;

use crate::com::{
    archive::{
        ArchiveExtractCallback, ArchiveOpenCallback, AskMode, IArchiveExtractCallback,
        IArchiveOpenCallback, IInArchive, OpenStatus,
    },
    ffi::{Z7, Z7Formats},
    progress::ProgressFn,
    stream::{FileInStream, IInStream},
};

/// Extracts every item in `archive` into `dest`, creating `dest` if needed.
pub fn extract(
    archive: impl AsRef<Path>,
    dest: impl AsRef<Path>,
    format: Z7Formats,
    on_progress: Option<ProgressFn>,
) -> Result<(), Box<dyn Error>> {
    let z7 = Z7::new()?;
    let in_archive = z7.CreateInterface::<IInArchive>(format.handler_clsid())?;

    let stream = FileInStream::new(archive.as_ref())?.into_object();
    let open_callback = ArchiveOpenCallback {
        status: Mutex::new(OpenStatus::default()),
    }
    .into_object();
    let opened = in_archive.Open(
        stream.as_interface::<IInStream>(),
        &0,
        open_callback.as_interface::<IArchiveOpenCallback>(),
    )?;

    let mut count = 0;
    opened.GetNumberOfItems(&mut count).ok()?;
    let items: Vec<u32> = (0..count).collect();

    std::fs::create_dir_all(&dest)?;
    let callback = ArchiveExtractCallback::new(&opened, dest, on_progress)?.into_object();
    unsafe {
        opened
            .Extract(
                items.as_ptr(),
                count,
                AskMode::Extract,
                callback.as_interface::<IArchiveExtractCallback>(),
            )
            .ok()?;
    }

    Ok(())
}