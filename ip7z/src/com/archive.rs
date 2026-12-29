use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::try_hr;

use super::ffi::{PROPID, Z7IGroups, wchar};
use super::propid::Z7PropIDs;
#[cfg(unix)]
use super::util::FileAttributes::PosixMode;
#[cfg(windows)]
use super::util::FileAttributes::Win32FileAttributes;
use super::util::FileAttributes::{self, ItemAttribs, z7_ctime};
use super::win_ffi::{BSTR, HRESULT, HrResult, PROPVARIANT, PropValue, VARTYPE};

use super::stream::*;
use super::{FFIError, FFIResult, progress::*};
use bitflags::bitflags;
use filetime::FileTime;
use num_enum::TryFromPrimitive;

use tracing::{error, instrument, trace};
use walkdir::WalkDir;
use windows_core::{ComObject, ComObjectInner, IUnknown, InterfaceRef, implement, interface};

#[interface(Z7IGroups::IArchive.iface_iid(0x10))]
pub unsafe trait IArchiveOpenCallback: IUnknown {
    pub fn SetTotal(&self, files: *const u64, bytes: *const u64) -> HRESULT;
    pub fn SetCompleted(&self, files: *const u64, bytes: *const u64) -> HRESULT;
}

#[interface(Z7IGroups::IArchive.iface_iid(0x20))]
pub unsafe trait IArchiveExtractCallback: IProgress {
    pub fn GetStream(
        &self,
        index: u32,
        out_stream: *mut ISequentialOutStream,
        ask_extract_mode: i32,
    ) -> HRESULT;
    pub fn PrepareOperation(&self, ask_extract_mode: i32) -> HRESULT;
    pub fn SetOperationResult(&self, op_res: i32) -> HRESULT;
}

#[interface(Z7IGroups::IArchive.iface_iid(0x22))]
pub unsafe trait IArchiveExtractCallbackMessage: IUnknown {
    pub fn ReportExtractResult(&self, index_type: u32, index: u32, op_res: i32) -> HRESULT;
}

#[interface(Z7IGroups::IArchive.iface_iid(0x30))]
pub unsafe trait IArchiveOpenVolumeCallback: IUnknown {
    pub fn GetProperty(&self, prop_id: PROPID, value: *mut PROPVARIANT) -> HRESULT;
    pub fn GetStream(&self, name: *const wchar, stream: *mut IInStream) -> HRESULT;
}

#[interface(Z7IGroups::IArchive.iface_iid(0x40))]
pub unsafe trait IInArchiveGetStream: IUnknown {
    pub fn GetStream(&self, index: u32, stream: *mut IInStream) -> HRESULT;
}

#[interface(Z7IGroups::IArchive.iface_iid(0x50))]
pub unsafe trait IArchiveOpenSetSubArchiveName: IUnknown {
    pub fn SetSubArchiveName(&self, name: *const wchar) -> HRESULT;
}

#[interface(Z7IGroups::IArchive.iface_iid(0x60))]
pub unsafe trait IInArchive: IUnknown {
    fn _Open(
        &self,
        stream: InterfaceRef<IInStream>,
        max_check_start_pos: *const u64,
        open_callback: InterfaceRef<IArchiveOpenCallback>,
    ) -> HRESULT;
    fn _Close(&self) -> HRESULT;
    pub fn GetNumberOfItems(&self, num_items: *mut u32) -> HRESULT;
    pub fn GetProperty(&self, index: u32, propid: Z7PropIDs, value: *mut PROPVARIANT) -> HRESULT;
    pub fn Extract(
        &self,
        indicies: *const u32,
        num_items: u32,
        test_mode: AskMode,
        extract_callback: InterfaceRef<IArchiveExtractCallback>,
    ) -> HRESULT;
    pub fn GetArchiveProperty(&self, prop_id: PROPID, value: *mut PROPVARIANT) -> HRESULT;
    pub fn GetNumberOfProperties(&self, num_props: *mut u32) -> HRESULT;
    pub fn GetPropertyInfo(
        &self,
        index: u32,
        name: *mut BSTR,
        prop_id: *mut PROPID,
        var_type: *mut VARTYPE,
    ) -> HRESULT;
    pub fn GetNumberOfArchiveProperties(&self, num_props: *mut u32) -> HRESULT;
    pub fn GetArchivePropertyInfo(
        &self,
        index: u32,
        name: *mut BSTR,
        prop_id: *mut PROPID,
        var_type: *mut VARTYPE,
    ) -> HRESULT;
}

