//! Static ELF64/AArch64 executable linker mirroring `general/linker/*`.

use std::fmt;
use std::io::Write;

use crate::elf;

const LINK_EHDR_SIZE: u64 = 64;
const LINK_PHDR_SIZE: u64 = 56;
const LINK_SECTION_HEADER_SIZE: u64 = 64;
const LINK_SYMBOL_ENTRY_SIZE: u64 = 24;
const LINK_RELOCA_ENTRY_SIZE: u64 = 24;
const LINK_TEXT_FILE_OFFSET: u64 = 0x1000;
const LINK_BASE_VA: u64 = 0x40_0000;
const LINK_CODE_BASE_VA: u64 = LINK_BASE_VA + LINK_TEXT_FILE_OFFSET;
const LINK_PROGRAM_ALIGNMENT: u64 = 0x1000;
const LINK_INDEX_STRTAB: u32 = 3;
const LINK_INDEX_SHSTRTAB: u32 = 4;
const LINK_INSN_ALIGNMENT: u64 = 4;
const LINK_SECTION_ALIGNMENT: u64 = 8;
const LINK_TEXT_SHADDR_ALIGNMENT: u64 = 16;
const LINK_STARTUP_STUB_SIZE: u64 = 12;
const LINK_STARTUP_MOV_X8: u32 = 0xD280_0BA8;
const LINK_STARTUP_SVC0: u32 = 0xD400_0001;
const LINK_BL_OPCODE: u32 = 0x9400_0000;
const LINK_R_AARCH64_CONDBR19: u32 = 280;
const LINK_R_AARCH64_JUMP26: u32 = 282;
const LINK_R_AARCH64_CALL26: u32 = 283;
const LINK_JUMP26_MASK: u32 = 0x03FF_FFFF;
const LINK_JUMP26_MIN_DELTA: i64 = -0x0800_0000;
const LINK_JUMP26_MAX_DELTA: i64 = 0x07FF_FFFC;
const LINK_CONDBR19_MASK: u32 = 0x0007_FFFF;
const LINK_CONDBR19_FIELD: u32 = 0x00FF_FFE0;
const LINK_CONDBR19_SHIFT: u32 = 5;
const LINK_CONDBR19_MIN_DELTA: i64 = -0x0010_0000;
const LINK_CONDBR19_MAX_DELTA: i64 = 0x000F_FFFC;

/// Error returned when linking fails. The matching diagnostic has already
/// been printed to stderr with the `tracey: linker: ` prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkerError {
    pub message: String,
}

impl fmt::Display for LinkerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for LinkerError {}

fn fail(message: impl Into<String>) -> LinkerError {
    let message = message.into();
    eprintln!("tracey: linker: {}", message);
    LinkerError { message }
}

/// Validate a user-supplied output path, rejecting empty paths and any path
/// containing a `..` component.
pub fn is_safe_output_path(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    !path.split('/').any(|part| part == "..")
}

#[derive(Debug, Clone, Copy)]
struct SectionHeader {
    name: u32,
    r#type: u32,
    offset: u64,
    size: u64,
    link: u32,
}

#[derive(Debug, Clone)]
struct Symbol {
    name: Vec<u8>,
    value: u64,
    is_global: bool,
    is_defined: bool,
}

#[derive(Debug, Clone)]
struct Reloc {
    offset: u64,
    r#type: u32,
    symbol: Vec<u8>,
}

#[derive(Debug, Default)]
struct Object {
    text: Vec<u8>,
    symbols: Vec<Symbol>,
    relocs: Vec<Reloc>,
    debug_line: Vec<u8>,
    debug_info: Vec<u8>,
    debug_abbrev: Vec<u8>,
}

#[derive(Debug, Clone)]
struct ResolvedSymbol {
    name: Vec<u8>,
    address: u64,
    is_global: bool,
}

#[derive(Debug, Clone)]
struct OutputSymbol {
    name: Vec<u8>,
    address: u64,
    is_global: bool,
}

fn align_up(value: u64, alignment: u64) -> u64 {
    let remainder = value % alignment;
    if remainder == 0 {
        value
    } else {
        value + (alignment - remainder)
    }
}

fn range_ok(data: &[u8], offset: u64, length: u64) -> bool {
    let size = data.len() as u64;
    if offset > size {
        return false;
    }
    length <= size - offset
}

fn read_u16(data: &[u8], offset: u64) -> Option<u16> {
    let start = usize::try_from(offset).ok()?;
    let end = start.checked_add(2)?;
    let raw: [u8; 2] = data.get(start..end)?.try_into().ok()?;
    Some(u16::from_le_bytes(raw))
}

