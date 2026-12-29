use std::{
    collections::BTreeMap,
    error::Error,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
};

use strum::IntoEnumIterator;
use tempfile::{TempDir, tempdir};
use walkdir::{DirEntry, WalkDir};
use windows_core::ComObjectInner;

use super::{
    archive::{
        ArchiveExtractCallback, ArchiveOpenCallback, ArchiveUpdateCallback, AskMode,
        IArchiveExtractCallback, IArchiveOpenCallback, IArchiveUpdateCallback, IInArchive,
        IOutArchive, OpenStatus,
    },
    codecs::Codecs,
    coder::MethodPropID,
    ffi::{PROPID, Z7, Z7Formats},
    progress::Progress,
    stream::{FileInStream, FileOutStream, IInStream, ISequentialOutStream},
    util::FileAttributes,
    win_ffi::{BSTR, HRESULT, PROPVARIANT, VARTYPE},
};

static TRACING_INIT: std::sync::Once = std::sync::Once::new();
static ADD_DIR: LazyLock<PathBuf> =
    LazyLock::new(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));

fn tracing_init() {
    TRACING_INIT.call_once(|| {
        tracing_subscriber::fmt()
            .with_writer(tracing_subscriber::fmt::TestWriter::new())
            .with_max_level(tracing::Level::INFO)
            .with_span_events(tracing_subscriber::fmt::format::FmtSpan::FULL)
            .with_file(true)
            .with_line_number(true)
            .with_env_filter(tracing_subscriber::EnvFilter::new(
                "warn,[extract::open]=trace",
            ))
            .init();
    });
}

fn compare_dirs(a: impl AsRef<Path>, b: impl AsRef<Path>) -> Result<(), Box<dyn Error>> {
    let listing_lambda = |root: &Path,
                          de: Result<DirEntry, walkdir::Error>|
     -> Result<(PathBuf, DirEntry), Box<dyn Error>> {
        let de = de?;
        let x = de.path().strip_prefix(root)?.to_path_buf();
        Ok((x, de))
    };

    let a_listing = WalkDir::new(&a)
        .min_depth(1)
        .sort_by_file_name()
        .into_iter()
        .map(|de| listing_lambda(a.as_ref(), de))
        .collect::<Result<BTreeMap<PathBuf, DirEntry>, _>>()?;
    let b_listing = WalkDir::new(&b)
        .min_depth(1)
        .sort_by_file_name()
        .into_iter()
        .map(|de| listing_lambda(b.as_ref(), de))
        .collect::<Result<BTreeMap<PathBuf, DirEntry>, _>>()?;

    let only_a: Vec<_> = a_listing
        .keys()
        .filter(|p| !b_listing.contains_key(*p))
        .collect();
    let only_b: Vec<_> = b_listing
        .keys()
        .filter(|p| !a_listing.contains_key(*p))
        .collect();

    if only_a.len() != 0 || only_b.len() != 0 {
        eprintln!(
            "files in src({}) only:\n{only_a:#?}\n\
            files in target({}) only:\n{only_b:#?}",
            a.as_ref().display(),
            b.as_ref().display()
        );
        return Err("file entries not consistent".into());
    }

    //walk dirs/files and check binary contents and attributes match
    for (ai, bi) in std::iter::zip(a_listing, b_listing) {
        assert!(ai.0 == bi.0);
        let ma = std::fs::symlink_metadata(ai.1.path())?;
        let mb = std::fs::symlink_metadata(bi.1.path())?;

        assert_eq!(
            FileAttributes::posix_mode(&ma),
            FileAttributes::posix_mode(&mb),
            "posix mode differs: {} <=> {}",
            ai.1.path().display(),
            bi.1.path().display()
        );

        assert_eq!(
            FileAttributes::windows_attrib(&ma),
            FileAttributes::windows_attrib(&mb),
            "windows attributes differs: {} <=> {}",
            ai.0.display(),
            bi.1.path().display()
        );
    }

    Ok(())
}