// #[interface(Z7IGroups::IArchive.iface_guid(0x70))]
// #[interface(Z7IGroups::IArchive.iface_guid(0x71))]

#[interface(Z7IGroups::IArchive.iface_iid(0x61))]
pub unsafe trait IArchiveOpenSeq: IUnknown {
    pub fn OpenSeq(&self, stream: InterfaceRef<ISequentialInStream>) -> HRESULT;
}

//is this deprecated for v2?
#[interface(Z7IGroups::IArchive.iface_iid(0x80))]
pub unsafe trait IArchiveUpdateCallback: IProgress {
    pub fn GetUpdateItemInfo(
        &self,
        index: u32,
        new_data: *mut i32,
        new_props: *mut i32,
        index_in_archive: *mut u32,
    ) -> HRESULT;
    pub fn GetProperty(&self, index: u32, prop_id: PROPID, value: *mut PROPVARIANT) -> HRESULT;
    pub fn GetStream(&self, index: u32, in_stream: *mut ISequentialInStream) -> HRESULT;
    pub fn SetOperationResult(&self, op_res: i32) -> HRESULT;
}

#[interface(Z7IGroups::IArchive.iface_iid(0x82))]
pub unsafe trait IArchiveUpdateCallback2: IProgress {
    pub fn GetVolumeSize(&self, index: u32, size: *mut u64) -> HRESULT;
    pub fn GetVolumeStream(&self, index: u32, volume_stream: *mut ISequentialOutStream) -> HRESULT;
}

#[interface(Z7IGroups::IArchive.iface_iid(0x83))]
pub unsafe trait IArchiveUpdateCallbackFile: IArchiveUpdateCallback {
    pub fn GetStream2(
        &self,
        index: u32,
        in_stream: *mut ISequentialInStream,
        notify_op: UpdateNotifyOp,
    ) -> HRESULT;
    pub fn ReportOperation(
        &self,
        index_type: u32,
        index: u32,
        notify_op: UpdateNotifyOp,
    ) -> HRESULT;
}

#[interface(Z7IGroups::IArchive.iface_iid(0x84))]
pub unsafe trait IArchiveGetDiskProperty: IUnknown {
    pub fn GetDiskProperty(&self, index: u32, prop_id: PROPID, value: *mut PROPVARIANT) -> HRESULT;
}

#[interface(Z7IGroups::IArchive.iface_iid(0xA0))]
pub unsafe trait IOutArchive: IUnknown {
    pub fn UpdateItems(
        &self,
        out_stream: InterfaceRef<ISequentialOutStream>,
        num_items: u32,
        update_callback: InterfaceRef<IArchiveUpdateCallback>,
    ) -> HRESULT;
    pub fn GetFileTimeType(&self, time_type: *mut FileTimeType) -> HRESULT;
}

#[interface(Z7IGroups::IArchive.iface_iid(0x03))]
pub unsafe trait ISetProperties: IUnknown {
    pub fn SetProperties(
        &self,
        names: *const *const wchar,
        values: *const PROPVARIANT,
        num_props: u32,
    ) -> HRESULT;
}

#[interface(Z7IGroups::IArchive.iface_iid(0x04))]
pub unsafe trait IArchiveKeepModeForNextOpen: IUnknown {
    pub fn KeepModeForNextOpen(&self) -> HRESULT;
}

#[interface(Z7IGroups::IArchive.iface_iid(0x05))]
pub unsafe trait IArchiveAllowTail: IUnknown {
    pub fn AllowTail(&self, allow_tail: i32) -> HRESULT;
}

#[interface(Z7IGroups::IArchive.iface_iid(0x09))]
pub unsafe trait IArchiveRequestMemoryUseCallback: IUnknown {
    pub fn RequestMemoryUse(
        &self,
        flags: u32,
        index_type: u32,
        index: u32,
        path: *const wchar,
        required_size: u64,
        allowed_size: *mut u64,
        answer_flags: *mut u32,
    ) -> HRESULT;
}

//TODO:
//cant use bitflags struct as not AbiTransferable
//allow use of typedef? or macro for reusing function defs

