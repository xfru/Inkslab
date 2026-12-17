use std::path::{Path, PathBuf};

const MANIFEST_MASTER: &[u8] = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="2.0.0.0" processorArchitecture="amd64" name="Inkscod.InksLab.Master" type="win32"/>
  <description>InksLab Dashboard Inventaris dan Kendali Daya Laboratorium</description>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity
        type="win32"
        name="Microsoft.Windows.Common-Controls"
        version="6.0.0.0"
        processorArchitecture="*"
        publicKeyToken="6595b64144ccf1df"
        language="*"
      />
    </dependentAssembly>
  </dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, System</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#;

const MANIFEST_AGENT: &[u8] = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="2.0.0.0" processorArchitecture="amd64" name="Inkscod.InksLab.Agent" type="win32"/>
  <description>InksLab Agent Inventaris Perangkat Keras Laboratorium</description>
</assembly>
"#;

/// Membuat gambar ikon 32-bit BGRA (DIB bottom-up + AND mask) bergaya modern InksLab:
/// Kotak sudut membulat bergradasi Primary (#5A81FA) -> Secondary (#2B308B) sesuai Style Guide.
fn generate_icon_dib(size: u32) -> Vec<u8> {
    let mut pixels = vec![[0u8; 4]; (size * size) as usize];
    let s = size as f32;
    let radius = s * 0.24;
    let margin = s * 0.04;

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;

            let cx = (fx - s * 0.5).abs() - (s * 0.5 - margin - radius);
            let cy = (fy - s * 0.5).abs() - (s * 0.5 - margin - radius);
            let dist =
                (cx.max(0.0).powi(2) + cy.max(0.0).powi(2)).sqrt() + cx.max(cy).min(0.0) - radius;

            let alpha = (0.5 - dist).clamp(0.0, 1.0);
            if alpha <= 0.0 {
                continue;
            }

            // Gradasi monokrom hitam-obsidian InksLab (#18181B -> #09090B)
            let t = ((fx * 0.4 + fy * 0.9) / (1.3 * s)).clamp(0.0, 1.0);
            let mut r = 28.0 * (1.0 - t) + 9.0 * t;
            let mut g = 28.0 * (1.0 - t) + 9.0 * t;
            let mut b = 32.0 * (1.0 - t) + 11.0 * t;

            // Subtle white rim highlight at top edge
            if dist > -1.4 && fy < s * 0.48 {
                let glow = (1.4 + dist).clamp(0.0, 1.0) * 0.18;
                r = (r + 255.0 * glow).min(255.0);
                g = (g + 255.0 * glow).min(255.0);
                b = (b + 255.0 * glow).min(255.0);
            }

            let nx = fx / s;
            let ny = fy / s;

            // Bingkai Monitor Lab (#FFFFFF) & layar dalam (#09090B) + titik live hijau (#22C55E)
            let in_monitor_outer = (0.19..=0.81).contains(&nx) && (0.21..=0.67).contains(&ny);
            let in_monitor_inner = (0.25..=0.75).contains(&nx) && (0.27..=0.61).contains(&ny);
            let in_stand_neck = (0.45..=0.55).contains(&nx) && (0.67..=0.75).contains(&ny);
            let in_stand_base = (0.33..=0.67).contains(&nx) && (0.75..=0.81).contains(&ny);

            // Monogram garis "I L" geometris putih di dalam layar
            let in_i = (0.34..=0.40).contains(&nx) && (0.33..=0.55).contains(&ny);
            let in_l_v = (0.47..=0.53).contains(&nx) && (0.33..=0.55).contains(&ny);
            let in_l_h = (0.47..=0.64).contains(&nx) && (0.49..=0.55).contains(&ny);

            // Titik status live hijau emerald (#22C55E) di pojok kanan atas layar
            let dx_dot = nx - 0.65;
            let dy_dot = ny - 0.36;
            let dist_dot = (dx_dot * dx_dot + dy_dot * dy_dot).sqrt();
            let in_live_dot = dist_dot <= 0.055;

            if (in_monitor_outer && !in_monitor_inner) || in_stand_neck || in_stand_base {
                r = 255.0;
                g = 255.0;
                b = 255.0;
            } else if in_monitor_inner {
                r = 12.0;
                g = 12.0;
                b = 14.0;
                if in_i || in_l_v || in_l_h {
                    r = 255.0;
                    g = 255.0;
                    b = 255.0;
                } else if in_live_dot {
                    r = 34.0;
                    g = 197.0;
                    b = 94.0;
                }
            }

            let a_u8 = (alpha * 255.0).round() as u8;
            let flipped_y = size - 1 - y;
            let idx = (flipped_y * size + x) as usize;
            pixels[idx] = [b.round() as u8, g.round() as u8, r.round() as u8, a_u8];
        }
    }

    let mask_stride = size.div_ceil(32) * 4;
    let mask_size = mask_stride * size;
    let img_size = size * size * 4 + mask_size;

    let mut dib = Vec::with_capacity(40 + img_size as usize);
    // BITMAPINFOHEADER (40 byte)
    dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
    dib.extend_from_slice(&(size as i32).to_le_bytes()); // biWidth
    dib.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // biHeight (2x untuk XOR + AND mask)
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    dib.extend_from_slice(&img_size.to_le_bytes()); // biSizeImage
    dib.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    dib.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    for px in &pixels {
        dib.extend_from_slice(px);
    }
    // AND mask (semua 0 karena alpha channel 32-bit sudah menangani transparansi penuh)
    dib.resize(dib.len() + mask_size as usize, 0);
    dib
}