#[test]
fn check_codecs() -> Result<(), Box<dyn Error>> {
    tracing_init();
    unsafe {
        let z7 = Z7::new()?;
        let mut num: u32 = 0;
        HRESULT::from(z7.0.GetNumberOfMethods(&mut num as *mut _)).ok()?;
        println!("num coders: {}", num);

        let mut supported_encoders: Vec<Codecs> = Vec::new();
        let mut supported_decoders: Vec<Codecs> = Vec::new();
        let mut missing_encoders: Vec<Codecs> = Vec::new();
        let mut missing_decoders: Vec<Codecs> = Vec::new();

        for i in 0..num {
            let mut id = PROPVARIANT::default();
            z7.GetMethodProperty(i, MethodPropID::kID, &mut id).ok()?;
            let id = u64::try_from(&id)?;
            let id = Codecs::try_from(id)
                .map_err(|e| format!("Unknown codec: {}", e))
                .unwrap();

            if id.supports_encoder() {
                let mut has_encoder = PROPVARIANT::default();
                z7.GetMethodProperty(i, MethodPropID::kEncoderIsAssigned, &mut has_encoder)
                    .ok()?;
                let has_encoder = bool::try_from(&has_encoder).unwrap();
                if !has_encoder {
                    missing_encoders.push(id);
                } else {
                    supported_encoders.push(id);
                }
            }

            let mut has_decoder = PROPVARIANT::default();
            z7.GetMethodProperty(i, MethodPropID::kDecoderIsAssigned, &mut has_decoder)
                .ok()?;
            let has_decoder = bool::try_from(&has_decoder).unwrap();
            if !has_decoder {
                missing_decoders.push(id);
            } else {
                supported_decoders.push(id);
            }
        }

        let missing_codecs: Vec<_> = Codecs::iter()
            .filter(|x| !supported_encoders.contains(x) && !supported_decoders.contains(x))
            .collect();

        let mut missing = false;
        let mut err = String::new();

        if missing_codecs.len() != 0 {
            missing = true;
            err.push_str(format!("missing codecs: {:?}\n", missing_codecs).as_str());
        }

        tracing::info!("supported encoders: {:?}", supported_encoders);
        tracing::info!("supported decoders: {:?}", supported_decoders);

        if missing {
            panic!("{}", err);
        }

        Ok(())
    }
}

//use src directory for round trip testing of compression/decompression
const SRC_ARCHIVE: &'static str = "test-archive.7z";

#[test]
fn archive_formats_round_trip() -> Result<(), Box<dyn Error>> {
    tracing_init();
    for format in
        Z7Formats::iter().filter(|x| matches!(x, Z7Formats::Zip | Z7Formats::Z7 | Z7Formats::Wim))
    //TODO: these formats are for encrypting single file/data stream only
    //Z7Formats::BZip2 |
    //Z7Formats::Xz |
    //Z7Formats::Tar |
    //Z7Formats::GZip

    //TODO: build a list of which formats are encoder/decoder only and provide i/o files for test cases
    {
        tracing::info!("format: {}", format);
        extract_archive(format)?;
    }
    Ok(())
}

fn create_archive(format: Z7Formats) -> Result<TempDir, Box<dyn Error>> {
    let z7 = Z7::new()?;

    let tmp_dir = tempdir()?;

    println!("adding {} to archive", ADD_DIR.display());

    let out_stream = FileOutStream::new(tmp_dir.path().join(SRC_ARCHIVE))?.into_object();
    let out_istream = out_stream.as_interface::<ISequentialOutStream>();
    let update_cbk = ArchiveUpdateCallback::from_folder(ADD_DIR.as_path(), None)?;
    let items = update_cbk.items.len();

    let out_archive = z7.CreateInterface::<IOutArchive>(format.handler_clsid())?;

    unsafe {
        out_archive
            .UpdateItems(
                out_istream,
                items as u32,
                update_cbk
                    .into_object()
                    .as_interface::<IArchiveUpdateCallback>(),
            )
            .ok()?;
    }

    Ok(tmp_dir)
}

fn extract_archive(format: Z7Formats) -> Result<(), Box<dyn Error>> {
    tracing_init();
    let z7 = Z7::new()?;

    let archive_tmp_dir = create_archive(format)?;
    let extract_tmp_dir = tempdir()?;

    unsafe {
        let in_archive = z7.CreateInterface::<IInArchive>(format.handler_clsid())?;

        let _value: PROPVARIANT = PROPVARIANT::default();

        //TODO GetArchiveProperty instead?
        //in_archive.GetProperty(0, HandlerPropID::kClassID, &mut value).ok()?;

        let fname = PathBuf::from(archive_tmp_dir.path().join(SRC_ARCHIVE));
        let in_fstream = FileInStream::new(&fname).unwrap().into_object();

        let mut nprop: u32 = u32::MAX;
        in_archive.GetNumberOfProperties(&mut nprop).ok()?;
        for i in 0..nprop {
            let mut name = BSTR::default();
            let mut prop_id = PROPID::default();
            let mut var_type = VARTYPE::default();
            in_archive
                .GetPropertyInfo(i, &mut name, &mut prop_id, &mut var_type)
                .ok()?;
        }

        let open_cbk = ArchiveOpenCallback {
            status: Mutex::new(OpenStatus::default()),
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

        println!("extract...");

        //extract all
        let to_extract: Vec<u32> = (0..nitems).collect();
        let progress = Progress::default().into_object();
        let ca_extract_callback =
            ArchiveExtractCallback::new(&open_archive, extract_tmp_dir.path(), None)?.into_object();
        let extract_callback = ca_extract_callback.as_interface::<IArchiveExtractCallback>(); //TODO converting option -> HRESULT
        //we get STG_E_INVALIDFUNCTION...
        open_archive
            .Extract(
                to_extract.as_ptr(),
                to_extract.len() as u32,
                AskMode::Extract,
                extract_callback,
            )
            .ok()?; //TODO Error: HRESULT(-2147467259) not 0x8...
    }

    compare_dirs(ADD_DIR.as_path(), extract_tmp_dir.path())?;
    Ok(())
}