#[allow(non_snake_case)]
#[repr(u32)]
#[derive(Clone, Copy)]
pub enum FileTimeType {
    NotDefined = u32::MAX,
    Windows = 0,
    Unix,
    DOS,
    OneNs,
}

#[allow(non_camel_case_types)]
#[repr(u32)]
pub enum ArcInfoTimeFlags {
    kTime_Prec_Mask_bit_index = 0,
    kTime_Prec_Mask_num_bits = 26,

    kTime_Prec_Default_bit_index = 27,
    kTime_Prec_Default_num_bits = 5,
}

#[allow(non_camel_case_types)]
#[repr(u32)]
#[derive(Debug)]
pub enum HandlerPropID {
    kName = 0,        // VT_BSTR
    kClassID,         // binary GUID in VT_BSTR
    kExtension,       // VT_BSTR
    kAddExtension,    // VT_BSTR
    kUpdate,          // VT_BOOL
    kKeepName,        // VT_BOOL
    kSignature,       // binary in VT_BSTR
    kMultiSignature,  // binary in VT_BSTR
    kSignatureOffset, // VT_UI4
    kAltStreams,      // VT_BOOL
    kNtSecure,        // VT_BOOL
    kFlags,           // VT_UI4
    kTimeFlags,       // VT_UI4
}

#[allow(non_camel_case_types)]
#[derive(TryFromPrimitive, Debug)]
#[repr(i32)]
pub enum AskMode {
    Extract = 0,
    Test,
    Skip,
    ReadExternal,
}

#[allow(non_camel_case_types)]
#[derive(TryFromPrimitive, Debug)]
#[repr(i32)]
pub enum OperationResult {
    kOK = 0,
    kUnsupportedMethod,
    kDataError,
    kCRCError,
    kUnavailable,
    kUnexpectedEnd,
    kDataAfterEnd,
    kIsNotArc,
    kHeadersError,
    kWrongPassword,
}

#[allow(non_camel_case_types)]
#[repr(u32)]
pub enum EventIndexType {
    kNoIndex = 0,
    kInArcIndex,
    kBlockIndex,
    kOutArcIndex,
}

#[allow(non_camel_case_types)]
#[repr(u32)]
pub enum UpdateNotifyOp {
    kAdd = 0,
    kUpdate,
    kAnalyze,
    kReplicate,
    kRepack,
    kSkip,
    kDelete,
    kHeader,
    kHashRead,
    kInFileChanged,
}

//NUpdate::NOperationResult: kOK only

bitflags! {

    pub struct PropDataType: u32 {
        const kMask_ZeroEnd   = 1 << 4;
        // const UInt32 kMask_BigEndian = 1 << 5;
        const kMask_Utf       = 1 << 6;
        const kMask_Utf8  = Self::kMask_Utf.bits() | 0;
        const kMask_Utf16 = Self::kMask_Utf.bits() | 1;
        // const UInt32 kMask_Utf32 = kMask_Utf | 2;

        const kNotDefined = 0;
        const kRaw = 1;

        const kUtf8z  = Self::kMask_Utf8.bits()  | Self::kMask_ZeroEnd.bits();
        const kUtf16z = Self::kMask_Utf16.bits() | Self::kMask_ZeroEnd.bits();
    }



    //for IArchiveRequestMemoryUseCallback
    pub struct RequestMemoryUseFlags: u32 {
        const k_AllowedSize_WasForced    = 1 << 0;  // (*allowedSize) was forced by -mmemx or -smemx
        const k_DefaultLimit_Exceeded    = 1 << 1;  // default limit of archive format was exceeded
        const k_MLimit_Exceeded          = 1 << 2;  // -mmemx value was exceeded
        const k_SLimit_Exceeded          = 1 << 3;  // -smemx value was exceeded

        const k_NoErrorMessage           = 1 << 10; // do not show error message, and show only request
        const k_IsReport                 = 1 << 11; // only report is required, without user request

        const k_SkipArc_IsExpected       = 1 << 12; // NRequestMemoryAnswerFlags::k_SkipArc flag answer is expected
        const k_Report_SkipArc           = 1 << 13; // report about SkipArc operation
    }

    //for IArchiveRequestMemoryUseCallback
    pub struct RequestMemoryAnswerFlags: u32 {
        const k_Allow          = 1 << 0;  // allow further archive extraction
        const k_Stop           = 1 << 1;  // for exit (and return_code == E_ABORT is used)
        const k_SkipArc        = 1 << 2;  // skip current archive extraction

        const k_Limit_Exceeded  = 1 << 10;  // limit was exceeded
    }
}