fn read_u32(data: &[u8], offset: u64) -> Option<u32> {
    let start = usize::try_from(offset).ok()?;
    let end = start.checked_add(4)?;
    let raw: [u8; 4] = data.get(start..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(raw))
}

fn read_u64(data: &[u8], offset: u64) -> Option<u64> {
    let start = usize::try_from(offset).ok()?;
    let end = start.checked_add(8)?;
    let raw: [u8; 8] = data.get(start..end)?.try_into().ok()?;
    Some(u64::from_le_bytes(raw))
}

fn read_byte(data: &[u8], offset: u64) -> Option<u8> {
    let index = usize::try_from(offset).ok()?;
    data.get(index).copied()
}

fn load_u32(data: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let raw: [u8; 4] = data.get(offset..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(raw))
}

fn store_u32(data: &mut [u8], offset: usize, value: u32) {
    if let Some(end) = offset.checked_add(4)
        && let Some(slot) = data.get_mut(offset..end)
    {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

fn section_from_header<'a>(file: &'a [u8], header: &SectionHeader) -> Option<&'a [u8]> {
    if header.size == 0 {
        return Some(&[]);
    }
    let size = usize::try_from(header.size).ok()?;
    if !range_ok(file, header.offset, header.size) {
        return None;
    }
    let offset = usize::try_from(header.offset).ok()?;
    let end = offset.checked_add(size)?;
    file.get(offset..end)
}

fn section_string(table: &[u8], index: u32) -> Option<&[u8]> {
    let start = index as usize;
    if start >= table.len() {
        return None;
    }
    let tail = table.get(start..)?;
    let end = tail.iter().position(|&b| b == 0)?;
    tail.get(..end)
}

fn find_symbol(table: &[ResolvedSymbol], name: &[u8]) -> Option<usize> {
    table.iter().position(|sym| sym.name == name)
}

fn add_symbol(table: &mut Vec<ResolvedSymbol>, name: &[u8], address: u64, is_global: bool) {
    if find_symbol(table, name).is_some() {
        return;
    }
    table.push(ResolvedSymbol {
        name: name.to_vec(),
        address,
        is_global,
    });
}

fn name_is_empty(name: &[u8]) -> bool {
    matches!(name.first(), None | Some(&0))
}