/// Membuat struktur GRPICONDIR (RT_GROUP_ICON) yang merujuk ke RT_ICON ID 1 dan ID 2.
fn generate_group_icon(dib_48: &[u8], dib_16: &[u8]) -> Vec<u8> {
    let mut grp = Vec::new();
    grp.extend_from_slice(&0u16.to_le_bytes()); // idReserved = 0
    grp.extend_from_slice(&1u16.to_le_bytes()); // idType = 1 (ICON)
    grp.extend_from_slice(&2u16.to_le_bytes()); // idCount = 2

    // Entry 1: 48x48 -> RT_ICON ID 1
    grp.push(48); // bWidth
    grp.push(48); // bHeight
    grp.push(0); // bColorCount
    grp.push(0); // bReserved
    grp.extend_from_slice(&1u16.to_le_bytes()); // wPlanes
    grp.extend_from_slice(&32u16.to_le_bytes()); // wBitCount
    grp.extend_from_slice(&(dib_48.len() as u32).to_le_bytes()); // dwBytesInRes
    grp.extend_from_slice(&1u16.to_le_bytes()); // nID = 1

    // Entry 2: 16x16 -> RT_ICON ID 2
    grp.push(16);
    grp.push(16);
    grp.push(0);
    grp.push(0);
    grp.extend_from_slice(&1u16.to_le_bytes());
    grp.extend_from_slice(&32u16.to_le_bytes());
    grp.extend_from_slice(&(dib_16.len() as u32).to_le_bytes());
    grp.extend_from_slice(&2u16.to_le_bytes()); // nID = 2

    grp
}

/// Menyimpan berkas `.ico` standar ke disk (berguna untuk shortcut / installer / aset rilis).
fn write_ico_file(path: &Path, dib_48: &[u8], dib_16: &[u8]) {
    let mut ico = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&2u16.to_le_bytes());

    let offset_48: u32 = 6 + 16 * 2;
    let offset_16: u32 = offset_48 + dib_48.len() as u32;

    // Entry 48x48
    ico.push(48);
    ico.push(48);
    ico.push(0);
    ico.push(0);
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&32u16.to_le_bytes());
    ico.extend_from_slice(&(dib_48.len() as u32).to_le_bytes());
    ico.extend_from_slice(&offset_48.to_le_bytes());

    // Entry 16x16
    ico.push(16);
    ico.push(16);
    ico.push(0);
    ico.push(0);
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&32u16.to_le_bytes());
    ico.extend_from_slice(&(dib_16.len() as u32).to_le_bytes());
    ico.extend_from_slice(&offset_16.to_le_bytes());

    ico.extend_from_slice(dib_48);
    ico.extend_from_slice(dib_16);
    let _ = std::fs::write(path, ico);
}

fn push_utf16_z(buf: &mut Vec<u8>, s: &str) {
    for u in s.encode_utf16() {
        buf.extend_from_slice(&u.to_le_bytes());
    }
    buf.extend_from_slice(&0u16.to_le_bytes());
}

fn align4(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}