#[derive(Default, Clone, Copy)]
pub struct OpenStatus {
    completed_bytes: u64,
    completed_files: u64,
    total_bytes: u64,
    total_files: u64,
}

//partially mirror implementation //7zip/CPP/7zip/UI/Client7z/Client7z.cpp for now
//TODO: reuse existing files from an opened archive and update
//TODO: i think we can query IOutArchive on opened IInArchive, i.e. use case for index_in_archive.
//then impl seperate IArchiveUpdateCallback for resuing an existing archive
#[implement(IArchiveUpdateCallback)]
pub struct ArchiveUpdateCallback {
    //root folder on disk to add files from
    pub root: PathBuf,
    //relative file paths to add to archive
    pub items: Vec<PathBuf>,
    pub progress: Progress,
}

impl ArchiveUpdateCallback {
    //TODO from single file?
    pub fn from_folder(path: impl AsRef<Path>, on_progress: Option<ProgressFn>) -> std::io::Result<Self> {
        let path = path.as_ref();
        if !path.is_dir() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotADirectory,
                "provided path is not a directory",
            ));
        };

        let mut items = Vec::<PathBuf>::new();
        for entry in WalkDir::new(path).min_depth(1) {
            //skip root folder
            let entry = entry?;
            let rel = entry.path().strip_prefix(path).unwrap();
            items.push(rel.to_path_buf());
        }

        Ok(Self {
            root: path.to_path_buf(),
            progress: Progress::new(on_progress),
            items: items,
        })
    }

    pub fn from_file(
        path: impl AsRef<Path>,
        on_progress: Option<ProgressFn>,
    ) -> std::io::Result<Self> {
        let path = path.as_ref();
        let name = path.file_name().filter(|_| path.is_file()).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "provided path is not a file")
        })?;

        Ok(Self {
            root: path.parent().unwrap_or(Path::new("")).to_path_buf(),
            items: vec![name.into()],
            progress: Progress::new(on_progress),
        })
    }

}

impl IProgress_Impl for ArchiveUpdateCallback_Impl {
    unsafe fn SetCompleted(&self, complete_value: *const u64) -> HRESULT {
        unsafe { self.progress.set_completed(complete_value) }
    }

    unsafe fn SetTotal(&self, total: u64) -> HRESULT {
        unsafe { self.progress.set_total(total) }
    }
}

impl IArchiveUpdateCallback_Impl for ArchiveUpdateCallback_Impl {
    unsafe fn GetUpdateItemInfo(
        &self,
        _index: u32,
        new_data: *mut i32,
        new_props: *mut i32,
        index_in_archive: *mut u32,
    ) -> HRESULT {
        unsafe {
            if !new_data.is_null() {
                new_data.write(1);
            }
            if !new_props.is_null() {
                new_props.write(1);
            }
            if !index_in_archive.is_null() {
                index_in_archive.write(u32::MAX); //i.e. -1
            }
        }

        HRESULT::S_OK
    }

