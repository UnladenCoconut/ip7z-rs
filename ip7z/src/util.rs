// atrtibute conversion functions, see reference imlementations in
//ip7z-sys/7zip/CPP/Windows/FileFind.cpp

pub(crate) mod FileAttributes {
    use bitflags::bitflags;
    use std::fs::Metadata;
    use std::io;

    use std::path::Path;
    use std::time::SystemTime;

    #[repr(transparent)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) struct PosixMode(u32);

    impl From<u32> for PosixMode {
        fn from(value: u32) -> Self {
            PosixMode(value)
        }
    }

    impl From<PosixMode> for u32 {
        fn from(value: PosixMode) -> Self {
            value.0
        }
    }

    bitflags! {

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) struct Win32FileAttributes: u32 {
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

    impl From<u32> for Win32FileAttributes {
        fn from(value: u32) -> Self {
            Win32FileAttributes::from_bits_retain(value)
        }
    }

    impl From<Win32FileAttributes> for u32 {
        fn from(value: Win32FileAttributes) -> Self {
            value.bits()
        }
    }

    #[derive(Debug, Clone, Copy)]
    pub(crate) enum ItemAttribs {
        Posix(PosixMode),
        Windows(Win32FileAttributes),
    }

    #[cfg(unix)]
    impl ItemAttribs {
        pub(crate) fn set_for_path(self, path: impl AsRef<Path>) -> io::Result<()> {
            let mode: PosixMode = match self {
                Self::Posix(mode) => mode,
                Self::Windows(attribs) => win_attrib_to_posix_mode(attribs),
            };
            set_path_posix_mode(path, mode)
        }
    }

    #[cfg(windows)]
    impl ItemAttribs {
        pub(crate) fn set_for_path(self, path: impl AsRef<Path>) -> io::Result<()> {
            use std::os::windows::ffi::OsStrExt;

            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn SetFileAttributesW(path: *const u16, attribs: u32) -> i32;
            }

            let attribs: Win32FileAttributes = match self {
                Self::Windows(attribs) => attribs,
                Self::Posix(mode) => posix_mode_to_win_attrib(mode),
            };
            let bits = attribs.bits() & 0x3FFF; // drop the packed unix mode

            // null-terminated UTF-16
            let wide: Vec<u16> = path.as_ref().as_os_str().encode_wide().chain([0]).collect();
            if unsafe { SetFileAttributesW(wide.as_ptr(), bits) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }

    #[cfg(windows)]
    pub(crate) fn set_path_win_attributes(
        path: impl AsRef<Path>,
        attribs: Win32FileAttributes,
    ) -> io::Result<()> {
        use std::os::windows::ffi::OsStrExt;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetFileAttributesW(path: *const u16, attribs: u32) -> i32;
        }

        // null-terminated UTF-16
        let wide: Vec<u16> = path.as_ref().as_os_str().encode_wide().chain([0]).collect();
        if unsafe { SetFileAttributesW(wide.as_ptr(), attribs.bits()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    #[cfg(unix)]
    pub(crate) fn set_path_posix_mode(path: impl AsRef<Path>, mode: PosixMode) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;

        let path = path.as_ref();
        let meta = std::fs::symlink_metadata(path)?;
        if meta.is_symlink() {
            return Ok(()); // chmod would change the link's target
        }

        let mut mode = mode.0 & 0o777; // drop the file type bits
        if meta.is_dir() {
            //see ip7z-sys/7zip/CPP/Windows/FileDir.cpp:1330
            // we still need to create files in it
            mode |= 0o700;
        }
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
    }

    const S_IFMT: u32 = 0o170000;
    const S_IFDIR: u32 = 0o040000;
    fn S_ISTYPE(mode: u32, mask: u32) -> bool {
        (mode & S_IFMT) == mask
    }
    fn S_ISDIR(mode: u32) -> bool {
        S_ISTYPE(mode, S_IFDIR)
    }

    fn posix_mode_to_win_attrib(mode: PosixMode) -> Win32FileAttributes {
        let mut attrib: u32 = if S_ISDIR(mode.0) {
            Win32FileAttributes::DIRECTORY.bits()
        } else {
            Win32FileAttributes::ARCHIVE.bits()
        };
        if (mode.0 & 0o222) == 0 {
            attrib |= Win32FileAttributes::READONLY.bits()
        }
        attrib |= Win32FileAttributes::UNIX_EXTENSION.bits();
        attrib |= (mode.0 & 0xFFFF) << 16;
        Win32FileAttributes::from_bits_retain(attrib)
    }

    const MY_LIN_S_IFDIR: u32 = 0o040000;
    const MY_LIN_S_IFREG: u32 = 0o100000;

    //ip7z-sys/7zip/CPP/Windows/FileFind.cpp:1104
    fn win_attrib_to_posix_mode(attrib: Win32FileAttributes) -> PosixMode {
        //archives made on unix keep the real mode in the high 16 bits
        if attrib.contains(Win32FileAttributes::UNIX_EXTENSION) {
            return PosixMode(attrib.bits() >> 16);
        }

        let mut mode: u32 = if (attrib.bits() & Win32FileAttributes::DIRECTORY.bits()) != 0 {
            MY_LIN_S_IFDIR
        } else {
            MY_LIN_S_IFREG
        };
        mode |= if ((attrib.bits() & Win32FileAttributes::READONLY.bits()) != 0)
            && ((attrib.bits() & Win32FileAttributes::DIRECTORY.bits()) == 0)
        {
            0o555
        } else {
            0o777
        };
        PosixMode(mode)
    }

    #[cfg(unix)]
    pub(crate) fn posix_mode(metadata: &Metadata) -> PosixMode {
        use std::os::unix::fs::PermissionsExt;
        PosixMode(metadata.permissions().mode())
    }

    #[cfg(unix)]
    pub(crate) fn windows_attrib(metadata: &Metadata) -> Win32FileAttributes {
        use std::os::unix::fs::PermissionsExt;
        posix_mode_to_win_attrib(PosixMode(metadata.permissions().mode()))
    }

    #[cfg(windows)]
    pub(crate) fn posix_mode(metadata: &Metadata) -> PosixMode {
        use std::os::windows::fs::MetadataExt;
        win_attrib_to_posix_mode(Win32FileAttributes::from_bits_retain(
            metadata.file_attributes(),
        ))
    }

    #[cfg(windows)]
    pub(crate) fn windows_attrib(metadata: &Metadata) -> Win32FileAttributes {
        use std::os::windows::fs::MetadataExt;
        Win32FileAttributes::from_bits_retain(metadata.file_attributes())
    }

    //use creation time on windows, ctime on unix/macos
    //see ip7z-sys/7zip/CPP/Windows/FileFind.cpp, CFileInfoBase::CTime assignments
    #[cfg(windows)]
    pub(crate) fn z7_ctime(metadata: &Metadata) -> io::Result<SystemTime> {
        metadata.created()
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
