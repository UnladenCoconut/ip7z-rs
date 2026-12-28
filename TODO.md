### reference c++ implementation for interface classes
see ip7z-sys/7zip/CPP/7zip/UI/Client7z/Client7z.cpp

### handling panics across FFI boundary
a panic occuring over the FFI boundary is UB. use std::panic (catch_unwind & AssertUnwindSafe) to convert to HRESULT errors where neccesary?
or actually the process will just abort? so its fine? or need to specify panic = 'abort'?

### issues
file permissions not set (fail test) only if extracting on ntfs, (otherwise same default permissions for files and obscurely miss, test needs improving)

### misc

does 7zip's FILETIME use 1601 epoch on linux or not?

be careful of impl functions that use out pointers, use std::ptr::write to assign to them, otherwise will try to call drop on uninitialised memory, maybe we should use MaybeUninit here?

7zip ffi interface pointers dont take ownership and call release. use windows_core::Interface_Ref for this (which is transparent over e c_void pointer to the underlying vtable) to avoid memory leaks.

Z7PropId's - map each property to a type and have a generalised get

be able to mark interfaces or functions deprecated  
support for p7zip - extra codecs? or has p7zip been deprecated 

check PROPVARIANT drop (PropVariantClear)

worth looking at https://github.com/rikyoz/bit7z for structuring and tests

mingw and bsd builds fail for various reasons

using HRESULT/HRRESULT for anything other than ffi isnt helpful e.g. given TYPE_E_MISMATCH, what type was given?


tracing:
add debug for PROPVARIANT union fields
add proper names for all instrument macros, otherwise for fn's in an impl is just the fn name, e.g.:
```
impl IArchiveExtractCallback for ArchiveExtractCallback {
#[instrument(skip(self),name = "IArchiveExtractCallback::GetStream")]
```
