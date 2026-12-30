use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=assets/aeterm.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let (machine, reloc_type) = match arch.as_str() {
        "x86_64" => (0x8664u16, 3u16),  // IMAGE_FILE_MACHINE_AMD64, IMAGE_REL_AMD64_ADDR32NB
        "aarch64" => (0xAA64u16, 2u16), // IMAGE_FILE_MACHINE_ARM64, IMAGE_REL_ARM64_ADDR32NB
        _ => return,
    };

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico_path = manifest_dir.join("assets").join("aeterm.ico");
    let ico_bytes = fs::read(&ico_path).expect("read assets/aeterm.ico");

    let coff = build_icon_coff(&ico_bytes, machine, reloc_type);
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let obj_path = out_dir.join("aeterm_icon.o");
    fs::write(&obj_path, coff).expect("write aeterm_icon.o");

    // Link only into the main `aeterm` binary so unit test harnesses stay unaffected.
    println!("cargo:rustc-link-arg-bin=aeterm={}", obj_path.display());
}

struct IcoEntry<'a> {
    dir_entry_prefix: [u8; 12],
    data: &'a [u8],
}

fn parse_ico(bytes: &[u8]) -> Vec<IcoEntry<'_>> {
    assert!(bytes.len() >= 6, "invalid ICO: too short");
    let reserved = u16::from_le_bytes([bytes[0], bytes[1]]);
    let ico_type = u16::from_le_bytes([bytes[2], bytes[3]]);
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    assert_eq!(reserved, 0, "invalid ICO reserved field");
    assert_eq!(ico_type, 1, "expected ICO type 1");
    assert!(count > 0, "ICO has no images");
    assert!(bytes.len() >= 6 + count * 16, "truncated ICO directory");

    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = 6 + i * 16;
        let mut prefix = [0u8; 12];
        prefix.copy_from_slice(&bytes[base..base + 12]);
        let size = u32::from_le_bytes([
            bytes[base + 8],
            bytes[base + 9],
            bytes[base + 10],
            bytes[base + 11],
        ]) as usize;
        let offset = u32::from_le_bytes([
            bytes[base + 12],
            bytes[base + 13],
            bytes[base + 14],
            bytes[base + 15],
        ]) as usize;
        assert!(offset + size <= bytes.len(), "truncated ICO image blob");
        out.push(IcoEntry {
            dir_entry_prefix: prefix,
            data: &bytes[offset..offset + size],
        });
    }
    out
}

fn push_res_dir_header(buf: &mut Vec<u8>, id_entries: u16) {
    buf.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    buf.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    buf.extend_from_slice(&0u16.to_le_bytes()); // MajorVersion
    buf.extend_from_slice(&0u16.to_le_bytes()); // MinorVersion
    buf.extend_from_slice(&0u16.to_le_bytes()); // NumberOfNamedEntries
    buf.extend_from_slice(&id_entries.to_le_bytes()); // NumberOfIdEntries
}

fn align4(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}

