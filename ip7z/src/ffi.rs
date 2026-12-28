use std::{error::Error, ffi::c_void};

use strum_macros::{Display, EnumIter};
use windows_core::{GUID, IUnknown, Interface, interface};

use tracing::instrument;
use widestring::WideChar;

use crate::IArchive::HandlerPropID;
use crate::ICoder::MethodPropID;
use crate::win_ffi::{HRESULT, HrResult, PROPVARIANT};

pub type PROPID = u32;

//7zip typedefs stuff e.g. ULONG to u32 on linux so it matches window's definitions for unsigned long and not 64-bit

//TODO remove this reexport.
#[allow(non_camel_case_types)]
pub type wchar = WideChar;

/*
given e.g. in c++ ISequentialInStream * const *inStreams:
the rust equivalent is *mut*const ISequentialInStreams,
however use *const*const ISequentialInStreams so we dont need to use mut in calling code,
and also there isnt a use case for this pointer to change
TODO do this across all pointer FFI defs
*/

pub const fn handler_clsid(id: u8) -> GUID {
    //{23170F69-40C1-278A-1000-00 01 10 xx 00 00}
    GUID {
        data1: 0x23170F69,
        data2: 0x40C1,
        data3: 0x278A,
        data4: [0x10, 0x00, 0x00, 0x01, 0x10, id, 0x00, 0x00],
    }
}

#[repr(transparent)]
pub struct Z7(pub(crate) ip7z_sys::Z7);

impl Z7 {
    pub fn new() -> Result<Self, Box<dyn Error>> {
        Ok(Self(ip7z_sys::Z7::new()?))
    }

    #[instrument(skip(self))]
    pub fn CreateInterface<I: Interface>(&self, clsid: GUID) -> HrResult<I> {
        unsafe {
            let mut object: *mut c_void = std::ptr::null_mut();
            let r: HRESULT = (self.0.CreateObject)(
                &std::mem::transmute(clsid),
                &std::mem::transmute(I::IID),
                &mut object,
            )
            .into();
            if r.succeeded() {
                Ok(std::ptr::read(&object as *const *mut c_void as *mut I)) //do i need read_unaligned?
            } else {
                Err(r)
            }
        }
    }

    #[instrument(skip(self))]
    pub unsafe fn GetHandlerProperty(
        &self,
        propid: HandlerPropID,
        value: *mut PROPVARIANT,
    ) -> HRESULT {
        unsafe { (self.0.GetHandlerProperty)(propid as ip7z_sys::PROPID, value.cast()).into() }
    }

    #[instrument(skip(self))]
    pub unsafe fn GetHandlerProperty2(
        &self,
        index: u32,
        propid: HandlerPropID,
        value: &mut PROPVARIANT,
    ) -> HRESULT {
        unsafe {
            (self.0.GetHandlerProperty2)(
                index,
                propid as ip7z_sys::PROPID,
                value as *mut _ as *mut ip7z_sys::PROPVARIANT,
            )
            .into()
        }
    }

    #[instrument(skip(self))]
    pub unsafe fn GetMethodProperty(
        &self,
        codec_index: u32,
        propid: MethodPropID,
        value: &mut PROPVARIANT,
    ) -> HRESULT {
        unsafe {
            (self.0.GetMethodProperty)(
                codec_index,
                propid as ip7z_sys::PROPID,
                value as *mut _ as *mut ip7z_sys::PROPVARIANT,
            )
            .into()
        }
    }
}

//for {23170F69-40C1-278A-0000-00yy00xx0000}
#[repr(u8)]
pub enum Z7IGroups {
    IProgress = 0,
    IFolderArchive = 1,
    IStream = 3,
    ICoder = 4,
    IPassword = 5,
    IArchive = 6,
    IFolder = 8,
    IFolderManager = 9,
}