    unsafe fn GetProperty(&self, index: u32, prop_id: PROPID, value: *mut PROPVARIANT) -> HRESULT {
        //possible properties:
        //search for CArchiveUpdateCallback::GetProperty

        //7zip/CPP/7zip/UI/Client7z/Client7z.cpp:680, will mirror this implementation here
        /*
        kpidIsAnti
        kpidPath
        kpidIsDir
        kpidSize
        kpidCTime
        kpidATime
        kpidMTime
        kpidAttrib (win attrib)
        kpidPosixAttrib
         */

        //larger subset (for more niche archives, TODO):
        //from 7zip/CPP/7zip/UI/Common/UpdateCallback.cpp:354
        /*
        kpidSymlink
        kpidHardLink
        kpidIsDir
        kpidPath
        kpidIsAltStream
        kpidSize
        kpidIsAnti
        kpidComment
        kpidShortName
        kpidCTime
        kpidATime
        kpidMTime
        kpidAttrib
        kpidPosixAttrib
        kpidDeviceMajor
        kpidDeviceMinor
        kpidUserId
        kpidGroupId
        kpidUser
        kpidGroup

         */

        //TODO we could be lazy and get  try_hr to map any error to E_FAIL?

        //TODO: rewrite this such that kpidProps types are coded somewhere

        let prop_id =
            try_hr!(Z7PropIDs::try_from_primitive(prop_id).map_err(|_| HRESULT::E_INVALIDARG));

        let item_pb = try_hr!(self.items.get(index as usize).ok_or(HRESULT::E_INVALIDARG));
        let disk_pb = self.root.as_path().join(item_pb);
        let disk_p = disk_pb.as_path();
        let item_metadata = try_hr!(std::fs::metadata(disk_p).map_err(|_| HRESULT::E_FAIL));

        unsafe {
            let pv = match prop_id {
                //anti item explanation:
                //https://sourceforge.net/p/sevenzip/discussion/45798/thread/0dbcc588/
                Z7PropIDs::kpidIsAnti => PropValue::Bool(false),
                Z7PropIDs::kpidPath => {
                    let item_ps =
                        try_hr!(item_pb.clone().into_string().map_err(|_| HRESULT::E_FAIL));
                    PropValue::String(item_ps)
                }
                Z7PropIDs::kpidIsDir => PropValue::Bool(disk_p.is_dir()),
                Z7PropIDs::kpidSize => PropValue::U64(item_metadata.len()),

                Z7PropIDs::kpidCTime => {
                    let ctime = try_hr!(z7_ctime(&item_metadata).map_err(|_| HRESULT::E_FAIL)); //TODO return VT_EMPTY
                    PropValue::FileTime(ctime.into())
                }
                Z7PropIDs::kpidATime => {
                    let atime = try_hr!(item_metadata.accessed());
                    PropValue::FileTime(atime.into())
                }
                Z7PropIDs::kpidMTime => {
                    let mtime = try_hr!(item_metadata.modified());
                    PropValue::FileTime(mtime.into())
                }
                Z7PropIDs::kpidAttrib => {
                    PropValue::U32(FileAttributes::windows_attrib(&item_metadata).into())
                }

                Z7PropIDs::kpidPosixAttrib => {
                    PropValue::U32(FileAttributes::posix_mode(&item_metadata).into())
                }

                _ => {
                    PropValue::Empty //TODO
                }
            };
            let pv: PROPVARIANT = try_hr!(pv.try_into());
            value.write(pv);
        }

        HRESULT::S_OK
    }

    unsafe fn GetStream(&self, index: u32, in_stream: *mut ISequentialInStream) -> HRESULT {
        let item_pb = try_hr!(self.items.get(index as usize).ok_or(HRESULT::E_FAIL));
        let file_pb = self.root.as_path().join(item_pb);
        let ifstream =
            try_hr!(FileInStream::new(&file_pb).map_err(|_| { HRESULT::E_FAIL })).into_object();
        unsafe {
            if !in_stream.is_null() {
                in_stream.write(ifstream.into_interface::<ISequentialInStream>());
                HRESULT::S_OK
            } else {
                HRESULT::E_INVALIDARG
            }
        }
    }

    unsafe fn SetOperationResult(&self, _op_res: i32) -> HRESULT {
        HRESULT::S_OK
    }
}

//TODO impl new for ArchiveOpenCallback
#[implement(IArchiveOpenCallback)]
pub struct ArchiveOpenCallback {
    //TODO: can also optionally implement ICryptoGetTextPassword
    pub status: Mutex<OpenStatus>,
}

impl IArchiveOpenCallback_Impl for ArchiveOpenCallback_Impl {
    #[instrument(skip(self))]
    unsafe fn SetTotal(&self, files: *const u64, bytes: *const u64) -> HRESULT {
        println!("IArchiveOpenCallback::SetTotal");
        unsafe {
            let mut status = self.status.lock().unwrap();
            if !bytes.is_null() {
                status.total_bytes = *bytes;
            }
            if !files.is_null() {
                status.total_files = *files;
            }
            HRESULT::S_OK
        }
    }

    #[instrument(skip(self))]
    unsafe fn SetCompleted(&self, files: *const u64, bytes: *const u64) -> HRESULT {
        println!("IArchiveOpenCallback::SetCompleted");
        unsafe {
            let mut status = self.status.lock().unwrap();
            if !bytes.is_null() {
                status.completed_bytes = *bytes;
            }
            if !files.is_null() {
                status.completed_files = *files;
            }
            HRESULT::S_OK
        }
    }
}

