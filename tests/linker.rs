#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::PathBuf;

use tracey::assembler::{assemble_aarch64, write_elf_object};
use tracey::elf;
use tracey::linker::{is_safe_output_path, link_elf_aarch64};

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    let mut raw = [0u8; 8];
    raw.copy_from_slice(&bytes[offset..offset + 8]);
    u64::from_le_bytes(raw)
}

fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "tracey_linker_test_{}_{}",
        std::process::id(),
        name
    ))
}

fn assemble_object(name: &str, source: &str) -> PathBuf {
    let path = temp_path(name);
    let _ = std::fs::remove_file(&path);
    let result = assemble_aarch64(source);
    assert!(result.ok, "assembly failed: {}", result.error);
    write_elf_object(path.to_str().unwrap(), &result).expect("write object failed");
    path
}

fn read_symbols(bytes: &[u8]) -> Vec<(String, u64, u8)> {
    let shoff = u64_at(bytes, 40) as usize;
    let shentsize = u16_at(bytes, 58) as usize;
    let shnum = u16_at(bytes, 60) as usize;
    assert_eq!(shentsize, elf::SHDR_SIZE);
    let mut text_hdr = None;
    let mut symtab_hdr = None;
    let mut strtab_hdr = None;
    for i in 0..shnum {
        let base = shoff + i * shentsize;
        let name_off = u32_at(bytes, base) as usize;
        let shstr_off = {
            let idx = u16_at(bytes, 62) as usize;
            let h = shoff + idx * shentsize;
            u64_at(bytes, h + 24) as usize
        };
        let name_start = shstr_off + name_off;
        let rest = &bytes[name_start..];
        let name_end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
        let name = std::str::from_utf8(&rest[..name_end]).unwrap_or("");
        if name == ".text" {
            text_hdr = Some(base);
        }
        if name == ".symtab" {
            symtab_hdr = Some(base);
        }
        if name == ".strtab" {
            strtab_hdr = Some(base);
        }
    }
    let text_hdr = text_hdr.expect("missing .text section");
    assert_eq!(u64_at(bytes, text_hdr + 24), 0x1000);
    let symtab_hdr = symtab_hdr.expect("missing .symtab section");
    let strtab_hdr = strtab_hdr.expect("missing .strtab section");
    let symtab_off = u64_at(bytes, symtab_hdr + 24) as usize;
    let symtab_size = u64_at(bytes, symtab_hdr + 32) as usize;
    let strtab_off = u64_at(bytes, strtab_hdr + 24) as usize;
    let strtab_size = u64_at(bytes, strtab_hdr + 32) as usize;
    let strtab = &bytes[strtab_off..strtab_off + strtab_size];
    let count = symtab_size / elf::SYM_SIZE;
    let mut symbols = Vec::new();
    for i in 0..count {
        let base = symtab_off + i * elf::SYM_SIZE;
        let name_off = u32_at(bytes, base) as usize;
        let rest = &strtab[name_off..];
        let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
        let name = String::from_utf8_lossy(&rest[..end]).into_owned();
        let info = bytes[base + 4];
        let value = u64_at(bytes, base + 8);
        symbols.push((name, value, info));
    }
    symbols
}

#[test]
fn safe_output_path_validation() {
    for bad in ["", "a/../b", "..", "a/..", "../out", "/.."] {
        assert!(!is_safe_output_path(bad), "expected {bad:?} to be rejected");
    }
    for good in [
        "out",
        "dir/out",
        "./out",
        "a/.../b",
        "a/.hidden",
        "a//b",
        "..hidden",
    ] {
        assert!(
            is_safe_output_path(good),
            "expected {good:?} to be accepted"
        );
    }
}