fn build_version_node(key: &str, value: &[u8], is_text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut node = Vec::new();
    node.extend_from_slice(&0u16.to_le_bytes()); // wLength (diisi di akhir)
    let val_len = if is_text {
        (value.len() / 2) as u16
    } else {
        value.len() as u16
    };
    node.extend_from_slice(&val_len.to_le_bytes()); // wValueLength
    node.extend_from_slice(&(u16::from(is_text)).to_le_bytes()); // wType (1 = text, 0 = binary)
    push_utf16_z(&mut node, key);
    align4(&mut node);
    if !value.is_empty() {
        node.extend_from_slice(value);
        align4(&mut node);
    }
    for ch in children {
        node.extend_from_slice(ch);
        align4(&mut node);
    }
    let total_len = node.len() as u16;
    node[0..2].copy_from_slice(&total_len.to_le_bytes());
    node
}

/// Membuat struktur biner VS_VERSION_INFO (RT_VERSION = 16) untuk tab "Details" Properties Windows Explorer.
fn generate_version_info(file_desc: &str, internal_name: &str, orig_filename: &str) -> Vec<u8> {
    // VS_FIXEDFILEINFO (52 byte)
    let mut fixed = Vec::with_capacity(52);
    fixed.extend_from_slice(&0xFEEF_04BDu32.to_le_bytes()); // dwSignature
    fixed.extend_from_slice(&0x0001_0000u32.to_le_bytes()); // dwStrucVersion
    fixed.extend_from_slice(&0x0002_0000u32.to_le_bytes()); // dwFileVersionMS (2.0)
    fixed.extend_from_slice(&0x0000_0000u32.to_le_bytes()); // dwFileVersionLS (0.0)
    fixed.extend_from_slice(&0x0002_0000u32.to_le_bytes()); // dwProductVersionMS (2.0)
    fixed.extend_from_slice(&0x0000_0000u32.to_le_bytes()); // dwProductVersionLS (0.0)
    fixed.extend_from_slice(&0x0000_003Fu32.to_le_bytes()); // dwFileFlagsMask
    fixed.extend_from_slice(&0x0000_0000u32.to_le_bytes()); // dwFileFlags
    fixed.extend_from_slice(&0x0004_0004u32.to_le_bytes()); // dwFileOS = VOS_NT_WINDOWS32
    fixed.extend_from_slice(&0x0000_0001u32.to_le_bytes()); // dwFileType = VFT_APP
    fixed.extend_from_slice(&0x0000_0000u32.to_le_bytes()); // dwFileSubtype
    fixed.extend_from_slice(&0u32.to_le_bytes()); // dwFileDateMS
    fixed.extend_from_slice(&0u32.to_le_bytes()); // dwFileDateLS

    let str_entry = |k: &str, v: &str| -> Vec<u8> {
        let mut val_utf16 = Vec::new();
        push_utf16_z(&mut val_utf16, v);
        build_version_node(k, &val_utf16, true, &[])
    };

    let strings = vec![
        str_entry("CompanyName", "InksLab Project"),
        str_entry("FileDescription", file_desc),
        str_entry("FileVersion", "2.0.0.0"),
        str_entry("InternalName", internal_name),
        str_entry(
            "LegalCopyright",
            "Copyright (c) 2026 InksLab. All rights reserved.",
        ),
        str_entry("OriginalFilename", orig_filename),
        str_entry("ProductName", "InksLab - Sistem Manajemen Laboratorium"),
        str_entry("ProductVersion", "2.0.0"),
    ];

    // 040904B0 = English (US), Unicode (1200)
    let string_table = build_version_node("040904B0", &[], true, &strings);
    let string_file_info = build_version_node("StringFileInfo", &[], true, &[string_table]);

    // Translation: 0x0409 (1033), 0x04B0 (1200)
    let mut trans_val = Vec::new();
    trans_val.extend_from_slice(&0x0409u16.to_le_bytes());
    trans_val.extend_from_slice(&0x04B0u16.to_le_bytes());
    let var_node = build_version_node("Translation", &trans_val, false, &[]);
    let var_file_info = build_version_node("VarFileInfo", &[], true, &[var_node]);

    build_version_node(
        "VS_VERSION_INFO",
        &fixed,
        false,
        &[string_file_info, var_file_info],
    )
}

struct ResItem {
    res_type: u32,
    res_id: u32,
    data: Vec<u8>,
}

type ResGroup = (u32, Vec<(u32, Vec<u8>)>);

