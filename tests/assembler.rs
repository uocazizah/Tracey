#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use tracey::assembler::{assemble_aarch64, write_elf_object};
use tracey::elf;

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

fn word_at(bytes: &[u8], offset: usize) -> u32 {
    u32_at(bytes, offset)
}

#[test]
fn assemble_knapsack_of_generated_instructions() {
    let source = "\
    .text
    .file \"impl.trc\"
    .globl main
main:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    .loc 3
    mov x0, #42
    movk x0, #0, lsl #16
    b main_ret
    bl helper
main_ret:
    mov sp, x29
    ldp x29, x30, [sp], #16
    ret
";
    let result = assemble_aarch64(source);
    assert!(result.ok, "assembly failed: {}", result.error);
    assert!(result.error.is_empty());
    assert_eq!(result.text.len(), 9 * 4);
    assert_eq!(word_at(&result.text, 0), 0xA9BF_7BFD);
    assert_eq!(word_at(&result.text, 4), 0x9100_03FD);
    assert_eq!(word_at(&result.text, 8), 0xD280_0540);
    assert_eq!(word_at(&result.text, 12), 0xF2A0_0000);
    assert_eq!(word_at(&result.text, 24), 0x9100_03BF);
    assert_eq!(word_at(&result.text, 28), 0xA8C1_7BFD);
    assert_eq!(word_at(&result.text, 32), 0xD65F_03C0);

    assert_eq!(result.relocs.len(), 2);
    assert_eq!(result.relocs[0].offset, 16);
    assert_eq!(result.relocs[0].symbol, "main_ret");
    assert_eq!(result.relocs[0].r#type, 282);
    assert_eq!(result.relocs[1].offset, 20);
    assert_eq!(result.relocs[1].symbol, "helper");
    assert_eq!(result.relocs[1].r#type, 283);

    assert_eq!(result.symbols.len(), 2);
    assert_eq!(result.symbols[0].name, "main");
    assert_eq!(result.symbols[0].offset, 0);
    assert!(result.symbols[0].global);
    assert_eq!(result.symbols[1].name, "main_ret");
    assert_eq!(result.symbols[1].offset, 24);
    assert!(!result.symbols[1].global);

    assert!(result.debug_line.len() > 8);
    assert!(result.debug_abbrev.len() > 16);
    assert!(result.debug_info.len() > 16);
    let info_text = String::from_utf8_lossy(&result.debug_info);
    assert!(info_text.contains("impl.trc"));
}

#[test]
fn assemble_asciz_and_label_offsets() {
    let source = "\
    .file \"str.trc\"
    .asciz \"hi\\n\"
    .globl f
f:
    ret
";
    let result = assemble_aarch64(source);
    assert!(result.ok, "assembly failed: {}", result.error);
    assert_eq!(result.text, b"hi\n\0\xc0\x03\x5f\xd6");
    assert_eq!(result.symbols.len(), 1);
    assert_eq!(result.symbols[0].name, "f");
    assert_eq!(result.symbols[0].offset, 4);
    assert!(result.symbols[0].global);
}

#[test]
fn empty_source_is_a_valid_empty_module() {
    let result = assemble_aarch64("");
    assert!(result.ok, "assembly failed: {}", result.error);
    assert!(result.text.is_empty());
    assert!(result.symbols.is_empty());
    assert!(result.relocs.is_empty());
    assert!(!result.debug_line.is_empty());
    assert!(!result.debug_abbrev.is_empty());
    assert!(!result.debug_info.is_empty());
}

#[test]
fn invalid_instructions_produce_errors_not_panics() {
    let unknown = assemble_aarch64("bogus x0, x1\n");
    assert!(!unknown.ok);
    assert_eq!(unknown.error, "Unknown assembler instruction: bogus");
    assert!(unknown.text.is_empty());

    let bad_imm = assemble_aarch64("mov x0, #99999\n");
    assert!(!bad_imm.ok);
    assert_eq!(
        bad_imm.error,
        "mov immediate 99999 is out of range (0..65535)"
    );

    let bad_operands = assemble_aarch64("mov x0\n");
    assert!(!bad_operands.ok);
    assert_eq!(bad_operands.error, "Invalid move instruction");

    let missing_label = assemble_aarch64("adr x0, nowhere\n");
    assert!(!missing_label.ok);
    assert_eq!(missing_label.error, "Undefined assembler label: nowhere");

    let out_of_range = assemble_aarch64("add x0, x1, #5000\n");
    assert!(!out_of_range.ok);
    assert_eq!(
        out_of_range.error,
        "add immediate 5000 is out of range (0..4095)"
    );
}

#[test]
fn write_elf_object_header_and_sections() {
    let source = "\
    .text
    .file \"obj.trc\"
    .globl main
main:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    mov x0, #42
    b main_ret
main_ret:
    mov sp, x29
    ldp x29, x30, [sp], #16
    ret
";
    let result = assemble_aarch64(source);
    assert!(result.ok, "assembly failed: {}", result.error);

    let path = std::env::temp_dir().join(format!("tracey_assembler_test_{}.o", std::process::id()));
    let path_str = path.to_str().unwrap().to_string();
    let _ = std::fs::remove_file(&path);
    write_elf_object(&path_str, &result).expect("write_elf_object failed");
    let bytes = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);

    assert!(bytes.len() >= elf::EHDR_SIZE);
    assert_eq!(&bytes[0..4], b"\x7fELF");
    assert_eq!(bytes[4], 2); // ELFCLASS64
    assert_eq!(bytes[5], 1); // ELFDATA2LSB
    assert_eq!(bytes[6], 1); // EV_CURRENT
    assert_eq!(u16_at(&bytes, 16), elf::ET_REL);
    assert_eq!(u16_at(&bytes, 18), elf::EM_AARCH64);
    assert_eq!(u32_at(&bytes, 20), 1);
    assert_eq!(u16_at(&bytes, 52), 64); // e_ehsize
    assert_eq!(u16_at(&bytes, 58), 64); // e_shentsize
    assert_eq!(u16_at(&bytes, 60), 9); // e_shnum: 6 core + 3 debug
    assert_eq!(u16_at(&bytes, 62), 5); // e_shstrndx

    let shoff = u64_at(&bytes, 40) as usize;
    assert_eq!(shoff % 8, 0);
    assert_eq!(bytes.len(), shoff + 9 * elf::SHDR_SIZE);

    // Section 1: .text
    let text_hdr = shoff + elf::SHDR_SIZE;
    let text_off = u64_at(&bytes, text_hdr + 24) as usize;
    let text_size = u64_at(&bytes, text_hdr + 32) as usize;
    assert_eq!(text_size, result.text.len());
    assert_eq!(&bytes[text_off..text_off + text_size], &result.text[..]);
    assert_eq!(u32_at(&bytes, text_hdr + 4), elf::SHT_PROGBITS);
    assert_eq!(
        u64_at(&bytes, text_hdr + 8),
        elf::SHF_ALLOC | elf::SHF_EXECINSTR
    );

    // Section 2: .symtab, section 3: .strtab
    let symtab_hdr = shoff + 2 * elf::SHDR_SIZE;
    let strtab_hdr = shoff + 3 * elf::SHDR_SIZE;
    let symtab_off = u64_at(&bytes, symtab_hdr + 24) as usize;
    let symtab_size = u64_at(&bytes, symtab_hdr + 32) as usize;
    let strtab_off = u64_at(&bytes, strtab_hdr + 24) as usize;
    let strtab_size = u64_at(&bytes, strtab_hdr + 32) as usize;
    assert_eq!(symtab_size % elf::SYM_SIZE, 0);
    assert_eq!(symtab_size, 3 * elf::SYM_SIZE);
    let strtab = &bytes[strtab_off..strtab_off + strtab_size];

    let sym_entry = |idx: usize| -> usize { symtab_off + idx * elf::SYM_SIZE };
    let sym_name = |idx: usize| -> String {
        let start = u32_at(&bytes, sym_entry(idx)) as usize;
        let rest = &strtab[start..];
        let end = rest.iter().position(|&b| b == 0).unwrap();
        String::from_utf8_lossy(&rest[..end]).into_owned()
    };
    assert_eq!(sym_name(1), "main");
    assert_eq!(bytes[sym_entry(1) + 4], 0x12); // global function
    assert_eq!(u16_at(&bytes, sym_entry(1) + 6), 1);
    assert_eq!(u64_at(&bytes, sym_entry(1) + 8), 0);
    assert_eq!(sym_name(2), "main_ret");
    assert_eq!(bytes[sym_entry(2) + 4], 0x02); // local function
    assert_eq!(u64_at(&bytes, sym_entry(2) + 8), 16);

    // Section 4: .rela.text
    let rela_hdr = shoff + 4 * elf::SHDR_SIZE;
    let rela_off = u64_at(&bytes, rela_hdr + 24) as usize;
    let rela_size = u64_at(&bytes, rela_hdr + 32) as usize;
    assert_eq!(rela_size, elf::RELA_SIZE);
    assert_eq!(u64_at(&bytes, rela_off), 12);
    assert_eq!(u64_at(&bytes, rela_off + 8), (2u64 << 32) | 282);
    assert_eq!(u64_at(&bytes, rela_off + 16), 0);
}

#[test]
fn write_elf_object_reports_unwritable_path() {
    let result = assemble_aarch64("");
    assert!(result.ok);
    let missing_dir = "/tmp/opencode/tracey-no-such-dir/out.o";
    let err = write_elf_object(missing_dir, &result).unwrap_err();
    assert!(err.to_string().contains("Error: cannot open output object"));
}

#[test]
fn assemble_sign_extending_loads() {
    let source = "\
    .text
    ldrsb x0, [x0]
    ldrsb w0, [x0]
    ldrsh x0, [x0, #4]
    ldrsh w0, [x0]
    ldrsw x0, [x0, #8]
    ldrsb x0, [x29, #-8]
    ldrsh x0, [x29, #-16]
    ldrsw x0, [x29, #-8]
";
    let result = assemble_aarch64(source);
    assert!(result.ok, "assembly failed: {}", result.error);
    assert_eq!(result.text.len(), 8 * 4);
    assert_eq!(word_at(&result.text, 0), 0x3980_0000);
    assert_eq!(word_at(&result.text, 4), 0x39C0_0000);
    assert_eq!(word_at(&result.text, 8), 0x7980_0800);
    assert_eq!(word_at(&result.text, 12), 0x79C0_0000);
    assert_eq!(word_at(&result.text, 16), 0xB980_0800);
    assert_eq!(word_at(&result.text, 20), 0x389F_83A0);
    assert_eq!(word_at(&result.text, 24), 0x789F_03A0);
    assert_eq!(word_at(&result.text, 28), 0xB89F_83A0);
}

#[test]
fn assemble_scvtf_and_ucvtf_forms() {
    let source = "\
    .text
    scvtf s0, w1
    scvtf s0, x1
    scvtf d0, w1
    scvtf d0, x1
    ucvtf s0, w1
    ucvtf s0, x1
    ucvtf d0, w1
    ucvtf d0, x1
";
    let result = assemble_aarch64(source);
    assert!(result.ok, "assembly failed: {}", result.error);
    assert_eq!(result.text.len(), 8 * 4);
    assert_eq!(word_at(&result.text, 0), 0x1E22_0020);
    assert_eq!(word_at(&result.text, 4), 0x9E22_0020);
    assert_eq!(word_at(&result.text, 8), 0x1E62_0020);
    assert_eq!(word_at(&result.text, 12), 0x9E62_0020);
    assert_eq!(word_at(&result.text, 16), 0x1E23_0020);
    assert_eq!(word_at(&result.text, 20), 0x9E23_0020);
    assert_eq!(word_at(&result.text, 24), 0x1E63_0020);
    assert_eq!(word_at(&result.text, 28), 0x9E63_0020);

    let bad = assemble_aarch64("scvtf x0, w1\n");
    assert!(!bad.ok);
}

#[test]
fn assemble_data_quad_directive() {
    let source = "\
    .file \"data.trc\"
    .data
L0glob_x:
    .quad 10
L0glob_y:
    .quad 18446744073709551615
    .text
f:
    ret
";
    let result = assemble_aarch64(source);
    assert!(result.ok, "assembly failed: {}", result.error);
    let mut expected = Vec::new();
    expected.extend_from_slice(&10u64.to_le_bytes());
    expected.extend_from_slice(&u64::MAX.to_le_bytes());
    expected.extend_from_slice(&0xD65F_03C0u32.to_le_bytes());
    assert_eq!(result.text, expected);
    let x = result
        .symbols
        .iter()
        .find(|s| s.name == "L0glob_x")
        .expect("x");
    assert_eq!(x.offset, 0);
    let y = result
        .symbols
        .iter()
        .find(|s| s.name == "L0glob_y")
        .expect("y");
    assert_eq!(y.offset, 8);
}

#[test]
fn assemble_invalid_quad_is_error() {
    let result = assemble_aarch64(".data\n    .quad notanumber\n");
    assert!(!result.ok);
    assert!(result.error.contains(".quad"));
}