#[test]
fn link_two_objects_with_startup_stub() {
    let obj_a = assemble_object(
        "a.o",
        "\
    .text
    .file \"a.trc\"
    .globl main
main:
    bl helper
    mov x0, #0
    b done
done:
    ret
",
    );
    let obj_b = assemble_object(
        "b.o",
        "\
    .text
    .file \"b.trc\"
    .globl helper
helper:
    ret
",
    );
    let out = temp_path("two.elf");
    let _ = std::fs::remove_file(&out);
    let objects = vec![
        obj_a.to_str().unwrap().to_string(),
        obj_b.to_str().unwrap().to_string(),
    ];
    link_elf_aarch64(&objects, out.to_str().unwrap()).expect("link failed");
    let bytes = std::fs::read(&out).unwrap();
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&obj_a);
    let _ = std::fs::remove_file(&obj_b);

    assert!(bytes.len() >= 0x1020);
    assert_eq!(&bytes[0..4], b"\x7fELF");
    assert_eq!(bytes[4], 2);
    assert_eq!(bytes[5], 1);
    assert_eq!(bytes[6], 1);
    assert_eq!(u16_at(&bytes, 16), elf::ET_EXEC);
    assert_eq!(u16_at(&bytes, 18), elf::EM_AARCH64);
    assert_eq!(u32_at(&bytes, 20), 1);
    assert_eq!(u64_at(&bytes, 24), 0x401000); // e_entry
    assert_eq!(u64_at(&bytes, 32), 64); // e_phoff
    assert_eq!(u16_at(&bytes, 52), 64); // e_ehsize
    assert_eq!(u16_at(&bytes, 54), 56); // e_phentsize
    assert_eq!(u16_at(&bytes, 56), 1); // e_phnum
    assert_eq!(u16_at(&bytes, 58), 64); // e_shentsize
    assert_eq!(u16_at(&bytes, 62), 4); // e_shstrndx

    // Program header
    assert_eq!(u32_at(&bytes, 64), elf::PT_LOAD);
    assert_eq!(u32_at(&bytes, 68), elf::PF_R | elf::PF_X | elf::PF_W);
    assert_eq!(u64_at(&bytes, 72), 0);
    assert_eq!(u64_at(&bytes, 80), 0x400000);
    assert_eq!(u64_at(&bytes, 88), 0x400000);
    assert_eq!(u64_at(&bytes, 96), 0x1020);
    assert_eq!(u64_at(&bytes, 104), 0x1020);
    assert_eq!(u64_at(&bytes, 112), 0x1000);

    // Startup stub followed by the relocated code.
    assert_eq!(u32_at(&bytes, 0x1000), 0x9400_0003); // bl +12 (main)
    assert_eq!(u32_at(&bytes, 0x1004), 0xD280_0BA8);
    assert_eq!(u32_at(&bytes, 0x1008), 0xD400_0001);
    assert_eq!(u32_at(&bytes, 0x100C), 0x9400_0004); // bl helper
    assert_eq!(u32_at(&bytes, 0x1010), 0xD280_0000);
    assert_eq!(u32_at(&bytes, 0x1014), 0x1400_0001); // b done
    assert_eq!(u32_at(&bytes, 0x1018), 0xD65F_03C0);
    assert_eq!(u32_at(&bytes, 0x101C), 0xD65F_03C0);

    let symbols = read_symbols(&bytes);
    let names: Vec<&str> = symbols.iter().map(|(n, _, _)| n.as_str()).collect();
    assert_eq!(names, vec!["", "helper", "main", "_start"]);
    assert_eq!(symbols[1].1, 0x40101C);
    assert_eq!(symbols[2].1, 0x40100C);
    assert_eq!(symbols[3].1, 0x401000);
    assert_eq!(symbols[1].2, 0x12);
    assert_eq!(symbols[3].2, 0x12);
}

#[test]
fn link_object_with_explicit_start_has_no_stub() {
    let obj = assemble_object(
        "start.o",
        "\
    .text
    .file \"s.trc\"
    .globl _start
_start:
    mov x0, #7
    ret
",
    );
    let out = temp_path("start.elf");
    let _ = std::fs::remove_file(&out);
    let objects = vec![obj.to_str().unwrap().to_string()];
    link_elf_aarch64(&objects, out.to_str().unwrap()).expect("link failed");
    let bytes = std::fs::read(&out).unwrap();
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&obj);

    assert_eq!(u64_at(&bytes, 24), 0x401000);
    assert_eq!(u32_at(&bytes, 0x1000), 0xD280_00E0);
    assert_eq!(u32_at(&bytes, 0x1004), 0xD65F_03C0);
    let symbols = read_symbols(&bytes);
    let names: Vec<&str> = symbols.iter().map(|(n, _, _)| n.as_str()).collect();
    assert_eq!(names, vec!["", "_start"]);
    assert_eq!(symbols[1].1, 0x401000);
}

#[test]
fn link_reports_missing_and_malformed_inputs() {
    let out = temp_path("missing.elf");
    let missing = temp_path("does_not_exist.o");
    let _ = std::fs::remove_file(&missing);
    let objects = vec![missing.to_str().unwrap().to_string()];
    let err = link_elf_aarch64(&objects, out.to_str().unwrap()).unwrap_err();
    assert!(err.to_string().contains("cannot read"));

    let malformed = temp_path("malformed.o");
    std::fs::write(&malformed, b"not an elf object").unwrap();
    let objects = vec![malformed.to_str().unwrap().to_string()];
    let err = link_elf_aarch64(&objects, out.to_str().unwrap()).unwrap_err();
    assert!(err.to_string().contains("too small"));
    let _ = std::fs::remove_file(&malformed);

    let bad_magic = temp_path("bad_magic.o");
    let mut garbage = vec![0u8; 128];
    garbage[0..4].copy_from_slice(b"NOPE");
    std::fs::write(&bad_magic, &garbage).unwrap();
    let objects = vec![bad_magic.to_str().unwrap().to_string()];
    let err = link_elf_aarch64(&objects, out.to_str().unwrap()).unwrap_err();
    assert!(err.to_string().contains("bad identification bytes"));
    let _ = std::fs::remove_file(&bad_magic);
}

