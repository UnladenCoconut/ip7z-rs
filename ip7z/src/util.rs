// atrtibute conversion functions, see reference imlementations in
//ip7z-sys/7zip/CPP/Windows/FileFind.cpp

pub(crate) mod FileAttributes {
    use bitflags::bitflags;
    use std::fs::Metadata;
    #[cfg(unix)]
    use std::io;
    use std::path::Path;
    #[cfg(unix)]
    use std::time::SystemTime;

    bitflags! {

        #[derive(Debug, Clone, Copy)]
        pub struct Win32FileAttributes: u32 {
            const READONLY              = 0x1;
            const HIDDEN                = 0x2;
            const SYSTEM                = 0x4;
            const DIRECTORY             = 0x10;
            const ARCHIVE               = 0x20;
            const DEVICE                = 0x40;
            const NORMAL                = 0x80;
            const TEMPORARY             = 0x100;
            const SPARSE_FILE           = 0x200;
            const REPARSE_POINT         = 0x400;
            const COMPRESSED            = 0x800;
            const OFFLINE               = 0x1000;
            const NOT_CONTENT_INDEXED   = 0x2000;
            const ENCRYPTED             = 0x4000;
            const UNIX_EXTENSION        = 0x8000;
        }
    }

    const S_IFMT: u32 = 0o170000;
    const S_IFDIR: u32 = 0o040000;
    fn S_ISTYPE(mode: u32, mask: u32) -> bool {
        (mode & S_IFMT) == mask
    }
    fn S_ISDIR(mode: u32) -> bool {
        S_ISTYPE(mode, S_IFDIR)
    }

    fn posix_mode_to_win_attrib(mode: u32) -> u32 {
        let mut attrib: u32 = if S_ISDIR(mode) {
            Win32FileAttributes::DIRECTORY.bits()
        } else {
            Win32FileAttributes::ARCHIVE.bits()
        };
        if (mode & 0o222) == 0 {
            attrib |= Win32FileAttributes::READONLY.bits()
        }
        attrib |= Win32FileAttributes::UNIX_EXTENSION.bits();
        attrib |= (mode & 0xFFFF) << 16;
        attrib
    }

    const MY_LIN_S_IFDIR: u32 = 0o040000;
    const MY_LIN_S_IFREG: u32 = 0o100000;

    //ip7z-sys/7zip/CPP/Windows/FileFind.cpp:1104
    fn win_attrib_to_posix_mode(attrib: u32) -> u32 {
        let mut mode: u32 = if (attrib & Win32FileAttributes::DIRECTORY.bits()) != 0 {
            MY_LIN_S_IFDIR
        } else {
            MY_LIN_S_IFREG
        };
        mode |= if ((attrib & Win32FileAttributes::READONLY.bits()) != 0)
            && ((attrib & Win32FileAttributes::DIRECTORY.bits()) == 0)
        {
            0o555
        } else {
            0o777
        };
        mode
    }

    #[cfg(unix)]
    pub(crate) fn posix_mode(metadata: &Metadata) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode()
    }

    #[cfg(unix)]
    pub(crate) fn windows_attrib(metadata: &Metadata) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        posix_mode_to_win_attrib(metadata.permissions().mode())
    }

    #[cfg(windows)]
    pub(crate) fn posix_mode(metadata: &Metadata) -> u32 {
        use std::os::windows::fs::MetadataExt;
        win_attrib_to_posix_mode(metadata.file_attributes())
    }

    #[cfg(windows)]
    pub(crate) fn windows_attrib(metadata: &Metadata) -> u32 {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes()
    }

    //use creation time on windows, ctime on unix/macos
    //see ip7z-sys/7zip/CPP/Windows/FileFind.cpp, CFileInfoBase::CTime assignments
    #[cfg(windows)]
    pub(crate) fn z7_ctime(metadata: &Metadata) -> io::Result<SystemTime> {
        m.created()
    }

    #[cfg(unix)]
    pub(crate) fn z7_ctime(metadata: &Metadata) -> io::Result<SystemTime> {
        use std::{
            os::unix::fs::MetadataExt,
            time::{Duration, UNIX_EPOCH},
        };
        Ok(UNIX_EPOCH + Duration::new(metadata.ctime() as u64, metadata.ctime_nsec() as u32))
    }
}