#[implement(IArchiveExtractCallback, IProgress)]
pub struct ArchiveExtractCallback {
    kpidpaths: Vec<Option<String>>,
    kpidisdirs: Option<Vec<bool>>,
    path_item_attribs: Vec<Option<ItemAttribs>>,

    pub progress: Progress,
    //TODO test for multithreading / if multiple streams can be opened at once
    pub current_stream: Mutex<Option<ComObject<FileOutStream>>>,
    pub dest_dir: PathBuf,
    pub empty_file_alias: String,
}

impl ArchiveExtractCallback {
    pub fn new(in_archive: &IInArchiveOpen, dest_dir: impl AsRef<Path>, on_progress: Option<ProgressFn>) -> HrResult<Self> {
        let mut kpidpaths: Vec<Option<String>> = Vec::new();
        let mut kpidisdirs: Option<Vec<bool>> = Some(Vec::new());
        let mut path_item_attribs: Vec<Option<ItemAttribs>> = Vec::new();

        //we cant reference IInArchiveOpen inside our struct as it is not send,
        //so query any properties we will need later.
        //also IInArchiveOpen::Extracts takes a ArchiveExtractCallback and its bad practice to have a circular dep

        let _empty_file_alias = String::from("NO_NAME");

        let mut count = 0u32;
        in_archive.GetNumberOfItems(&mut count).ok()?;

        let mut pv: PROPVARIANT;
        for i in 0..count {
            pv = PROPVARIANT::default();
            in_archive
                .GetProperty(i, Z7PropIDs::kpidPath, &mut pv as *mut _)
                .ok()?;
            let dest = if (&pv).is_empty() {
                None
            } else {
                Some(String::try_from(&pv)?)
            };
            kpidpaths.push(dest);

            pv = PROPVARIANT::default();
            in_archive
                .GetProperty(i, Z7PropIDs::kpidIsDir, &mut pv as *mut _)
                .ok()?;
            if !(&pv).is_empty() {
                assert!(
                    !kpidisdirs.is_none(),
                    "kpidIsDir was VT_EMPTY for previous item, expected this for all items"
                );
                let is_dir = bool::try_from(&pv)?;
                if let Some(kpidisdirs_vec) = &mut kpidisdirs {
                    kpidisdirs_vec.push(is_dir);
                }

                //see ip7z-sys/7zip/CPP/7zip/Archive/Tar/TarHandler.cpp:561
                //prefer kpidAttrib over kpidPosixAttrib
                //retrive attribs to set for folders/files later
                {
                    pv = PROPVARIANT::default();
                    unsafe {
                        in_archive
                            .GetProperty(i, Z7PropIDs::kpidAttrib, &mut pv as *mut _)
                            .ok()?;
                    }

                    if pv.is_empty() {
                        unsafe {
                            in_archive
                                .GetProperty(i, Z7PropIDs::kpidPosixAttrib, &mut pv as *mut _)
                                .ok()?;
                        }
                        if pv.is_empty() {
                            path_item_attribs.push(None);
                        } else {
                            path_item_attribs
                                .push(Some(ItemAttribs::Posix(u32::try_from(&pv)?.into())));
                        }
                    } else {
                        path_item_attribs
                            .push(Some(ItemAttribs::Windows(u32::try_from(&pv)?.into())));
                    }
                }
            } else {
                kpidisdirs = None;
                path_item_attribs.push(None);
            }
        }

        Ok(Self {
            dest_dir: dest_dir.as_ref().to_path_buf(),
            current_stream: Mutex::new(None),
            progress: Progress::new(on_progress),
            empty_file_alias: String::from("NO_NAME"),
            kpidisdirs: kpidisdirs,
            kpidpaths: kpidpaths,
            path_item_attribs: path_item_attribs,
        })
    }
}

impl IProgress_Impl for ArchiveExtractCallback_Impl {
    #[instrument(skip(self))]
    unsafe fn SetTotal(&self, total: u64) -> HRESULT {
        self.progress.set_total(total)
    }

    unsafe fn SetCompleted(&self, complete_value: *const u64) -> HRESULT {
        match unsafe { complete_value.as_ref() } {
            Some(&completed) => self.progress.set_completed(&completed),
            None => HRESULT::S_OK,
        }
    }
}