/// Menulis objek COFF x86_64 dengan tabel resource lengkap (harus terurut berdasarkan Type lalu ID).
fn write_resources_coff(path: &Path, mut items: Vec<ResItem>) {
    items.sort_by_key(|it| (it.res_type, it.res_id));

    // Kelompokkan berdasarkan res_type
    let mut groups: Vec<ResGroup> = Vec::new();
    for it in items {
        if let Some(last) = groups.last_mut() {
            if last.0 == it.res_type {
                last.1.push((it.res_id, it.data));
                continue;
            }
        }
        groups.push((it.res_type, vec![(it.res_id, it.data)]));
    }

    let num_types = groups.len();
    let total_items: usize = groups.iter().map(|g| g.1.len()).sum();

    // Hitung ukuran setiap level di .rsrc$01:
    // Root directory: 16 + 8 * num_types
    // Level 2 (satu tabel per Type): sum(16 + 8 * group.len())
    // Level 3 (satu tabel bahasa 0x0409 per item): total_items * (16 + 8)
    // Data entries: total_items * 16
    let root_size = 16 + 8 * num_types;
    let mut lvl2_offsets = Vec::with_capacity(num_types);
    let mut cur_off = root_size;
    for (_, grp) in &groups {
        lvl2_offsets.push(cur_off);
        cur_off += 16 + 8 * grp.len();
    }
    let lvl3_start = cur_off;
    let data_entries_start = lvl3_start + total_items * 24;

    let mut rsrc1 = Vec::with_capacity(data_entries_start + total_items * 16);

    // 1. Root Directory (Type level)
    rsrc1.extend_from_slice(&[0u8; 12]);
    rsrc1.extend_from_slice(&0u16.to_le_bytes());
    rsrc1.extend_from_slice(&(num_types as u16).to_le_bytes());
    for (i, (rtype, _)) in groups.iter().enumerate() {
        rsrc1.extend_from_slice(&rtype.to_le_bytes());
        rsrc1.extend_from_slice(&(0x8000_0000u32 | (lvl2_offsets[i] as u32)).to_le_bytes());
    }

    // 2. Level 2 Directories (Name/ID level per Type)
    let mut flat_idx = 0usize;
    for (_, grp) in &groups {
        rsrc1.extend_from_slice(&[0u8; 12]);
        rsrc1.extend_from_slice(&0u16.to_le_bytes());
        rsrc1.extend_from_slice(&(grp.len() as u16).to_le_bytes());
        for (rid, _) in grp {
            let lvl3_off = lvl3_start + flat_idx * 24;
            rsrc1.extend_from_slice(&rid.to_le_bytes());
            rsrc1.extend_from_slice(&(0x8000_0000u32 | (lvl3_off as u32)).to_le_bytes());
            flat_idx += 1;
        }
    }

    // 3. Level 3 Directories (Language 0x0409 per item)
    for i in 0..total_items {
        let entry_off = data_entries_start + i * 16;
        rsrc1.extend_from_slice(&[0u8; 12]);
        rsrc1.extend_from_slice(&0u16.to_le_bytes());
        rsrc1.extend_from_slice(&1u16.to_le_bytes());
        rsrc1.extend_from_slice(&0x0409u32.to_le_bytes());
        rsrc1.extend_from_slice(&(entry_off as u32).to_le_bytes());
    }

    // 4. Data Entries & .rsrc$02 payload + Relocations
    let mut rsrc2 = Vec::new();
    let mut relocs = Vec::with_capacity(total_items * 10);

    let mut item_idx = 0usize;
    for (_, grp) in &groups {
        for (_, payload) in grp {
            while !rsrc2.len().is_multiple_of(8) {
                rsrc2.push(0);
            }
            let payload_off = rsrc2.len() as u32;
            rsrc2.extend_from_slice(payload);

            let entry_rva_pos = (data_entries_start + item_idx * 16) as u32;
            // Offset di dalam .rsrc$02 ditulis sebagai addend pada field OffsetToData
            rsrc1.extend_from_slice(&payload_off.to_le_bytes());
            rsrc1.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            rsrc1.extend_from_slice(&0u32.to_le_bytes());
            rsrc1.extend_from_slice(&0u32.to_le_bytes());

            // COFF Relocation: IMAGE_REL_AMD64_ADDR32NB (0x0003) terhadap simbol 1 (.rsrc$02)
            relocs.extend_from_slice(&entry_rva_pos.to_le_bytes());
            relocs.extend_from_slice(&1u32.to_le_bytes());
            relocs.extend_from_slice(&0x0003u16.to_le_bytes());

            item_idx += 1;
        }
    }
    while !rsrc2.len().is_multiple_of(8) {
        rsrc2.push(0);
    }

    let off_sec1_data: u32 = 100;
    let off_sec1_reloc: u32 = off_sec1_data + rsrc1.len() as u32;
    let off_sec2_data: u32 = off_sec1_reloc + relocs.len() as u32;
    let off_symtab: u32 = off_sec2_data + rsrc2.len() as u32;

    let mut obj = Vec::new();
    // COFF File Header
    obj.extend_from_slice(&0x8664u16.to_le_bytes()); // AMD64
    obj.extend_from_slice(&2u16.to_le_bytes()); // 2 sections
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&off_symtab.to_le_bytes());
    obj.extend_from_slice(&2u32.to_le_bytes()); // 2 symbols
    obj.extend_from_slice(&0u16.to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());

    let sec_flags: u32 = 0x4040_0040;

    // Section 1: .rsrc$01
    obj.extend_from_slice(b".rsrc$01");
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&(rsrc1.len() as u32).to_le_bytes());
    obj.extend_from_slice(&off_sec1_data.to_le_bytes());
    obj.extend_from_slice(&off_sec1_reloc.to_le_bytes());
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&(total_items as u16).to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());
    obj.extend_from_slice(&sec_flags.to_le_bytes());

    // Section 2: .rsrc$02
    obj.extend_from_slice(b".rsrc$02");
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&(rsrc2.len() as u32).to_le_bytes());
    obj.extend_from_slice(&off_sec2_data.to_le_bytes());
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());
    obj.extend_from_slice(&sec_flags.to_le_bytes());

    obj.extend_from_slice(&rsrc1);
    obj.extend_from_slice(&relocs);
    obj.extend_from_slice(&rsrc2);

    // Symbols
    obj.extend_from_slice(b".rsrc$01");
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&1i16.to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());
    obj.push(3);
    obj.push(0);

    obj.extend_from_slice(b".rsrc$02");
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&2i16.to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());
    obj.push(3);
    obj.push(0);

    // Empty string table
    obj.extend_from_slice(&4u32.to_le_bytes());

    std::fs::write(path, obj).expect("gagal menulis objek resource COFF");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    let dib_48 = generate_icon_dib(48);
    let dib_16 = generate_icon_dib(16);
    let grp_icon = generate_group_icon(&dib_48, &dib_16);

    // Simpan InksLab.ico di folder native/assets jika memungkinkan
    if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        let ico_path = PathBuf::from(manifest_dir).join("InksLab.ico");
        write_ico_file(&ico_path, &dib_48, &dib_16);
    }

    // Resource untuk InksLab.exe (Master): RT_ICON (3), RT_GROUP_ICON (14), RT_VERSION (16), RT_MANIFEST (24)
    let master_obj = out_dir.join("inkslab_master_res.obj");
    write_resources_coff(
        &master_obj,
        vec![
            ResItem {
                res_type: 3,
                res_id: 1,
                data: dib_48.clone(),
            },
            ResItem {
                res_type: 3,
                res_id: 2,
                data: dib_16.clone(),
            },
            ResItem {
                res_type: 14,
                res_id: 1,
                data: grp_icon.clone(),
            },
            ResItem {
                res_type: 16,
                res_id: 1,
                data: generate_version_info(
                    "InksLab Dashboard Inventaris & Kendali Daya Laboratorium",
                    "InksLab",
                    "InksLab.exe",
                ),
            },
            ResItem {
                res_type: 24,
                res_id: 1,
                data: MANIFEST_MASTER.to_vec(),
            },
        ],
    );
    println!("cargo:rustc-link-arg-bin=InksLab={}", master_obj.display());

    // Resource untuk InksLab-Agent.exe (Agent): Ikon + Version Info + Manifest
    let agent_obj = out_dir.join("inkslab_agent_res.obj");
    write_resources_coff(
        &agent_obj,
        vec![
            ResItem {
                res_type: 3,
                res_id: 1,
                data: dib_48,
            },
            ResItem {
                res_type: 3,
                res_id: 2,
                data: dib_16,
            },
            ResItem {
                res_type: 14,
                res_id: 1,
                data: grp_icon,
            },
            ResItem {
                res_type: 16,
                res_id: 1,
                data: generate_version_info(
                    "InksLab Agent Pemantau Perangkat Keras Laboratorium",
                    "InksLab-Agent",
                    "InksLab-Agent.exe",
                ),
            },
            ResItem {
                res_type: 24,
                res_id: 1,
                data: MANIFEST_AGENT.to_vec(),
            },
        ],
    );
    println!(
        "cargo:rustc-link-arg-bin=InksLab-Agent={}",
        agent_obj.display()
    );
}