fn read_object(path: &str) -> Result<Object, LinkerError> {
    let file = std::fs::read(path).map_err(|_| fail(format!("cannot read '{}'", path)))?;
    if (file.len() as u64) < LINK_EHDR_SIZE {
        return Err(fail(format!(
            "{}: file is too small to be an ELF64 object",
            path
        )));
    }
    if file.get(0..4) != Some(&b"\x7fELF"[..]) {
        return Err(fail(format!(
            "{}: not an ELF object (bad identification bytes)",
            path
        )));
    }
    if file.get(4) != Some(&2) || file.get(5) != Some(&1) {
        return Err(fail(format!("{}: not a little-endian ELF64 object", path)));
    }

    let section_offset = read_u64(&file, 40).unwrap_or(0);
    let section_count = read_u16(&file, 60).unwrap_or(0);
    let shstrtab_index = read_u16(&file, 62).unwrap_or(0);

    if section_count == 0 {
        return Err(fail(format!(
            "{}: object has no section header table",
            path
        )));
    }
    if shstrtab_index >= section_count {
        return Err(fail(format!(
            "{}: section name table index is out of range",
            path
        )));
    }
    if u64::from(section_count) > (u64::MAX - section_offset) / LINK_SECTION_HEADER_SIZE
        || !range_ok(
            &file,
            section_offset,
            u64::from(section_count) * LINK_SECTION_HEADER_SIZE,
        )
    {
        return Err(fail(format!(
            "{}: section header table lies outside the file",
            path
        )));
    }

    let mut sections: Vec<SectionHeader> = Vec::with_capacity(usize::from(section_count));
    for i in 0..usize::from(section_count) {
        let base = section_offset + (i as u64) * LINK_SECTION_HEADER_SIZE;
        sections.push(SectionHeader {
            name: read_u32(&file, base).unwrap_or(0),
            r#type: read_u32(&file, base + 4).unwrap_or(0),
            offset: read_u64(&file, base + 24).unwrap_or(0),
            size: read_u64(&file, base + 32).unwrap_or(0),
            link: read_u32(&file, base + 40).unwrap_or(0),
        });
    }

    let Some(shstrtab_hdr) = sections.get(usize::from(shstrtab_index)) else {
        return Err(fail(format!(
            "{}: section name table lies outside the file",
            path
        )));
    };
    let Some(shstrtab) = section_from_header(&file, shstrtab_hdr) else {
        return Err(fail(format!(
            "{}: section name table lies outside the file",
            path
        )));
    };

    let mut object = Object::default();
    let mut text_index: Option<usize> = None;
    let mut symtab_index: Option<usize> = None;
    let mut strtab_index: Option<usize> = None;
    let mut rela_index: Option<usize> = None;

    for (i, header) in sections.iter().enumerate() {
        let Some(name) = section_string(shstrtab, header.name) else {
            return Err(fail(format!(
                "{}: section header {} has an invalid name offset",
                path, i
            )));
        };
        match name {
            b".text" => text_index = Some(i),
            b".symtab" => symtab_index = Some(i),
            b".strtab" => strtab_index = Some(i),
            b".rela.text" => rela_index = Some(i),
            b".debug_line" if header.size > 0 => {
                let Some(debug) = section_from_header(&file, header) else {
                    return Err(fail(format!("{}: .debug_line lies outside the file", path)));
                };
                object.debug_line = debug.to_vec();
            }
            b".debug_info" if header.size > 0 => {
                let Some(debug) = section_from_header(&file, header) else {
                    return Err(fail(format!("{}: .debug_info lies outside the file", path)));
                };
                object.debug_info = debug.to_vec();
            }
            b".debug_abbrev" if header.size > 0 => {
                let Some(debug) = section_from_header(&file, header) else {
                    return Err(fail(format!(
                        "{}: .debug_abbrev lies outside the file",
                        path
                    )));
                };
                object.debug_abbrev = debug.to_vec();
            }
            _ => {}
        }
    }

    let Some(text_index) = text_index else {
        return Err(fail(format!("{}: object has no .text section", path)));
    };
    let text_hdr = sections.get(text_index).copied().unwrap_or(SectionHeader {
        name: 0,
        r#type: 0,
        offset: 0,
        size: 0,
        link: 0,
    });
    let Some(text) = section_from_header(&file, &text_hdr) else {
        return Err(fail(format!("{}: .text lies outside the file", path)));
    };
    if !text.is_empty() {
        object.text = text.to_vec();
    }

    let strtab: &[u8] = if let Some(index) = strtab_index {
        let Some(hdr) = sections.get(index) else {
            return Err(fail(format!("{}: .strtab lies outside the file", path)));
        };
        let Some(view) = section_from_header(&file, hdr) else {
            return Err(fail(format!("{}: .strtab lies outside the file", path)));
        };
        view
    } else {
        &[]
    };

    if let Some(index) = symtab_index {
        let Some(symtab_hdr) = sections.get(index).copied() else {
            return Err(fail(format!("{}: .symtab lies outside the file", path)));
        };
        let Some(symtab) = section_from_header(&file, &symtab_hdr) else {
            return Err(fail(format!("{}: .symtab lies outside the file", path)));
        };
        if symtab_hdr.r#type != elf::SHT_SYMTAB {
            return Err(fail(format!(
                "{}: .symtab is not a symbol table section",
                path
            )));
        }
        let symbol_count = symtab.len() / (LINK_SYMBOL_ENTRY_SIZE as usize);
        for i in 0..symbol_count {
            let base = symtab_hdr.offset + (i as u64) * LINK_SYMBOL_ENTRY_SIZE;
            let name_index = read_u32(&file, base).unwrap_or(0);
            let info = read_byte(&file, base + 4).unwrap_or(0);
            let section_index = read_u16(&file, base + 6).unwrap_or(0);
            let value = read_u64(&file, base + 8).unwrap_or(0);
            let is_global = (info >> 4) == elf::STB_GLOBAL;
            let is_defined = section_index != elf::SHN_UNDEF;
            let name = if name_index != 0 {
                let Some(name) = section_string(strtab, name_index) else {
                    return Err(fail(format!(
                        "{}: symbol {} has an invalid name offset",
                        path, i
                    )));
                };
                name
            } else {
                &[]
            };
            object.symbols.push(Symbol {
                name: name.to_vec(),
                value,
                is_global,
                is_defined,
            });
        }
    }

    if let Some(index) = rela_index {
        let Some(rela_hdr) = sections.get(index).copied() else {
            return Err(fail(format!("{}: .rela.text lies outside the file", path)));
        };
        let Some(rela) = section_from_header(&file, &rela_hdr) else {
            return Err(fail(format!("{}: .rela.text lies outside the file", path)));
        };
        let linked_symtab = rela_hdr.link;
        if linked_symtab == 0 || linked_symtab >= u32::from(section_count) {
            return Err(fail(format!(
                "{}: .rela.text refers to an invalid symbol table",
                path
            )));
        }
        let linked_index = linked_symtab as usize;
        let Some(linked_hdr) = sections.get(linked_index).copied() else {
            return Err(fail(format!(
                "{}: .rela.text refers to an invalid symbol table",
                path
            )));
        };
        if linked_hdr.r#type != elf::SHT_SYMTAB {
            return Err(fail(format!(
                "{}: .rela.text does not refer to a symbol table section",
                path
            )));
        }
        let symtab_view = section_from_header(&file, &linked_hdr);
        let strtab_view = if linked_hdr.link < u32::from(section_count) {
            sections
                .get(linked_hdr.link as usize)
                .and_then(|hdr| section_from_header(&file, hdr))
        } else {
            None
        };
        let (Some(rela_symtab), Some(rela_strtab)) = (symtab_view, strtab_view) else {
            return Err(fail(format!(
                "{}: .rela.text symbol or string table lies outside the file",
                path
            )));
        };
        let reloc_count = rela.len() / (LINK_RELOCA_ENTRY_SIZE as usize);
        for i in 0..reloc_count {
            let base = rela_hdr.offset + (i as u64) * LINK_RELOCA_ENTRY_SIZE;
            let offset = read_u64(&file, base).unwrap_or(0);
            let info = read_u64(&file, base + 8).unwrap_or(0);
            let r#type = (info & 0xFFFF_FFFF) as u32;
            let symbol_index = (info >> 32) as u32;
            let symbol_entry = u64::from(symbol_index) * LINK_SYMBOL_ENTRY_SIZE;
            let symtab_len = rela_symtab.len() as u64;
            if symbol_entry > symtab_len || symtab_len - symbol_entry < LINK_SYMBOL_ENTRY_SIZE {
                return Err(fail(format!(
                    "{}: relocation {} refers to symbol {} outside .symtab",
                    path, i, symbol_index
                )));
            }
            let name_index = read_u32(&file, linked_hdr.offset + symbol_entry).unwrap_or(0);
            let name = if name_index != 0 {
                let Some(name) = section_string(rela_strtab, name_index) else {
                    return Err(fail(format!(
                        "{}: relocation {} has an invalid symbol name",
                        path, i
                    )));
                };
                name
            } else {
                &[]
            };
            object.relocs.push(Reloc {
                offset,
                r#type,
                symbol: name.to_vec(),
            });
        }
    }

    Ok(object)
}