impl Z7IGroups {
    pub const fn iface_iid(self, id_x: u8) -> GUID {
        GUID {
            data1: 0x23170F69,
            data2: 0x40C1,
            data3: 0x278A,
            data4: [0x00, 0x00, 0x00, self as u8, 0x00, id_x, 0x00, 0x00],
        }
    }
}

//{23170F69-40C1-278A-1000-000110xx0000}

#[derive(EnumIter, Clone, Copy, Debug, Display)]
#[repr(u8)]
pub enum Z7Formats {
    Zip = 0x01,
    BZip2 = 0x02,
    Rar = 0x03,
    Arj = 0x04,
    Z = 0x05,
    Lzh = 0x06,
    Z7 = 0x07,
    Cab = 0x08,
    Nsis = 0x09,
    Lzma = 0x0A,
    Lzma86 = 0x0B,
    Xz = 0x0C,
    Ppmd = 0x0D,
    Zstd = 0x0E,
    LVM = 0xBF,
    AVB = 0xC0,
    LP = 0xC1,
    Sparse = 0xC2,
    APFS = 0xC3,
    Vhdx = 0xC4,
    Base64 = 0xC5,
    COFF = 0xC6,
    Ext = 0xC7,
    VMDK = 0xC8,
    VDI = 0xC9,
    Qcow = 0xCA,
    GPT = 0xCB,
    Rar5 = 0xCC,
    IHex = 0xCD,
    Hxs = 0xCE,
    TE = 0xCF,
    UEFIc = 0xD0,
    UEFIs = 0xD1,
    SquashFS = 0xD2,
    CramFS = 0xD3,
    APM = 0xD4,
    Mslz = 0xD5,
    Flv = 0xD6,
    Swf = 0xD7,
    Swfc = 0xD8,
    Ntfs = 0xD9,
    Fat = 0xDA,
    Mbr = 0xDB,
    Vhd = 0xDC,
    Pe = 0xDD,
    Elf = 0xDE,
    MachO = 0xDF,
    Udf = 0xE0,
    Xar = 0xE1,
    Mub = 0xE2,
    Hfs = 0xE3,
    Dmg = 0xE4,
    Compound = 0xE5,
    Wim = 0xE6,
    Iso = 0xE7,
    Chm = 0xE9,
    Split = 0xEA,
    Rpm = 0xEB,
    Deb = 0xEC,
    Cpio = 0xED,
    Tar = 0xEE,
    GZip = 0xEF,
}

impl Z7Formats {
    const fn format_clsid(group: u16, id: u8) -> GUID {
        //{23170F69-40C1-278A-1000-00 01 10 xx 00 00}
        GUID {
            data1: 0x23170F69,
            data2: 0x40C1,
            data3: group,
            data4: [0x10, 0x00, 0x00, 0x01, 0x10, id, 0x00, 0x00],
        }
    }

    pub const fn handler_clsid(self) -> GUID {
        Self::format_clsid(0x278A, self as u8)
    }
    pub const fn decoder_clsid(self) -> GUID {
        Self::format_clsid(0x2790, self as u8)
    }
    pub const fn encoder_clsid(self) -> GUID {
        Self::format_clsid(0x2791, self as u8)
    }
    pub const fn hasher_clsid(self) -> GUID {
        Self::format_clsid(0x2792, self as u8)
    }
}

#[interface(Z7IGroups::ICoder.iface_iid(0xC0))]
pub unsafe trait IHasher: IUnknown {
    fn Init(&self);
    fn Update(&self, data: *const c_void, size: u32);
    fn Final(&self, digest: u8);
    fn GetDigestSize(&self) -> u32;
}

#[interface(Z7IGroups::ICoder.iface_iid(0xC1))]
pub unsafe trait IHashers: IUnknown {
    fn GetNumHashers(&self) -> u32;
    fn GetHasherProp(&self, index: u32, propid: PROPID, value: *mut PROPVARIANT) -> HRESULT;
    fn CreateHasher(&self, index: u32, hasher: *mut IHasher) -> HRESULT;
}