/// Generates a minimal Windows COFF object containing a valid `.rsrc` section with
/// `RT_ICON` (3) entries and an `RT_GROUP_ICON` (14) entry, requiring no `rc.exe`/`windres`.
fn build_icon_coff(ico_bytes: &[u8], machine: u16, reloc_type: u16) -> Vec<u8> {
    let entries = parse_ico(ico_bytes);
    let n = entries.len();

    // Build GRPICONDIR payload for RT_GROUP_ICON ID 1.
    let mut grp = Vec::with_capacity(6 + n * 14);
    grp.extend_from_slice(&0u16.to_le_bytes()); // idReserved
    grp.extend_from_slice(&1u16.to_le_bytes()); // idType (icon)
    grp.extend_from_slice(&(n as u16).to_le_bytes()); // idCount
    for (i, entry) in entries.iter().enumerate() {
        grp.extend_from_slice(&entry.dir_entry_prefix);
        grp.extend_from_slice(&((i + 1) as u16).to_le_bytes()); // nID
    }

    // Precompute exact section offsets inside `.rsrc`.
    let root_off = 0usize;
    let root_size = 16 + 2 * 8; // RT_ICON (3) and RT_GROUP_ICON (14)

    let rt_icon_dir_off = root_off + root_size;
    let rt_icon_dir_size = 16 + n * 8;

    let rt_grp_dir_off = rt_icon_dir_off + rt_icon_dir_size;
    let rt_grp_dir_size = 16 + 8;

    let lang_dirs_off = rt_grp_dir_off + rt_grp_dir_size;
    let lang_dir_size = 16 + 8; // single language entry (0x0409)
    let icon_lang_off = |i: usize| lang_dirs_off + i * lang_dir_size;
    let grp_lang_off = lang_dirs_off + n * lang_dir_size;

    let data_entries_off = grp_lang_off + lang_dir_size;
    let data_entry_size = 16;
    let icon_data_entry_off = |i: usize| data_entries_off + i * data_entry_size;
    let grp_data_entry_off = data_entries_off + n * data_entry_size;

    let blobs_start = grp_data_entry_off + data_entry_size;

    let mut rsrc = Vec::with_capacity(blobs_start + ico_bytes.len() + grp.len() + 64);

    // Level 1: Root directory (sorted ascending: 3 then 14).
    push_res_dir_header(&mut rsrc, 2);
    rsrc.extend_from_slice(&3u32.to_le_bytes()); // RT_ICON
    rsrc.extend_from_slice(&(0x8000_0000u32 | rt_icon_dir_off as u32).to_le_bytes());
    rsrc.extend_from_slice(&14u32.to_le_bytes()); // RT_GROUP_ICON
    rsrc.extend_from_slice(&(0x8000_0000u32 | rt_grp_dir_off as u32).to_le_bytes());

    // Level 2: RT_ICON entries (IDs 1..=N).
    push_res_dir_header(&mut rsrc, n as u16);
    for i in 0..n {
        rsrc.extend_from_slice(&((i + 1) as u32).to_le_bytes());
        rsrc.extend_from_slice(&(0x8000_0000u32 | icon_lang_off(i) as u32).to_le_bytes());
    }

    // Level 2: RT_GROUP_ICON entry (ID 1).
    push_res_dir_header(&mut rsrc, 1);
    rsrc.extend_from_slice(&1u32.to_le_bytes());
    rsrc.extend_from_slice(&(0x8000_0000u32 | grp_lang_off as u32).to_le_bytes());

    // Level 3: Language directories (en-US = 0x0409) pointing to leaf data entries.
    const LANG_EN_US: u32 = 0x0409;
    for i in 0..n {
        push_res_dir_header(&mut rsrc, 1);
        rsrc.extend_from_slice(&LANG_EN_US.to_le_bytes());
        rsrc.extend_from_slice(&(icon_data_entry_off(i) as u32).to_le_bytes());
    }
    push_res_dir_header(&mut rsrc, 1);
    rsrc.extend_from_slice(&LANG_EN_US.to_le_bytes());
    rsrc.extend_from_slice(&(grp_data_entry_off as u32).to_le_bytes());

    // Reserve IMAGE_RESOURCE_DATA_ENTRY slots.
    debug_assert_eq!(rsrc.len(), data_entries_off);
    rsrc.resize(blobs_start, 0);

    // Append raw icon blobs + group icon blob (4-byte aligned) and fill data entries.
    let mut relocs = Vec::with_capacity(n + 1);
    for (i, entry) in entries.iter().enumerate() {
        align4(&mut rsrc);
        let blob_off = rsrc.len() as u32;
        rsrc.extend_from_slice(entry.data);
        let de = icon_data_entry_off(i);
        rsrc[de..de + 4].copy_from_slice(&blob_off.to_le_bytes());
        rsrc[de + 4..de + 8].copy_from_slice(&(entry.data.len() as u32).to_le_bytes());
        relocs.push(de as u32);
    }
    align4(&mut rsrc);
    let grp_blob_off = rsrc.len() as u32;
    rsrc.extend_from_slice(&grp);
    rsrc[grp_data_entry_off..grp_data_entry_off + 4]
        .copy_from_slice(&grp_blob_off.to_le_bytes());
    rsrc[grp_data_entry_off + 4..grp_data_entry_off + 8]
        .copy_from_slice(&(grp.len() as u32).to_le_bytes());
    relocs.push(grp_data_entry_off as u32);

    // Assemble minimal COFF object.
    let raw_data_off = 20 + 40; // IMAGE_FILE_HEADER + 1 IMAGE_SECTION_HEADER
    let reloc_off = raw_data_off + rsrc.len();
    let symtab_off = reloc_off + relocs.len() * 10;

    let mut obj = Vec::with_capacity(symtab_off + 18 + 4);
    // IMAGE_FILE_HEADER (20 bytes)
    obj.extend_from_slice(&machine.to_le_bytes());
    obj.extend_from_slice(&1u16.to_le_bytes()); // NumberOfSections
    obj.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    obj.extend_from_slice(&(symtab_off as u32).to_le_bytes()); // PointerToSymbolTable
    obj.extend_from_slice(&1u32.to_le_bytes()); // NumberOfSymbols
    obj.extend_from_slice(&0u16.to_le_bytes()); // SizeOfOptionalHeader
    obj.extend_from_slice(&0u16.to_le_bytes()); // Characteristics

    // IMAGE_SECTION_HEADER (40 bytes)
    obj.extend_from_slice(b".rsrc\0\0\0");
    obj.extend_from_slice(&0u32.to_le_bytes()); // VirtualSize
    obj.extend_from_slice(&0u32.to_le_bytes()); // VirtualAddress
    obj.extend_from_slice(&(rsrc.len() as u32).to_le_bytes()); // SizeOfRawData
    obj.extend_from_slice(&(raw_data_off as u32).to_le_bytes()); // PointerToRawData
    obj.extend_from_slice(&(reloc_off as u32).to_le_bytes()); // PointerToRelocations
    obj.extend_from_slice(&0u32.to_le_bytes()); // PointerToLinenumbers
    obj.extend_from_slice(&(relocs.len() as u16).to_le_bytes()); // NumberOfRelocations
    obj.extend_from_slice(&0u16.to_le_bytes()); // NumberOfLinenumbers
    obj.extend_from_slice(&0x4000_0040u32.to_le_bytes()); // IMAGE_SCN_CNT_INITIALIZED_DATA | IMAGE_SCN_MEM_READ

    // Section raw data
    obj.extend_from_slice(&rsrc);

    // Relocation entries (10 bytes each) referencing `.rsrc` section symbol (index 0).
    for va in relocs {
        obj.extend_from_slice(&va.to_le_bytes());
        obj.extend_from_slice(&0u32.to_le_bytes()); // SymbolTableIndex = 0
        obj.extend_from_slice(&reloc_type.to_le_bytes());
    }

    // Symbol table entry (18 bytes) for `.rsrc` section.
    obj.extend_from_slice(b".rsrc\0\0\0");
    obj.extend_from_slice(&0u32.to_le_bytes()); // Value
    obj.extend_from_slice(&1i16.to_le_bytes()); // SectionNumber (1-based)
    obj.extend_from_slice(&0u16.to_le_bytes()); // Type
    obj.push(3u8); // IMAGE_SYM_CLASS_STATIC
    obj.push(0u8); // NumberOfAuxSymbols

    // Empty string table (4-byte size prefix).
    obj.extend_from_slice(&4u32.to_le_bytes());

    obj
}
