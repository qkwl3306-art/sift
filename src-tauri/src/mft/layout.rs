//! Parser for the documented windows-sys/SDK QUERY_FILE_LAYOUT_OUTPUT wire
//! format. Always use byte slices: the variable-length records need not have
//! Rust alignment, and offset bases change at each nesting level.
use super::{ResultMft, Stop::Fallback};
#[cfg(test)]
use super::check;
use std::ffi::OsString;
#[cfg(test)]
use std::{mem::{offset_of, size_of}, sync::atomic::AtomicBool};
#[cfg(test)]
use windows_sys::Win32::{
    Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT},
    System::Ioctl::{
        FILE_LAYOUT_ENTRY, FILE_LAYOUT_NAME_ENTRY, FILE_LAYOUT_NAME_ENTRY_DOS as DOS,
        FILE_LAYOUT_NAME_ENTRY_PRIMARY as PRIMARY, QUERY_FILE_LAYOUT_OUTPUT,
        QUERY_FILE_LAYOUT_SINGLE_INSTANCED, STREAM_LAYOUT_ENTRY,
        STREAM_LAYOUT_ENTRY_HAS_INFORMATION,
    },
};

#[cfg(test)]
const PAGE_HEADER: usize = size_of::<QUERY_FILE_LAYOUT_OUTPUT>();
#[cfg(test)]
const FILE_HEADER: usize = size_of::<FILE_LAYOUT_ENTRY>();
#[cfg(test)]
const NAME_HEADER: usize = offset_of!(FILE_LAYOUT_NAME_ENTRY, FileName);
#[cfg(test)]
const STREAM_HEADER: usize = offset_of!(STREAM_LAYOUT_ENTRY, StreamIdentifier);
#[cfg(test)]
const DATA_ATTRIBUTE: u32 = 0x80;
#[cfg(test)]
const FRN_INDEX: u64 = 0x0000_ffff_ffff_ffff;

pub(super) struct Name {
    pub parent: u64,
    pub component: OsString,
    pub units: usize,
}
pub(super) struct Record {
    pub id: u64,
    pub attrs: u32,
    pub eof: Option<u64>,
    pub names: Vec<Name>,
}

#[cfg(test)]
fn u32_at(buf: &[u8], at: usize) -> ResultMft<u32> {
    Ok(u32::from_le_bytes(
        buf.get(at..at + 4)
            .ok_or(Fallback)?
            .try_into()
            .map_err(|_| Fallback)?,
    ))
}
#[cfg(test)]
fn u64_at(buf: &[u8], at: usize) -> ResultMft<u64> {
    Ok(u64::from_le_bytes(
        buf.get(at..at + 8)
            .ok_or(Fallback)?
            .try_into()
            .map_err(|_| Fallback)?,
    ))
}

// Microsoft documents the next offsets as relative to this item. Reject loops,
// overstepping the enclosing file, truncated headers and overlapping sections.
#[cfg(test)]
fn split(buf: &[u8], field: usize, min: usize) -> ResultMft<(&[u8], &[u8])> {
    let next = u32_at(buf, field)? as usize;
    if buf.len() < min || (next != 0 && (next < min || next >= buf.len() || next % 4 != 0)) {
        return Err(Fallback);
    }
    Ok(buf.split_at(if next == 0 { buf.len() } else { next }))
}

#[cfg(test)]
fn section(buf: &[u8], start: usize, other: usize) -> ResultMft<&[u8]> {
    if start == 0 {
        return Ok(&[]);
    }
    if start < FILE_HEADER || start >= buf.len() || start % 4 != 0 || start == other {
        return Err(Fallback);
    }
    buf.get(start..if other > start { other } else { buf.len() })
        .ok_or(Fallback)
}

pub(super) fn component(bytes: &[u8]) -> ResultMft<OsString> {
    if bytes.is_empty() || bytes.len() > 510 || bytes.len() % 2 != 0 {
        return Err(Fallback);
    }
    let mut wide = [0u16; 255];
    for (dst, src) in wide.iter_mut().zip(bytes.chunks_exact(2)) {
        *dst = u16::from_le_bytes([src[0], src[1]]);
    }
    let s = String::from_utf16(&wide[..bytes.len() / 2]).map_err(|_| Fallback)?;
    if s.ends_with([' ', '.']) || s.bytes().any(|b| b < 32 || b"\\/:*?\"<>|".contains(&b)) {
        return Err(Fallback);
    }
    let base = s.split('.').next().unwrap_or("").trim_end_matches(' ');
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "CLOCK$"]
        .iter()
        .any(|n| base.eq_ignore_ascii_case(n))
        || (base
            .get(..3)
            .is_some_and(|p| p.eq_ignore_ascii_case("COM") || p.eq_ignore_ascii_case("LPT"))
            && matches!(
                base.get(3..),
                Some("0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
            ))
    {
        return Err(Fallback);
    }
    Ok(OsString::from(s))
}