impl IArchiveExtractCallback_Impl for ArchiveExtractCallback_Impl {
    #[instrument(skip(self), name = "ArchiveExtractCallback::GetStream", ret)]

    //ip7z-sys/7zip/CPP/7zip/UI/Client7z/Client7z.cpp for reference implementation
    unsafe fn GetStream(
        &self,
        index: u32,
        out_stream: *mut ISequentialOutStream,
        ask_extract_mode: i32,
    ) -> HRESULT {
        let index = index as usize;

        let ask_extract_mode: AskMode = match AskMode::try_from_primitive(ask_extract_mode) {
            Err(_) => {
                error!("AskMode::try_from_primitive failed");
                return HRESULT::E_INVALIDARG;
            }
            Ok(v) => v,
        };

        tracing::trace!("ask mode: {:?}", ask_extract_mode);
        //file should always be closed via setoperationresult; TODO assert tests if needs multithreading.
        assert!(self.current_stream.lock().unwrap().is_none());

        match ask_extract_mode {
            AskMode::Extract => {
                let dest = self
                    .kpidpaths
                    .get(index)
                    .expect("index should exist within archive")
                    .as_deref()
                    .unwrap_or(&self.empty_file_alias);
                let dest = self.dest_dir.join(dest);

                if let Some(kpidisdirs) = &self.kpidisdirs {
                    let is_dir = *kpidisdirs
                        .get(index)
                        .expect("index should exist within archive");
                    if is_dir {
                        try_hr!(std::fs::create_dir_all(&dest));
                        //TODO com defines interfaces as nonnullable vtables so we have to cast to void pointer which isnt ideal
                        unsafe {
                            std::ptr::write(out_stream as *mut *mut (), std::ptr::null_mut());
                        }
                    } else {
                        let stream =
                            try_hr!(FileOutStream::new(&dest).map_err(|_| HRESULT::E_FAIL))
                                .into_object();
                        let iface: ISequentialOutStream = stream.to_interface();
                        *self.current_stream.lock().unwrap() = Some(stream);
                        unsafe {
                            std::ptr::write(out_stream, iface);
                        }
                    }

                    //set attributes for created files & folders
                    if let Some(attribs) = self
                        .path_item_attribs
                        .get(index)
                        .expect("index should exist within archive")
                    {
                        try_hr!(attribs.set_for_path(&dest));
                    }
                }

                return HRESULT::S_OK;
            }

            //TODO: looks like 7zip does check if the vtable pointer is null, need to test
            /* IArchive.h:


            IArchiveExtractCallback::GetStream()
            UInt32 index - index of item in Archive
            Int32 askExtractMode  (Extract::NAskMode)
                if (askMode != NExtract::NAskMode::kExtract)
                {
                then the callee doesn't write data to stream: (*outStream == NULL)
                }

            Out:
                (*outStream == NULL) - for directories
                (*outStream == NULL) - if link (hard link or symbolic link) was created
                if (*outStream == NULL && askMode == NExtract::NAskMode::kExtract)
                {
                    then the caller must skip extracting of that file.
                }

                */
            AskMode::Skip => {
                *self.current_stream.lock().unwrap() = None;
                unsafe { out_stream.write(std::mem::transmute(std::ptr::null_mut::<()>())) }
            }
            AskMode::Test => {
                *self.current_stream.lock().unwrap() = None;
                unsafe { out_stream.write(std::mem::transmute(std::ptr::null_mut::<()>())) }
            }
            AskMode::ReadExternal => {
                trace!("not impl");
                return HRESULT::E_NOTIMPL;
            }
        }

        HRESULT::S_OK
    }

    #[instrument(skip(self))]
    unsafe fn PrepareOperation(&self, _ask_extract_mode: i32) -> HRESULT {
        //TODO is ask mode the same as GetStream?
        //indicate here about to start op vs opening stream
        HRESULT::S_OK
    }

    #[instrument(skip(self), name = "ArchiveExtractCallback::SetOperationResult")]
    unsafe fn SetOperationResult(&self, op_res: i32) -> HRESULT {
        let op_res = match OperationResult::try_from_primitive(op_res) {
            Err(_) => return HRESULT::E_INVALIDARG,
            Ok(v) => v,
        };

        //TODO how do we report this back to the user to handle errors
        match op_res {
            _ => {}
        }

        *self.current_stream.lock().unwrap() = None;
        HRESULT::S_OK
    }
}

