//// needed types for FFI with 7zip, adapted from winsafe.
mod bstr;
mod filetime;
/// winsafe crate cant be used directly due to extensive FFI to win32 libs, breaking linux compatibility.
mod hresult;
mod propvalue;
mod propvariant;

pub use bstr::*;
pub use filetime::*;
pub use hresult::*;
pub use propvalue::*;
pub use propvariant::*;