#[cfg(test)]
fn links(mut buf: &[u8], cancel: &AtomicBool) -> ResultMft<Vec<Name>> {
    let mut names = Vec::new();
    while !buf.is_empty() {
        check(cancel)?;
        let (name, rest) = split(buf, 0, NAME_HEADER)?;
        buf = rest;
        let flags = u32_at(name, 4)?;
        if flags & !(DOS | PRIMARY) != 0 {
            return Err(Fallback);
        }
        let len = u32_at(name, 16)? as usize;
        let bytes = name
            .get(NAME_HEADER..)
            .and_then(|s| s.get(..len))
            .ok_or(Fallback)?;
        if flags & DOS != 0 && flags & PRIMARY == 0 {
            continue;
        } // not an additional hard link
        let parent = u64_at(name, 8)?;
        if parent == 0 || names.len() >= 1024 {
            return Err(Fallback);
        }
        names.push(Name {
            parent,
            component: component(bytes)?,
            units: len / 2,
        });
    }
    Ok(names)
}

// Logical size of the unnamed ordinary data stream ONLY. AllocationSize, ADS,
// compression and resident bytes are not a substitute for EndOfFile.
#[cfg(test)]
fn logical_eof(mut buf: &[u8], cancel: &AtomicBool) -> ResultMft<Option<u64>> {
    let mut eof = None;
    while !buf.is_empty() {
        check(cancel)?;
        let (stream, rest) = split(buf, 4, STREAM_HEADER)?;
        buf = rest;
        if u32_at(stream, 0)? != 2
            || u32_at(stream, 8)? & STREAM_LAYOUT_ENTRY_HAS_INFORMATION != 0
            || u32_at(stream, 12)? != 0
            || u32_at(stream, 32)? != 0
        {
            return Err(Fallback);
        }
        let len = u32_at(stream, 44)? as usize;
        if len % 2 != 0 {
            return Err(Fallback);
        }
        let name = stream
            .get(STREAM_HEADER..)
            .and_then(|s| s.get(..len))
            .ok_or(Fallback)?;
        if u32_at(stream, 36)? == DATA_ATTRIBUTE
            && (name.is_empty() || name == b":\0:\0$\0D\0A\0T\0A\0")
        {
            let size = u64_at(stream, 24)?;
            if size > i64::MAX as u64 || eof.replace(size).is_some() {
                return Err(Fallback);
            }
        }
    }
    Ok(eof)
}

#[cfg(test)]
fn decode_file(file: &[u8], cancel: &AtomicBool) -> ResultMft<Option<Record>> {
    if u32_at(file, 0)? != 1 || u32_at(file, 32)? != 0 { return Err(Fallback) }
    let id = u64_at(file, 16)?;
    if id & FRN_INDEX < 16 { return Ok(None) }
    let attrs = u32_at(file, 12)?;
    let first_name = u32_at(file, 24)? as usize;
    let first_stream = u32_at(file, 28)? as usize;
    let names = links(section(file, first_name, first_stream)?, cancel)?;
    if names.is_empty() { return Err(Fallback) }
    let streams = section(file, first_stream, first_name)?;
    let eof = if attrs & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY) != 0 {
        None
    } else {
        logical_eof(streams, cancel)?
    };
    Ok(Some(Record { id, attrs, eof, names }))
}

#[cfg(test)]
pub(super) fn decode_counted(
    page: &[u8],
    cancel: &AtomicBool,
    mut visit: impl FnMut(Record) -> ResultMft<()>,
) -> ResultMft<u64> {
    check(cancel)?;
    let count = u32_at(page, 0)? as usize;
    let off = u32_at(page, 4)? as usize;
    if page.len() < PAGE_HEADER
        || u32_at(page, 8)? & QUERY_FILE_LAYOUT_SINGLE_INSTANCED == 0
        || (count == 0 && off != 0)
    { return Err(Fallback) }
    if count == 0 { return Ok(0) }
    if count > page.len() / FILE_HEADER || off < PAGE_HEADER || off % 4 != 0 {
        return Err(Fallback);
    }
    let mut buf = page.get(off..).ok_or(Fallback)?;
    let mut skipped = 0u64;
    for n in 0..count {
        check(cancel)?;
        let (file, rest) = split(buf, 4, FILE_HEADER)?;
        buf = rest;
        if buf.is_empty() != (n + 1 == count) { return Err(Fallback) }
        match decode_file(file, cancel) {
            Ok(Some(r)) => visit(r)?,
            Ok(None) => (),
            Err(super::Stop::Cancelled) => return Err(super::Stop::Cancelled),
            Err(_) => skipped += 1,
        }
    }
    Ok(skipped)
}

#[cfg(test)]
pub(super) fn decode(
    page: &[u8], cancel: &AtomicBool, visit: impl FnMut(Record) -> ResultMft<()>,
) -> ResultMft<()> {
    decode_counted(page, cancel, visit).map(|_| ())
}

