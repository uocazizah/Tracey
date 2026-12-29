//! ELF64 (AArch64, little-endian) structures and byte writers.
//!
//! Mirrors `include/tracey/elf.h` and `general/elf/elf.c`. Every writer
//! emits little-endian bytes into a caller-owned output buffer regardless of
//! host endianness.

/// ELF constants used by the assembler and linker.
pub const ET_REL: u16 = 1;
pub const ET_EXEC: u16 = 2;
pub const EM_AARCH64: u16 = 183;
pub const SHT_NULL: u32 = 0;
pub const SHT_PROGBITS: u32 = 1;
pub const SHT_SYMTAB: u32 = 2;
pub const SHT_STRTAB: u32 = 3;
pub const SHT_RELA: u32 = 4;
pub const SHF_ALLOC: u64 = 0x2;
pub const SHF_EXECINSTR: u64 = 0x4;
pub const SHF_WRITE: u64 = 0x1;
pub const SHN_UNDEF: u16 = 0;
pub const STB_LOCAL: u8 = 0;
pub const STB_GLOBAL: u8 = 1;
pub const STT_FUNC: u8 = 2;
pub const STT_SECTION: u8 = 3;
pub const PT_LOAD: u32 = 1;
pub const PT_INTERP: u32 = 3;
pub const PF_X: u32 = 1;
pub const PF_W: u32 = 2;
pub const PF_R: u32 = 4;
pub const R_AARCH64_CALL26: u32 = 283;
pub const R_AARCH64_JUMP26: u32 = 282;

/// Size in bytes of an on-disk ELF64 header.
pub const EHDR_SIZE: usize = 64;
/// Size in bytes of an on-disk ELF64 section header.
pub const SHDR_SIZE: usize = 64;
/// Size in bytes of an on-disk ELF64 program header.
pub const PHDR_SIZE: usize = 56;
/// Size in bytes of an on-disk ELF64 symbol table entry.
pub const SYM_SIZE: usize = 24;
/// Size in bytes of an on-disk ELF64 relocation entry with addend.
pub const RELA_SIZE: usize = 24;

/// ELF64 file header.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ehdr {
    pub e_ident: [u8; 16],
    pub e_type: u16,
    pub e_machine: u16,
    pub e_version: u32,
    pub e_entry: u64,
    pub e_phoff: u64,
    pub e_shoff: u64,
    pub e_flags: u32,
    pub e_ehsize: u16,
    pub e_phentsize: u16,
    pub e_phnum: u16,
    pub e_shentsize: u16,
    pub e_shnum: u16,
    pub e_shstrndx: u16,
}

/// ELF64 section header.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Shdr {
    pub sh_name: u32,
    pub sh_type: u32,
    pub sh_flags: u64,
    pub sh_addr: u64,
    pub sh_offset: u64,
    pub sh_size: u64,
    pub sh_link: u32,
    pub sh_info: u32,
    pub sh_addralign: u64,
    pub sh_entsize: u64,
}

/// ELF64 program header.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Phdr {
    pub p_type: u32,
    pub p_flags: u32,
    pub p_offset: u64,
    pub p_vaddr: u64,
    pub p_paddr: u64,
    pub p_filesz: u64,
    pub p_memsz: u64,
    pub p_align: u64,
}

/// ELF64 symbol table entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sym {
    pub st_name: u32,
    pub st_info: u8,
    pub st_other: u8,
    pub st_shndx: u16,
    pub st_value: u64,
    pub st_size: u64,
}

/// ELF64 explicit-addend relocation entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rela {
    pub r_offset: u64,
    pub r_info: u64,
    pub r_addend: i64,
}

pub fn write_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn write_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn write_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn write_i64(out: &mut Vec<u8>, v: i64) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn write_ehdr(out: &mut Vec<u8>, h: &Ehdr) {
    out.extend_from_slice(&h.e_ident);
    write_u16(out, h.e_type);
    write_u16(out, h.e_machine);
    write_u32(out, h.e_version);
    write_u64(out, h.e_entry);
    write_u64(out, h.e_phoff);
    write_u64(out, h.e_shoff);
    write_u32(out, h.e_flags);
    write_u16(out, h.e_ehsize);
    write_u16(out, h.e_phentsize);
    write_u16(out, h.e_phnum);
    write_u16(out, h.e_shentsize);
    write_u16(out, h.e_shnum);
    write_u16(out, h.e_shstrndx);
}

pub fn write_shdr(out: &mut Vec<u8>, h: &Shdr) {
    write_u32(out, h.sh_name);
    write_u32(out, h.sh_type);
    write_u64(out, h.sh_flags);
    write_u64(out, h.sh_addr);
    write_u64(out, h.sh_offset);
    write_u64(out, h.sh_size);
    write_u32(out, h.sh_link);
    write_u32(out, h.sh_info);
    write_u64(out, h.sh_addralign);
    write_u64(out, h.sh_entsize);
}

pub fn write_phdr(out: &mut Vec<u8>, h: &Phdr) {
    write_u32(out, h.p_type);
    write_u32(out, h.p_flags);
    write_u64(out, h.p_offset);
    write_u64(out, h.p_vaddr);
    write_u64(out, h.p_paddr);
    write_u64(out, h.p_filesz);
    write_u64(out, h.p_memsz);
    write_u64(out, h.p_align);
}

pub fn write_sym(out: &mut Vec<u8>, s: &Sym) {
    write_u32(out, s.st_name);
    out.push(s.st_info);
    out.push(s.st_other);
    write_u16(out, s.st_shndx);
    write_u64(out, s.st_value);
    write_u64(out, s.st_size);
}

pub fn write_rela(out: &mut Vec<u8>, r: &Rela) {
    write_u64(out, r.r_offset);
    write_u64(out, r.r_info);
    write_i64(out, r.r_addend);
}
