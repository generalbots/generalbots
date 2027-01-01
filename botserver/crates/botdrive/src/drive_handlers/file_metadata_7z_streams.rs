//! #4661 — 7z stream/folder header structures and bit helpers.

use super::super::registry::*;


pub(super) struct Reader<'a> {
    pub(super) data: &'a [u8],
    pub(super) pos: usize,
    pub(super) err: bool,
}

impl<'a> Reader<'a> {
    pub(super) fn new(data: &'a [u8], pos: usize) -> Self {
        Self {
            data,
            pos,
            err: false,
        }
    }
    pub(super) fn byte(&mut self) -> Option<u8> {
        let value = self.data.get(self.pos).copied();
        if value.is_some() {
            self.pos += 1;
        } else {
            self.err = true;
        }
        value
    }
    pub(super) fn uint(&mut self) -> Option<u64> {
        let first = self.byte()? as u64;
        let mut mask = 0x80u64;
        let mut value = 0u64;
        for i in 0..8u32 {
            if (first & mask) == 0 {
                value = value.saturating_add((first & (mask - 1)).saturating_mul(1u64 << (8 * i)));
                return Some(value);
            }
            let next = self.byte()? as u64;
            value = value.saturating_add(next.saturating_mul(1u64 << (8 * i)));
            mask >>= 1;
        }
        Some(value)
    }
    pub(super) fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let start = self.pos;
        let end = start.checked_add(len)?;
        if end > self.data.len() {
            self.err = true;
            return None;
        }
        self.pos = end;
        Some(&self.data[start..end])
    }
}

#[derive(Default)]
pub(super) struct Coder {
    pub(super) id: String,
    pub(super) props: Option<Vec<u8>>,
}

#[derive(Default)]
pub(super) struct Folder {
    pub(super) coders: Vec<Coder>,
    pub(super) total_in: usize,
    pub(super) total_out: usize,
    pub(super) packed: Vec<usize>,
    pub(super) encrypted: bool,
}

#[derive(Default)]
pub(super) struct StreamsInfo {
    pub(super) pack_pos: u64,
    pub(super) pack_sizes: Vec<u64>,
    pub(super) folders: Vec<Folder>,
    pub(super) folder_unpack: Vec<u64>,
    pub(super) sub_sizes: Vec<Vec<u64>>,
    pub(super) encrypted: bool,
}

pub(super) fn read_bit_vector(data: &[u8], start: usize, count: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let byte = data.get(start + (i >> 3)).copied().unwrap_or(0);
        out.push((byte >> (7 - (i & 7))) & 1);
    }
    out
}

fn skip_digests(reader: &mut Reader<'_>, count: usize) {
    let Some(all_defined) = reader.byte() else {
        return;
    };
    let defined = if all_defined != 0 {
        vec![1u8; count]
    } else {
        let size = (count + 7) >> 3;
        let Some(bytes) = reader.take(size) else {
            return;
        };
        read_bit_vector(bytes, 0, count)
    };
    for bit in defined.iter().take(count) {
        if *bit == 1 && reader.take(4).is_none() {
            return;
        }
    }
}

fn parse_folder(reader: &mut Reader<'_>) -> Option<Folder> {
    let num_coders = usize::try_from(reader.uint()?).ok()?;
    if num_coders > 64 {
        reader.err = true;
        return None;
    }
    let mut folder = Folder::default();
    for _ in 0..num_coders {
        let flags = reader.byte()?;
        let id_size = usize::from(flags & 0x0f);
        let complex = (flags & 0x10) != 0;
        let has_attrs = (flags & 0x20) != 0;
        let id_bytes = reader.take(id_size)?;
        let mut id = String::new();
        for byte in id_bytes {
            id.push_str(&format!("{:02x}", *byte));
        }
        let (mut num_in, mut num_out) = (1usize, 1usize);
        if complex {
            num_in = usize::try_from(reader.uint()?).ok()?;
            num_out = usize::try_from(reader.uint()?).ok()?;
        }
        let props = if has_attrs {
            let size = usize::try_from(reader.uint()?).ok()?;
            Some(reader.take(size)?.to_vec())
        } else {
            None
        };
        folder.total_in = folder.total_in.saturating_add(num_in);
        folder.total_out = folder.total_out.saturating_add(num_out);
        if id == "06f10701" {
            folder.encrypted = true;
        }
        folder.coders.push(Coder { id, props });
    }
    let bind_pairs = folder.total_out.saturating_sub(1);
    let mut bound_in = vec![false; folder.total_in];
    for _ in 0..bind_pairs {
        let in_index = usize::try_from(reader.uint()?).ok()?;
        let _out_index = reader.uint()?;
        if let Some(slot) = bound_in.get_mut(in_index) {
            *slot = true;
        }
    }
    let packed_count = folder.total_in.saturating_sub(bind_pairs);
    if packed_count > 1 {
        for _ in 0..packed_count {
            folder
                .packed
                .push(usize::try_from(reader.uint()?).ok()?);
        }
    } else if packed_count == 1 {
        for (index, bound) in bound_in.iter().enumerate() {
            if !*bound {
                folder.packed.push(index);
                break;
            }
        }
    }
    Some(folder)
}