//////////////// rust wrapper code ////////////////

pub struct InArchiveItem {
    pub in_archive: IInArchive,
    pub index: u32,
}

impl InArchiveItem {
    pub fn new(in_archive: &IInArchive, index: u32) -> Result<Self, FFIError> {
        Ok(Self {
            in_archive: in_archive.clone(),
            index: index,
        })
    }
}

pub struct InArchiveItemIter {
    pub index: u32,
    pub count: u32,
    pub archive: IInArchive,
}

impl Iterator for InArchiveItemIter {
    type Item = FFIResult<InArchiveItem>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.count {
            return None;
        }
        let index = self.index;
        self.index += 1;
        Some(self.archive.get_item(index))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = (self.count - self.index) as usize;
        (remaining, Some(remaining))
    }
}

impl IInArchive {
    pub fn get_item(&self, index: u32) -> FFIResult<InArchiveItem> {
        InArchiveItem::new(self, index)
    }

    pub fn Open(
        self,
        stream: InterfaceRef<IInStream>,
        max_check_start_pos: *const u64,
        open_callback: InterfaceRef<IArchiveOpenCallback>,
    ) -> HrResult<IInArchiveOpen> {
        unsafe {
            self._Open(stream, max_check_start_pos, open_callback)
                .ok()?
        };
        Ok(IInArchiveOpen(self))
    }
}

///////////////////////////////////////////////////

//dont derive clone, need to construct a new underlying IInArchive and that is opened in 7zip
#[repr(transparent)]
pub struct IInArchiveOpen(IInArchive);

impl IInArchiveOpen {
    pub fn items(&self) -> HrResult<InArchiveItemIter> {
        let mut count = 0;
        unsafe { self.0.GetNumberOfItems(&mut count) }.ok()?;
        Ok(InArchiveItemIter {
            index: 0,
            count,
            archive: self.0.clone(),
        })
    }
}

impl Drop for IInArchiveOpen {
    fn drop(&mut self) {
        trace!("IInArchiveOpen::drop");
        if let Err(e) = unsafe { self.0._Close() }.ok() {
            error!("IInArchive::Close failed: {e}");
        }
    }
}

//forward all IInArchive functions except for open and close
impl IInArchiveOpen {
    pub fn inner(&self) -> &IInArchive {
        &self.0
    }

    pub fn GetNumberOfItems(&self, num_items: *mut u32) -> HRESULT {
        unsafe { self.0.GetNumberOfItems(num_items) }
    }

    pub fn GetProperty(&self, index: u32, propid: Z7PropIDs, value: *mut PROPVARIANT) -> HRESULT {
        unsafe { self.0.GetProperty(index, propid, value) }
    }

    pub fn Extract(
        &self,
        indicies: *const u32,
        num_items: u32,
        test_mode: AskMode,
        extract_callback: InterfaceRef<IArchiveExtractCallback>,
    ) -> HRESULT {
        unsafe {
            self.0
                .Extract(indicies, num_items, test_mode, extract_callback)
        }
    }

    pub fn GetArchiveProperty(&self, prop_id: PROPID, value: *mut PROPVARIANT) -> HRESULT {
        unsafe { self.0.GetArchiveProperty(prop_id, value) }
    }

    pub fn GetNumberOfProperties(&self, num_props: *mut u32) -> HRESULT {
        unsafe { self.0.GetNumberOfProperties(num_props) }
    }

    pub fn GetPropertyInfo(
        &self,
        index: u32,
        name: *mut BSTR,
        prop_id: *mut PROPID,
        var_type: *mut VARTYPE,
    ) -> HRESULT {
        unsafe { self.0.GetPropertyInfo(index, name, prop_id, var_type) }
    }

    pub fn GetNumberOfArchiveProperties(&self, num_props: *mut u32) -> HRESULT {
        unsafe { self.0.GetNumberOfArchiveProperties(num_props) }
    }

    pub fn GetArchivePropertyInfo(
        &self,
        index: u32,
        name: *mut BSTR,
        prop_id: *mut PROPID,
        var_type: *mut VARTYPE,
    ) -> HRESULT {
        unsafe {
            self.0
                .GetArchivePropertyInfo(index, name, prop_id, var_type)
        }
    }
}
