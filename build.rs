use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn find_webview2_loader(build_dir: &Path, arch_folder: &str) -> Option<PathBuf> {
    if let Ok(entries) = fs::read_dir(build_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if s.starts_with("webview2-com-sys") {
                // Support both legacy `build/webview2-com-sys-<hash>/out` and Cargo `build/webview2-com-sys/<hash>/out`.
                let direct = entry
                    .path()
                    .join("out")
                    .join(arch_folder)
                    .join("WebView2Loader.dll");
                if direct.is_file() {
                    return Some(direct);
                }
                if let Ok(sub) = fs::read_dir(entry.path()) {
                    for s_entry in sub.flatten() {
                        let nested = s_entry
                            .path()
                            .join("out")
                            .join(arch_folder)
                            .join("WebView2Loader.dll");
                        if nested.is_file() {
                            return Some(nested);
                        }
                    }
                }
            }
        }
    }

    let cargo_home = env::var("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|_| env::var("USERPROFILE").map(|p| PathBuf::from(p).join(".cargo")))
        .ok()?;
    let reg_src = cargo_home.join("registry").join("src");
    let indexes = fs::read_dir(reg_src).ok()?;
    for index in indexes.flatten() {
        let crates = fs::read_dir(index.path()).ok()?;
        for krate in crates.flatten() {
            if krate
                .file_name()
                .to_string_lossy()
                .starts_with("webview2-com-sys-")
            {
                let candidate = krate.path().join(arch_folder).join("WebView2Loader.dll");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn find_profile_dir(out_dir: &Path) -> Option<PathBuf> {
    out_dir
        .ancestors()
        .find(|p| {
            let is_profile = matches!(
                p.file_name().and_then(|n| n.to_str()),
                Some("debug" | "release")
            );
            is_profile && p.join("build").is_dir()
        })
        .map(|p| p.to_path_buf())
}

fn write_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn write_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn align4(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}

/// Emits a valid x86_64 COFF `.rsrc` object embedding `assets/proton.ico` (`RT_ICON` + `RT_GROUP_ICON` #1)
/// so Windows Explorer, Alt+Tab, and `LoadImageW` display Proton's icon without external `windres`/`rc.exe`.
fn emit_icon_coff_object(ico_path: &Path, obj_path: &Path) -> std::result::Result<(), String> {
    let raw = fs::read(ico_path).map_err(|e| format!("read ico: {e}"))?;
    if raw.len() < 6 {
        return Err("ico too short".into());
    }
    let count = u16::from_le_bytes([raw[4], raw[5]]) as usize;
    if count == 0 || raw.len() < 6 + count * 16 {
        return Err("invalid ico header".into());
    }

    struct Frame<'a> {
        dir_entry: [u8; 12],
        bytes: &'a [u8],
    }

    let mut frames = Vec::with_capacity(count);
    for i in 0..count {
        let base = 6 + i * 16;
        let size = u32::from_le_bytes(raw[base + 8..base + 12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(raw[base + 12..base + 16].try_into().unwrap()) as usize;
        if offset + size > raw.len() {
            return Err("ico frame out of bounds".into());
        }
        let mut dir_entry = [0u8; 12];
        dir_entry.copy_from_slice(&raw[base..base + 12]);
        frames.push(Frame {
            dir_entry,
            bytes: &raw[offset..offset + size],
        });
    }

    let mut grp_payload = Vec::with_capacity(6 + count * 14);
    write_u16(&mut grp_payload, 0);
    write_u16(&mut grp_payload, 1);
    write_u16(&mut grp_payload, count as u16);
    for (idx, frame) in frames.iter().enumerate() {
        grp_payload.extend_from_slice(&frame.dir_entry);
        write_u16(&mut grp_payload, (idx + 1) as u16);
    }

    // Resource directory layout inside `.rsrc`:
    // 1. Root directory (2 entries: RT_ICON=3, RT_GROUP_ICON=14)
    // 2. RT_ICON dir (count entries: IDs 1..=count)
    // 3. RT_GROUP_ICON dir (1 entry: ID 1)
    // 4. count + 1 Language directories (each 1 entry: 0x0409)
    // 5. count + 1 IMAGE_RESOURCE_DATA_ENTRY structs (16 bytes each)
    // 6. Payloads (aligned to 4 bytes)
    let root_dir_off = 0usize;
    let icon_dir_off = 16 + 2 * 8;
    let group_dir_off = icon_dir_off + 16 + count * 8;
    let lang_dirs_off = group_dir_off + 16 + 8;
    let data_entries_off = lang_dirs_off + (count + 1) * (16 + 8);
    let mut payloads_off = data_entries_off + (count + 1) * 16;

    let mut rsrc = vec![0u8; payloads_off];

    let write_dir_head = |buf: &mut [u8], off: usize, num_id: u16| {
        buf[off + 14..off + 16].copy_from_slice(&num_id.to_le_bytes());
    };
    let write_dir_entry = |buf: &mut [u8], off: usize, id: u32, val: u32| {
        buf[off..off + 4].copy_from_slice(&id.to_le_bytes());
        buf[off + 4..off + 8].copy_from_slice(&val.to_le_bytes());
    };

    // Root dir: type 3 (RT_ICON) and type 14 (RT_GROUP_ICON)
    write_dir_head(&mut rsrc, root_dir_off, 2);
    write_dir_entry(
        &mut rsrc,
        root_dir_off + 16,
        3,
        0x8000_0000 | (icon_dir_off as u32),
    );
    write_dir_entry(
        &mut rsrc,
        root_dir_off + 24,
        14,
        0x8000_0000 | (group_dir_off as u32),
    );

    // RT_ICON dir + lang dirs
    write_dir_head(&mut rsrc, icon_dir_off, count as u16);
    for i in 0..count {
        let lang_off = lang_dirs_off + i * 24;
        let data_entry_off = data_entries_off + i * 16;
        write_dir_entry(
            &mut rsrc,
            icon_dir_off + 16 + i * 8,
            (i + 1) as u32,
            0x8000_0000 | (lang_off as u32),
        );
        write_dir_head(&mut rsrc, lang_off, 1);
        write_dir_entry(&mut rsrc, lang_off + 16, 0x0409, data_entry_off as u32);
    }

    // RT_GROUP_ICON dir + lang dir
    let grp_lang_off = lang_dirs_off + count * 24;
    let grp_data_entry_off = data_entries_off + count * 16;
    write_dir_head(&mut rsrc, group_dir_off, 1);
    write_dir_entry(
        &mut rsrc,
        group_dir_off + 16,
        1,
        0x8000_0000 | (grp_lang_off as u32),
    );
    write_dir_head(&mut rsrc, grp_lang_off, 1);
    write_dir_entry(
        &mut rsrc,
        grp_lang_off + 16,
        0x0409,
        grp_data_entry_off as u32,
    );

    // Append payloads and record offsets + sizes + relocations
    let mut reloc_targets = Vec::with_capacity(count + 1);
    for (i, frame) in frames.iter().enumerate() {
        align4(&mut rsrc);
        let data_off = rsrc.len() as u32;
        rsrc.extend_from_slice(frame.bytes);
        let entry_off = data_entries_off + i * 16;
        // OffsetToData stays 0 (filled by ADDR32NB relocation)
        rsrc[entry_off + 4..entry_off + 8]
            .copy_from_slice(&(frame.bytes.len() as u32).to_le_bytes());
        reloc_targets.push((entry_off as u32, data_off));
    }

    align4(&mut rsrc);
    let grp_off = rsrc.len() as u32;
    rsrc.extend_from_slice(&grp_payload);
    rsrc[grp_data_entry_off + 4..grp_data_entry_off + 8]
        .copy_from_slice(&(grp_payload.len() as u32).to_le_bytes());
    reloc_targets.push((grp_data_entry_off as u32, grp_off));
    align4(&mut rsrc);
    let _ = &mut payloads_off;

    // Build COFF file (Header 20 + Section Header 40 + .rsrc + Relocs + Symtab + Strtab)
    let raw_data_ptr = 60u32;
    let reloc_ptr = raw_data_ptr + rsrc.len() as u32;
    let num_syms = reloc_targets.len() as u32;
    let symtab_ptr = reloc_ptr + (num_syms * 10);

    let mut obj = Vec::with_capacity(symtab_ptr as usize + (num_syms as usize) * 18 + 4);
    // IMAGE_FILE_HEADER
    write_u16(&mut obj, 0x8664); // AMD64
    write_u16(&mut obj, 1); // 1 section
    write_u32(&mut obj, 0);
    write_u32(&mut obj, symtab_ptr);
    write_u32(&mut obj, num_syms);
    write_u16(&mut obj, 0);
    write_u16(&mut obj, 0);

    // IMAGE_SECTION_HEADER (.rsrc)
    obj.extend_from_slice(b".rsrc\0\0\0");
    write_u32(&mut obj, 0);
    write_u32(&mut obj, 0);
    write_u32(&mut obj, rsrc.len() as u32);
    write_u32(&mut obj, raw_data_ptr);
    write_u32(&mut obj, reloc_ptr);
    write_u32(&mut obj, 0);
    write_u16(&mut obj, num_syms as u16);
    write_u16(&mut obj, 0);
    write_u32(&mut obj, 0x4000_0040); // CNT_INITIALIZED_DATA | MEM_READ

    obj.extend_from_slice(&rsrc);

    // Relocations (IMAGE_REL_AMD64_ADDR32NB = 3)
    for (sym_idx, (entry_off, _)) in reloc_targets.iter().enumerate() {
        write_u32(&mut obj, *entry_off);
        write_u32(&mut obj, sym_idx as u32);
        write_u16(&mut obj, 0x0003);
    }

    // Static symbols pointing into `.rsrc` section (section number = 1)
    for (sym_idx, (_, data_off)) in reloc_targets.iter().enumerate() {
        let label = format!("rsrc{:04x}", sym_idx);
        let bytes = label.as_bytes();
        let mut short_name = [0u8; 8];
        let take = bytes.len().min(8);
        short_name[..take].copy_from_slice(&bytes[..take]);
        obj.extend_from_slice(&short_name);
        write_u32(&mut obj, *data_off);
        write_u16(&mut obj, 1); // section 1
        write_u16(&mut obj, 0);
        obj.push(3); // IMAGE_SYM_CLASS_STATIC
        obj.push(0);
    }
    write_u32(&mut obj, 4); // empty COFF string table header

    fs::write(obj_path, obj).map_err(|e| format!("write obj: {e}"))?;
    Ok(())
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/shield_rules.txt");
    println!("cargo:rerun-if-changed=assets/proton.svg");
    println!("cargo:rerun-if-changed=assets/proton-logo.png");
    println!("cargo:rerun-if-changed=assets/proton.ico");
    println!("cargo:rerun-if-changed=assets/fonts/GoogleSans-Latin.woff2");
    println!("cargo:rerun-if-changed=ui/index.html");
    println!("cargo:rerun-if-changed=ui/styles.css");
    println!("cargo:rerun-if-changed=ui/app.js");

    let Ok(out_dir) = env::var("OUT_DIR").map(PathBuf::from) else {
        return;
    };

    let ico_path = Path::new("assets").join("proton.ico");
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") && ico_path.is_file() {
        let obj_path = out_dir.join("proton_icon.o");
        match emit_icon_coff_object(&ico_path, &obj_path) {
            Ok(()) => println!("cargo:rustc-link-arg-bins={}", obj_path.display()),
            Err(err) => println!("cargo:warning=Could not embed proton.ico: {err}"),
        }
    }

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        return;
    }

    let Some(profile_dir) = find_profile_dir(&out_dir) else {
        return;
    };
    let build_dir = profile_dir.join("build");

    let arch_folder = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86_64") => "x64",
        Ok("x86") => "x86",
        Ok("aarch64") => "arm64",
        _ => "x64",
    };

    if let Some(loader) = find_webview2_loader(&build_dir, arch_folder) {
        let _ = fs::copy(&loader, profile_dir.join("WebView2Loader.dll"));
        let deps_dir = profile_dir.join("deps");
        if deps_dir.is_dir() {
            let _ = fs::copy(&loader, deps_dir.join("WebView2Loader.dll"));
        }
    }
}
