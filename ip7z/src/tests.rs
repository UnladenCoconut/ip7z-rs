use std::{
    cell::{Cell, RefCell},
    error::Error,
    path::{Path, PathBuf},
};

use strum::IntoEnumIterator;
use tempfile::{TempDir, tempdir};
use windows_core::ComObjectInner;

use crate::{
    IArchive::{
        ArchiveExtractCallback, ArchiveOpenCallback, ArchiveUpdateCallback, AskMode,
        IArchiveExtractCallback, IArchiveOpenCallback, IArchiveUpdateCallback, IInArchive,
        IOutArchive, OpenStatus,
    },
    ICoder::MethodPropID,
    IProgress::Progress,
    IStream::{FileInStream, FileOutStream, IInStream, ISequentialOutStream},
    codecs::Codecs,
    ffi::{PROPID, Z7, Z7Formats},
    win_ffi::{BSTR, HRESULT, PROPVARIANT, VARTYPE},
};

static TRACING_INIT: std::sync::Once = std::sync::Once::new();
fn tracing_init() {
    TRACING_INIT.call_once(|| {
        tracing_subscriber::fmt()
            .with_writer(tracing_subscriber::fmt::TestWriter::new())
            .with_max_level(tracing::Level::TRACE)
            .with_span_events(tracing_subscriber::fmt::format::FmtSpan::FULL)
            .init();
    });
}

#[test]
fn check_codecs() -> Result<(), Box<dyn Error>> {
    unsafe {
        let z7 = Z7::new()?;
        let mut num: u32 = 0;
        HRESULT::from(z7.0.GetNumberOfMethods(&mut num as *mut _)).ok()?;
        println!("num coders: {}", num);

        let mut supported_codecs: Vec<Codecs> = Vec::new();
        let mut missing_encoders: Vec<Codecs> = Vec::new();
        let mut missing_decoders: Vec<Codecs> = Vec::new();

        for i in 0..num {
            let mut id = PROPVARIANT::default();
            z7.GetMethodProperty(i, MethodPropID::kID, &mut id);
            let id = u64::try_from(&id)?;
            let id = Codecs::try_from(id)
                .map_err(|e| format!("Unknown codec: {}", e))
                .unwrap();

            if id.supports_encoder() {
                let mut has_encoder = PROPVARIANT::default();
                z7.GetMethodProperty(i, MethodPropID::kEncoderIsAssigned, &mut has_encoder);
                let has_encoder = bool::try_from(&has_encoder).unwrap();
                if !has_encoder {
                    missing_encoders.push(id);
                }
            }

            let mut has_decoder = PROPVARIANT::default();
            z7.GetMethodProperty(i, MethodPropID::kDecoderIsAssigned, &mut has_decoder);
            let has_decoder = bool::try_from(&has_decoder).unwrap();
            if !has_decoder {
                missing_decoders.push(id);
            }

            supported_codecs.push(id);
        }

        let missing_codecs: Vec<_> = Codecs::iter()
            .filter(|x| !supported_codecs.contains(x))
            .collect();

        let mut missing = false;
        let mut err = String::new();

        if missing_codecs.len() != 0 {
            missing = true;
            err.push_str(format!("missing codecs: {:?}\n", missing_codecs).as_str());
        }
        if missing_encoders.len() != 0 {
            missing = true;
            err.push_str(format!("missing encoders for codecs: {:?}\n", missing_encoders).as_str());
        }
        if missing_decoders.len() != 0 {
            missing = true;
            err.push_str(format!("missing decoders for codecs: {:?}\n", missing_decoders).as_str());
        }

        if missing {
            panic!("{}", err);
        }

        Ok(())
    }
}

//use src directory for round trip testing of compression/decompression
const SRC_ARCHIVE: &'static str = "test-archive.7z";

#[test]
fn create_archive() -> Result<(), Box<dyn Error>> {
    tracing_init();
    _create_archive()?;
    Ok(())
}

fn _create_archive() -> Result<TempDir, Box<dyn Error>> {
    let z7 = Z7::new()?;

    let tmp_dir = tempdir()?;

    let add_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    println!("adding {} to archive", add_dir.display());

    let out_stream = FileOutStream::new(tmp_dir.path().join(SRC_ARCHIVE))?.into_object();
    let out_istream = out_stream.as_interface::<ISequentialOutStream>();
    let update_cbk = ArchiveUpdateCallback::from_folder(add_dir)?;
    let items = update_cbk.items.len();

    let out_archive = z7.CreateInterface::<IOutArchive>(Z7Formats::Z7.handler_clsid())?;

    unsafe {
        out_archive.UpdateItems(
            out_istream,
            items as u32,
            update_cbk
                .into_object()
                .as_interface::<IArchiveUpdateCallback>(),
        );
    }

    Ok(tmp_dir)
}

#[test]
fn extract_archive() -> Result<(), Box<dyn Error>> {
    tracing_init();
    let z7 = Z7::new()?;

    let extract_tmp_dir = _create_archive()?;

    unsafe {
        let in_archive = z7.CreateInterface::<IInArchive>(Z7Formats::Z7.handler_clsid())?;

        let _value: PROPVARIANT = PROPVARIANT::default();

        //TODO GetArchiveProperty instead?
        //in_archive.GetProperty(0, HandlerPropID::kClassID, &mut value).ok()?;

        let fname = PathBuf::from(extract_tmp_dir.path().join(SRC_ARCHIVE));
        let in_fstream = FileInStream::new(&fname).unwrap().into_object();

        let mut nprop: u32 = u32::MAX;
        in_archive.GetNumberOfProperties(&mut nprop);
        for i in 0..nprop {
            let mut name = BSTR::default();
            let mut prop_id = PROPID::default();
            let mut var_type = VARTYPE::default();
            in_archive
                .GetPropertyInfo(i, &mut name, &mut prop_id, &mut var_type)
                .ok()?;
        }

        let open_cbk = ArchiveOpenCallback {
            status: Cell::new(OpenStatus::default()),
        }
        .into_object();
        let max_check_start_pos = 0;

        let open_archive = in_archive.Open(
            in_fstream.as_interface::<IInStream>(),
            &max_check_start_pos,
            open_cbk.as_interface::<IArchiveOpenCallback>(),
        )?;

        let mut nitems: u32 = 0;
        open_archive.GetNumberOfItems(&mut nitems).ok()?;
        assert!(nitems > 0);

        //TODO IArchive:new called a lot
        open_archive.into_iter().for_each(|i| {
            let _i = i.unwrap();
            //println!("{}",i.path.display());
        });

        println!("extract...");

        //extract all
        let to_extract: Vec<u32> = (0..nitems).collect();
        let progress = Progress::default().into_object();
        let ca_extract_callback = ArchiveExtractCallback {
            in_archive: open_archive,
            progress: progress,
            current_stream: RefCell::new(None),
            dest_dir: PathBuf::from("./tmp"),
        }
        .into_object();
        let extract_callback = ca_extract_callback.as_interface::<IArchiveExtractCallback>(); //TODO converting option -> HRESULT
        //we get STG_E_INVALIDFUNCTION...
        ca_extract_callback
            .in_archive
            .Extract(
                to_extract.as_ptr(),
                to_extract.len() as u32,
                AskMode::Extract,
                extract_callback,
            )
            .ok()?; //TODO Error: HRESULT(-2147467259) not 0x8...
    }
    Ok(())
}