fn patch_relocations(
    loaded: &[Object],
    objects: &[String],
    bases: &[u64],
    table: &[ResolvedSymbol],
    text: &mut [u8],
) -> Result<(), LinkerError> {
    for (i, object) in loaded.iter().enumerate() {
        let path = objects.get(i).map(String::as_str).unwrap_or("");
        let base = bases.get(i).copied().unwrap_or(0);
        for reloc in &object.relocs {
            let sym_display = String::from_utf8_lossy(&reloc.symbol);
            let Some(target_index) = find_symbol(table, &reloc.symbol) else {
                return Err(fail(format!(
                    "{}: unresolved symbol '{}'",
                    path, sym_display
                )));
            };
            let Some(pos) = base.checked_add(reloc.offset) else {
                return Err(fail(format!(
                    "{}: relocation at offset {} is outside .text",
                    path, reloc.offset
                )));
            };
            let text_len = text.len() as u64;
            if pos > text_len || text_len - pos < 4 {
                return Err(fail(format!(
                    "{}: relocation at offset {} is outside .text",
                    path, reloc.offset
                )));
            }
            let pos_usize = pos as usize;
            let Some(mut instruction) = load_u32(text, pos_usize) else {
                return Err(fail(format!(
                    "{}: relocation at offset {} is outside .text",
                    path, reloc.offset
                )));
            };
            let Some(pc) = LINK_CODE_BASE_VA.checked_add(pos) else {
                return Err(fail(format!(
                    "{}: relocation at offset {} is outside .text",
                    path, reloc.offset
                )));
            };
            let target_address = table.get(target_index).map_or(0, |sym| sym.address);
            let delta = i128::from(target_address) - i128::from(pc);
            match reloc.r#type {
                LINK_R_AARCH64_JUMP26 | LINK_R_AARCH64_CALL26 => {
                    if (delta & 3) != 0 {
                        return Err(fail(format!(
                            "{}: relocation against '{}' is not four-byte aligned",
                            path, sym_display
                        )));
                    }
                    let min = i128::from(LINK_JUMP26_MIN_DELTA);
                    let max = i128::from(LINK_JUMP26_MAX_DELTA);
                    if !(min..=max).contains(&delta) {
                        return Err(fail(format!(
                            "{}: relocation against '{}' is out of range for a 26-bit branch ({} bytes)",
                            path, sym_display, delta
                        )));
                    }
                    instruction = (instruction & !LINK_JUMP26_MASK)
                        | (((delta >> 2) as u32) & LINK_JUMP26_MASK);
                }
                LINK_R_AARCH64_CONDBR19 => {
                    if (delta & 3) != 0 {
                        return Err(fail(format!(
                            "{}: relocation against '{}' is not four-byte aligned",
                            path, sym_display
                        )));
                    }
                    let min = i128::from(LINK_CONDBR19_MIN_DELTA);
                    let max = i128::from(LINK_CONDBR19_MAX_DELTA);
                    if !(min..=max).contains(&delta) {
                        return Err(fail(format!(
                            "{}: relocation against '{}' is out of range for a 19-bit conditional branch ({} bytes)",
                            path, sym_display, delta
                        )));
                    }
                    instruction = (instruction & !LINK_CONDBR19_FIELD)
                        | ((((delta >> 2) as u32) & LINK_CONDBR19_MASK) << LINK_CONDBR19_SHIFT);
                }
                _ => continue,
            }
            store_u32(text, pos_usize, instruction);
        }
    }
    Ok(())
}