#[test]
fn link_reports_unresolved_symbol_and_unwritable_output() {
    let obj = assemble_object(
        "unresolved.o",
        "\
    .text
    .file \"u.trc\"
    .globl main
main:
    bl ghost
    ret
",
    );
    let out = temp_path("unresolved.elf");
    let _ = std::fs::remove_file(&out);
    let objects = vec![obj.to_str().unwrap().to_string()];
    let err = link_elf_aarch64(&objects, out.to_str().unwrap()).unwrap_err();
    assert!(err.to_string().contains("unresolved symbol 'ghost'"));

    let obj = assemble_object(
        "ok.o",
        "\
    .text
    .file \"ok.trc\"
    .globl _start
_start:
    ret
",
    );
    let bad_out = "/tmp/opencode/tracey-no-such-dir/out.elf";
    let objects = vec![obj.to_str().unwrap().to_string()];
    let err = link_elf_aarch64(&objects, bad_out).unwrap_err();
    assert!(err.to_string().contains("cannot open"));
    let _ = std::fs::remove_file(&obj);
}

fn find_section(bytes: &[u8], wanted: &str) -> (usize, usize) {
    let shoff = u64_at(bytes, 40) as usize;
    let shentsize = u16_at(bytes, 58) as usize;
    let shnum = u16_at(bytes, 60) as usize;
    let shstrndx = u16_at(bytes, 62) as usize;
    let shstr_hdr = shoff + shstrndx * shentsize;
    let shstr_off = u64_at(bytes, shstr_hdr + 24) as usize;
    for i in 0..shnum {
        let base = shoff + i * shentsize;
        let name_off = u32_at(bytes, base) as usize;
        let start = shstr_off + name_off;
        let rest = &bytes[start..];
        let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
        if &rest[..end] == wanted.as_bytes() {
            return (
                u64_at(bytes, base + 24) as usize,
                u64_at(bytes, base + 32) as usize,
            );
        }
    }
    panic!("missing section {wanted}");
}

fn patch_symbol_value(path: &PathBuf, symbol: &str, value: u64) {
    let mut bytes = std::fs::read(path).unwrap();
    let (symtab_off, symtab_size) = find_section(&bytes, ".symtab");
    let (strtab_off, strtab_size) = find_section(&bytes, ".strtab");
    let strtab = &bytes[strtab_off..strtab_off + strtab_size];
    for i in 0..symtab_size / elf::SYM_SIZE {
        let base = symtab_off + i * elf::SYM_SIZE;
        let name_off = u32_at(&bytes, base) as usize;
        let rest = &strtab[name_off..];
        let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
        if &rest[..end] == symbol.as_bytes() {
            bytes[base + 8..base + 16].copy_from_slice(&value.to_le_bytes());
            std::fs::write(path, &bytes).unwrap();
            return;
        }
    }
    panic!("symbol {symbol} not found");
}

#[test]
fn link_rejects_overflowing_symbol_values_without_panicking() {
    let obj = assemble_object(
        "overflow_symbol.o",
        "\
    .text
    .file \"o.trc\"
    .globl main
main:
    ret
",
    );
    patch_symbol_value(&obj, "main", u64::MAX);
    let out = temp_path("overflow_symbol.elf");
    let _ = std::fs::remove_file(&out);
    let objects = vec![obj.to_str().unwrap().to_string()];
    let err = link_elf_aarch64(&objects, out.to_str().unwrap()).unwrap_err();
    assert!(err.to_string().contains("out of range"));
    assert!(!out.exists());
    let _ = std::fs::remove_file(&obj);
}

#[test]
fn link_rejects_extreme_relocation_target_without_panicking() {
    let obj = assemble_object(
        "extreme_target.o",
        "\
    .text
    .file \"o.trc\"
    .globl main
main:
    bl helper
    ret
    .globl helper
helper:
    ret
",
    );
    patch_symbol_value(&obj, "helper", (i64::MAX as u64) & !3);
    let out = temp_path("extreme_target.elf");
    let _ = std::fs::remove_file(&out);
    let objects = vec![obj.to_str().unwrap().to_string()];
    let err = link_elf_aarch64(&objects, out.to_str().unwrap()).unwrap_err();
    assert!(err.to_string().contains("out of range"));
    assert!(!out.exists());
    let _ = std::fs::remove_file(&obj);
}

#[test]
fn link_rejects_overflowing_relocation_offset_without_panicking() {
    let obj = assemble_object(
        "overflow_reloc.o",
        "\
    .text
    .file \"o.trc\"
    .globl main
main:
    bl helper
    ret
    .globl helper
helper:
    ret
",
    );
    let mut bytes = std::fs::read(&obj).unwrap();
    let (rela_off, rela_size) = find_section(&bytes, ".rela.text");
    assert!(rela_size >= elf::RELA_SIZE);
    bytes[rela_off..rela_off + 8].copy_from_slice(&u64::MAX.to_le_bytes());
    std::fs::write(&obj, &bytes).unwrap();
    let out = temp_path("overflow_reloc.elf");
    let _ = std::fs::remove_file(&out);
    let objects = vec![obj.to_str().unwrap().to_string()];
    let err = link_elf_aarch64(&objects, out.to_str().unwrap()).unwrap_err();
    assert!(err.to_string().contains("outside .text"));
    assert!(!out.exists());
    let _ = std::fs::remove_file(&obj);
}
