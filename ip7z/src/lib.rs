#![doc = include_str!("../../README.md")]
#![allow(non_snake_case)]

pub mod IArchive;
pub mod ICoder;
pub mod IFolder;
pub mod IPassword;
pub mod IProgress;
pub mod IStream;
pub(crate) mod ffi;
pub mod propid;

pub(crate) mod util;
pub(crate) mod win_ffi;

pub mod codecs;

#[cfg(test)]
mod tests;

use thiserror::Error;

use crate::win_ffi::{HRESULT, PROPVARIANTConversionError};
#[derive(Error, Debug)]
pub enum FFIError {
    #[error(transparent)]
    HResultError(#[from] HRESULT),
    #[error(transparent)]
    PropVariantConversionError(#[from] PROPVARIANTConversionError),
}

impl From<FFIError> for HRESULT {
    fn from(e: FFIError) -> Self {
        match e {
            FFIError::HResultError(hr) => hr,
            FFIError::PropVariantConversionError(_) => HRESULT::E_FAIL,
        }
    }
}

pub type FFIResult<T> = Result<T, FFIError>;