fn emit_startup_stub(table: &mut [ResolvedSymbol], text: &mut Vec<u8>) -> Result<(), LinkerError> {
    for symbol in table.iter_mut() {
        symbol.address = symbol
            .address
            .checked_add(LINK_STARTUP_STUB_SIZE)
            .ok_or_else(|| fail("startup stub symbol address is out of range"))?;
    }
    let default_main = LINK_CODE_BASE_VA + LINK_STARTUP_STUB_SIZE;
    let main_address = match find_symbol(table, b"main") {
        Some(index) => table.get(index).map_or(default_main, |sym| sym.address),
        None => default_main,
    };
    let delta = i128::from(main_address) - i128::from(LINK_CODE_BASE_VA);
    let min = i128::from(LINK_JUMP26_MIN_DELTA);
    let max = i128::from(LINK_JUMP26_MAX_DELTA);
    if (delta & 3) != 0 || !(min..=max).contains(&delta) {
        return Err(fail(format!(
            "startup stub cannot branch to 'main' (offset {} bytes); the program is too large",
            delta
        )));
    }
    let branch = LINK_BL_OPCODE | (((delta >> 2) as u32) & LINK_JUMP26_MASK);
    let mut new_text = Vec::with_capacity(text.len() + LINK_STARTUP_STUB_SIZE as usize);
    new_text.extend_from_slice(&branch.to_le_bytes());
    new_text.extend_from_slice(&LINK_STARTUP_MOV_X8.to_le_bytes());
    new_text.extend_from_slice(&LINK_STARTUP_SVC0.to_le_bytes());
    new_text.extend_from_slice(text);
    *text = new_text;
    Ok(())
}

