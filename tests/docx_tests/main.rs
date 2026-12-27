//! Tests of the DOCX backend, by area. Helpers for reading the files are in `common::docx`.

#[path = "../common/mod.rs"]
pub mod common;

#[cfg(feature = "docx")]
mod blocks;
#[cfg(feature = "docx")]
mod books;
#[cfg(feature = "docx")]
mod contents;
#[cfg(feature = "docx")]
mod files;
#[cfg(feature = "docx")]
mod links;
#[cfg(feature = "docx")]
mod lists;
#[cfg(feature = "docx")]
mod tables_and_images;
#[cfg(feature = "docx")]
mod title_pages;