pub(super) fn parse_streams(reader: &mut Reader<'_>) -> StreamsInfo {
    let mut info = StreamsInfo::default();
    while reader.pos < reader.data.len() {
        let Some(id) = reader.byte() else { break };
        match id {
            0 => break,
            0x06 => {
                info.pack_pos = reader.uint().unwrap_or(0);
                let num_pack = usize::try_from(reader.uint().unwrap_or(0)).unwrap_or(0);
                while let Some(pid) = reader.byte() {
                    match pid {
                        0 => break,
                        0x09 => {
                            for _ in 0..num_pack {
                                if let Some(size) = reader.uint() {
                                    info.pack_sizes.push(size);
                                } else {
                                    return info;
                                }
                            }
                        }
                        0x0a => skip_digests(reader, num_pack),
                        _ => {
                            reader.err = true;
                            return info;
                        }
                    }
                }
            }
            0x07 => {
                while let Some(uid) = reader.byte() {
                    match uid {
                        0 => break,
                        0x0b => {
                            let nf = usize::try_from(reader.uint().unwrap_or(0)).unwrap_or(0);
                            if nf > 256 {
                                reader.err = true;
                                return info;
                            }
                            if reader.byte().is_none() {
                                return info;
                            }
                            for _ in 0..nf {
                                let Some(folder) = parse_folder(reader) else {
                                    return info;
                                };
                                if folder.encrypted {
                                    info.encrypted = true;
                                }
                                info.folders.push(folder);
                            }
                        }
                        0x0c => {
                            for index in 0..info.folders.len() {
                                let count = info.folders[index].total_out.max(1);
                                let mut last = 0u64;
                                for _ in 0..count {
                                    let Some(size) = reader.uint() else {
                                        return info;
                                    };
                                    last = size;
                                }
                                info.folder_unpack.push(last);
                            }
                        }
                        0x0a => {
                            let count = info.folders.len();
                            skip_digests(reader, count);
                        }
                        _ => {
                            reader.err = true;
                            return info;
                        }
                    }
                }
            }
            0x08 => {
                let mut counts = vec![1usize; info.folders.len()];
                let mut sub_sizes: Vec<Vec<u64>> = Vec::new();
                while let Some(sid) = reader.byte() {
                    match sid {
                        0 => break,
                        0x0d => {
                            counts.clear();
                            for _ in 0..info.folders.len() {
                                let count = reader.uint().unwrap_or(0);
                                counts.push(usize::try_from(count).unwrap_or(0));
                            }
                        }
                        0x09 => {
                            sub_sizes.clear();
                            for index in 0..info.folders.len() {
                                let count = counts.get(index).copied().unwrap_or(0);
                                let folder_size =
                                    info.folder_unpack.get(index).copied().unwrap_or(0);
                                let mut sizes = Vec::new();
                                if count == 1 {
                                    sizes.push(folder_size);
                                } else if count > 1 {
                                    let mut sum = 0u64;
                                    for _ in 0..count - 1 {
                                        let Some(value) = reader.uint() else {
                                            return info;
                                        };
                                        sum = sum.saturating_add(value);
                                        sizes.push(value);
                                    }
                                    sizes.push(folder_size.saturating_sub(sum));
                                }
                                sub_sizes.push(sizes);
                            }
                        }
                        0x0a => {
                            let total: usize = counts.iter().sum();
                            skip_digests(reader, total);
                        }
                        _ => {
                            reader.err = true;
                            return info;
                        }
                    }
                }
                if !sub_sizes.is_empty() {
                    info.sub_sizes = sub_sizes;
                }
            }
            _ => {
                reader.err = true;
                return info;
            }
        }
    }
    info
}