fn write_output(
    output: &str,
    text: &[u8],
    table: &[ResolvedSymbol],
    debug_line: &[u8],
    debug_info: &[u8],
    debug_abbrev: &[u8],
) -> Result<(), LinkerError> {
    let needs_startup = find_symbol(table, b"_start").is_none();

    let mut output_symbols: Vec<OutputSymbol> = Vec::new();
    for symbol in table {
        if name_is_empty(&symbol.name) {
            continue;
        }
        if symbol.name.first() == Some(&b'.') && symbol.name.get(1) == Some(&b'L') {
            continue;
        }
        if !symbol.is_global {
            continue;
        }
        output_symbols.push(OutputSymbol {
            name: symbol.name.clone(),
            address: symbol.address,
            is_global: symbol.is_global,
        });
    }
    if output_symbols.len() > 1 {
        output_symbols.sort_by(|a, b| a.name.cmp(&b.name));
    }
    if needs_startup {
        output_symbols.push(OutputSymbol {
            name: b"_start".to_vec(),
            address: LINK_CODE_BASE_VA,
            is_global: true,
        });
    }

    let mut entry = LINK_CODE_BASE_VA;
    if !needs_startup {
        if let Some(idx) = find_symbol(table, b"_start") {
            entry = table.get(idx).map_or(entry, |sym| sym.address);
        } else if let Some(idx) = find_symbol(table, b"main") {
            entry = table.get(idx).map_or(entry, |sym| sym.address);
        }
    }

    let mut strtab: Vec<u8> = vec![0];
    let mut symbol_table: Vec<elf::Sym> = Vec::with_capacity(output_symbols.len() + 1);
    symbol_table.push(elf::Sym::default());
    for symbol in &output_symbols {
        if strtab.len() > u32::MAX as usize {
            return Err(fail("symbol string table is too large"));
        }
        let name_offset = strtab.len() as u32;
        strtab.extend_from_slice(&symbol.name);
        strtab.push(0);
        let bind = if symbol.is_global {
            elf::STB_GLOBAL
        } else {
            elf::STB_LOCAL
        };
        symbol_table.push(elf::Sym {
            st_name: name_offset,
            st_info: (bind << 4) | elf::STT_FUNC,
            st_other: 0,
            st_shndx: 1,
            st_value: symbol.address,
            st_size: 0,
        });
    }

    let mut shstrtab: Vec<u8> = vec![0];
    let offset_text = append_shstrtab(&mut shstrtab, ".text")?;
    let offset_symtab = append_shstrtab(&mut shstrtab, ".symtab")?;
    let offset_strtab = append_shstrtab(&mut shstrtab, ".strtab")?;
    let offset_shstrtab = append_shstrtab(&mut shstrtab, ".shstrtab")?;
    let offset_debug_line = if !debug_line.is_empty() {
        append_shstrtab(&mut shstrtab, ".debug_line")?
    } else {
        0
    };
    let offset_debug_info = if !debug_info.is_empty() {
        append_shstrtab(&mut shstrtab, ".debug_info")?
    } else {
        0
    };
    let offset_debug_abbrev = if !debug_abbrev.is_empty() {
        append_shstrtab(&mut shstrtab, ".debug_abbrev")?
    } else {
        0
    };

    let symtab_size = (output_symbols.len() as u64 + 1) * LINK_SYMBOL_ENTRY_SIZE;
    let mut offset = LINK_TEXT_FILE_OFFSET + text.len() as u64;
    offset = align_up(offset, LINK_SECTION_ALIGNMENT);
    let symtab_offset = offset;
    offset += symtab_size;
    offset = align_up(offset, LINK_SECTION_ALIGNMENT);
    let strtab_offset = offset;
    offset += strtab.len() as u64;
    offset = align_up(offset, LINK_SECTION_ALIGNMENT);
    let shstrtab_offset = offset;
    offset += shstrtab.len() as u64;
    offset = align_up(offset, LINK_SECTION_ALIGNMENT);
    let debug_line_offset = offset;
    if !debug_line.is_empty() {
        offset += debug_line.len() as u64;
    }
    offset = align_up(offset, LINK_SECTION_ALIGNMENT);
    let debug_info_offset = offset;
    if !debug_info.is_empty() {
        offset += debug_info.len() as u64;
    }
    offset = align_up(offset, LINK_SECTION_ALIGNMENT);
    let debug_abbrev_offset = offset;
    if !debug_abbrev.is_empty() {
        offset += debug_abbrev.len() as u64;
    }
    offset = align_up(offset, LINK_SECTION_ALIGNMENT);
    let shdr_offset = offset;
    let mut section_count = 5u16;
    if !debug_line.is_empty() {
        section_count += 1;
    }
    if !debug_info.is_empty() {
        section_count += 1;
    }
    if !debug_abbrev.is_empty() {
        section_count += 1;
    }

    let mut ehdr = elf::Ehdr::default();
    ehdr.e_ident[0] = 0x7f;
    ehdr.e_ident[1] = b'E';
    ehdr.e_ident[2] = b'L';
    ehdr.e_ident[3] = b'F';
    ehdr.e_ident[4] = 2;
    ehdr.e_ident[5] = 1;
    ehdr.e_ident[6] = 1;
    ehdr.e_type = elf::ET_EXEC;
    ehdr.e_machine = elf::EM_AARCH64;
    ehdr.e_version = 1;
    ehdr.e_entry = entry;
    ehdr.e_phoff = LINK_EHDR_SIZE;
    ehdr.e_shoff = shdr_offset;
    ehdr.e_ehsize = LINK_EHDR_SIZE as u16;
    ehdr.e_phentsize = LINK_PHDR_SIZE as u16;
    ehdr.e_phnum = 1;
    ehdr.e_shentsize = LINK_SECTION_HEADER_SIZE as u16;
    ehdr.e_shnum = section_count;
    ehdr.e_shstrndx = LINK_INDEX_SHSTRTAB as u16;

    let phdr = elf::Phdr {
        p_type: elf::PT_LOAD,
        p_flags: elf::PF_R | elf::PF_X | elf::PF_W,
        p_offset: 0,
        p_vaddr: LINK_BASE_VA,
        p_paddr: LINK_BASE_VA,
        p_filesz: LINK_TEXT_FILE_OFFSET + text.len() as u64,
        p_memsz: LINK_TEXT_FILE_OFFSET + text.len() as u64,
        p_align: LINK_PROGRAM_ALIGNMENT,
    };

    let mut image: Vec<u8> = Vec::new();
    elf::write_ehdr(&mut image, &ehdr);
    elf::write_phdr(&mut image, &phdr);
    pad_image_to(&mut image, LINK_TEXT_FILE_OFFSET as usize);
    image.extend_from_slice(text);
    pad_image_to(&mut image, symtab_offset as usize);
    for sym in &symbol_table {
        elf::write_sym(&mut image, sym);
    }
    pad_image_to(&mut image, strtab_offset as usize);
    image.extend_from_slice(&strtab);
    pad_image_to(&mut image, shstrtab_offset as usize);
    image.extend_from_slice(&shstrtab);
    if !debug_line.is_empty() {
        pad_image_to(&mut image, debug_line_offset as usize);
        image.extend_from_slice(debug_line);
    }
    if !debug_info.is_empty() {
        pad_image_to(&mut image, debug_info_offset as usize);
        image.extend_from_slice(debug_info);
    }
    if !debug_abbrev.is_empty() {
        pad_image_to(&mut image, debug_abbrev_offset as usize);
        image.extend_from_slice(debug_abbrev);
    }
    pad_image_to(&mut image, shdr_offset as usize);

    elf::write_shdr(&mut image, &elf::Shdr::default());
    elf::write_shdr(
        &mut image,
        &elf::Shdr {
            sh_name: offset_text,
            sh_type: elf::SHT_PROGBITS,
            sh_flags: elf::SHF_ALLOC | elf::SHF_EXECINSTR | elf::SHF_WRITE,
            sh_addr: LINK_CODE_BASE_VA,
            sh_offset: LINK_TEXT_FILE_OFFSET,
            sh_size: text.len() as u64,
            sh_addralign: LINK_TEXT_SHADDR_ALIGNMENT,
            ..elf::Shdr::default()
        },
    );
    elf::write_shdr(
        &mut image,
        &elf::Shdr {
            sh_name: offset_symtab,
            sh_type: elf::SHT_SYMTAB,
            sh_offset: symtab_offset,
            sh_size: symtab_size,
            sh_link: LINK_INDEX_STRTAB,
            sh_info: 1,
            sh_addralign: LINK_SECTION_ALIGNMENT,
            sh_entsize: LINK_SYMBOL_ENTRY_SIZE,
            ..elf::Shdr::default()
        },
    );
    elf::write_shdr(
        &mut image,
        &elf::Shdr {
            sh_name: offset_strtab,
            sh_type: elf::SHT_STRTAB,
            sh_offset: strtab_offset,
            sh_size: strtab.len() as u64,
            sh_addralign: 1,
            ..elf::Shdr::default()
        },
    );
    elf::write_shdr(
        &mut image,
        &elf::Shdr {
            sh_name: offset_shstrtab,
            sh_type: elf::SHT_STRTAB,
            sh_offset: shstrtab_offset,
            sh_size: shstrtab.len() as u64,
            sh_addralign: 1,
            ..elf::Shdr::default()
        },
    );
    if !debug_line.is_empty() {
        elf::write_shdr(
            &mut image,
            &elf::Shdr {
                sh_name: offset_debug_line,
                sh_type: elf::SHT_PROGBITS,
                sh_offset: debug_line_offset,
                sh_size: debug_line.len() as u64,
                sh_addralign: 1,
                ..elf::Shdr::default()
            },
        );
    }
    if !debug_info.is_empty() {
        elf::write_shdr(
            &mut image,
            &elf::Shdr {
                sh_name: offset_debug_info,
                sh_type: elf::SHT_PROGBITS,
                sh_offset: debug_info_offset,
                sh_size: debug_info.len() as u64,
                sh_addralign: 1,
                ..elf::Shdr::default()
            },
        );
    }
    if !debug_abbrev.is_empty() {
        elf::write_shdr(
            &mut image,
            &elf::Shdr {
                sh_name: offset_debug_abbrev,
                sh_type: elf::SHT_PROGBITS,
                sh_offset: debug_abbrev_offset,
                sh_size: debug_abbrev.len() as u64,
                sh_addralign: 1,
                ..elf::Shdr::default()
            },
        );
    }

    let mut file = std::fs::File::create(output)
        .map_err(|_| fail(format!("cannot open '{}' for writing", output)))?;
    file.write_all(&image)
        .map_err(|_| fail(format!("cannot write '{}'", output)))?;
    file.flush()
        .map_err(|_| fail(format!("cannot finish writing '{}'", output)))?;
    Ok(())
}

fn append_shstrtab(shstrtab: &mut Vec<u8>, name: &str) -> Result<u32, LinkerError> {
    if shstrtab.len() > u32::MAX as usize {
        return Err(fail("section string table is too large"));
    }
    let offset = shstrtab.len() as u32;
    shstrtab.extend_from_slice(name.as_bytes());
    shstrtab.push(0);
    Ok(offset)
}

fn pad_image_to(image: &mut Vec<u8>, target: usize) {
    while image.len() < target {
        image.push(0);
    }
}

/// Link relocatable AArch64 objects into a static ELF64 executable.
pub fn link_elf_aarch64(objects: &[String], output: &str) -> Result<(), LinkerError> {
    let mut loaded: Vec<Object> = Vec::with_capacity(objects.len());
    for path in objects {
        loaded.push(read_object(path)?);
    }

    let mut bases = vec![0u64; objects.len()];
    let mut text: Vec<u8> = Vec::new();
    for (base_slot, object) in bases.iter_mut().zip(loaded.iter()) {
        let aligned = align_up(text.len() as u64, LINK_INSN_ALIGNMENT);
        let padding = (aligned - text.len() as u64) as usize;
        text.resize(text.len() + padding, 0);
        *base_slot = text.len() as u64;
        text.extend_from_slice(&object.text);
    }

    let mut table: Vec<ResolvedSymbol> = Vec::new();
    for (i, object) in loaded.iter().enumerate() {
        let base = bases.get(i).copied().unwrap_or(0);
        let path = objects.get(i).map(String::as_str).unwrap_or("");
        for symbol in &object.symbols {
            if !symbol.is_defined || !symbol.is_global || name_is_empty(&symbol.name) {
                continue;
            }
            let address = LINK_CODE_BASE_VA
                .checked_add(base)
                .and_then(|value| value.checked_add(symbol.value))
                .ok_or_else(|| {
                    fail(format!(
                        "{}: symbol '{}' value is out of range",
                        path,
                        String::from_utf8_lossy(&symbol.name)
                    ))
                })?;
            add_symbol(&mut table, &symbol.name, address, true);
        }
    }
    for (i, object) in loaded.iter().enumerate() {
        let base = bases.get(i).copied().unwrap_or(0);
        let path = objects.get(i).map(String::as_str).unwrap_or("");
        for symbol in &object.symbols {
            if !symbol.is_defined || name_is_empty(&symbol.name) {
                continue;
            }
            let address = LINK_CODE_BASE_VA
                .checked_add(base)
                .and_then(|value| value.checked_add(symbol.value))
                .ok_or_else(|| {
                    fail(format!(
                        "{}: symbol '{}' value is out of range",
                        path,
                        String::from_utf8_lossy(&symbol.name)
                    ))
                })?;
            add_symbol(&mut table, &symbol.name, address, symbol.is_global);
        }
    }

    patch_relocations(&loaded, objects, &bases, &table, &mut text)?;

    let mut debug_line: &[u8] = &[];
    let mut debug_info: &[u8] = &[];
    let mut debug_abbrev: &[u8] = &[];
    for object in &loaded {
        if debug_line.is_empty() && !object.debug_line.is_empty() {
            debug_line = &object.debug_line;
        }
        if debug_info.is_empty() && !object.debug_info.is_empty() {
            debug_info = &object.debug_info;
        }
        if debug_abbrev.is_empty() && !object.debug_abbrev.is_empty() {
            debug_abbrev = &object.debug_abbrev;
        }
    }

    if find_symbol(&table, b"_start").is_none() {
        emit_startup_stub(&mut table, &mut text)?;
    }

    write_output(output, &text, &table, debug_line, debug_info, debug_abbrev)
}
