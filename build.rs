//! Сборка:
//! 1) подключаем папку с импорт-библиотеками Windows для тулчейна
//!    x86_64-pc-windows-gnullvm (см. tools/gen_import_libs.ps1);
//! 2) встраиваем иконку `assets/icon.ico` в ресурсы exe (значок файла в
//!    Проводнике, на панели задач и в Alt+Tab). Готового компилятора ресурсов
//!    (rc.exe / llvm-rc / windres) в тулчейне gnullvm нет, поэтому COFF-объект
//!    с секцией `.rsrc` собирается здесь же, вручную.

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=vendor/windows-import-libs");
    println!("cargo:rerun-if-changed=assets/icon.ico");

    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    let target = std::env::var("TARGET").unwrap_or_default();
    if target == "x86_64-pc-windows-gnullvm" {
        let libs = Path::new(&manifest_dir).join("vendor/windows-import-libs");
        if libs.is_dir() {
            println!("cargo:rustc-link-search=native={}", libs.display());
        }
    }

    // Иконка приложения — только для Windows-сборок.
    let icon = Path::new(&manifest_dir).join("assets/icon.ico");
    if !target.contains("windows") {
        return;
    }
    let Ok(out_dir) = std::env::var("OUT_DIR") else {
        return;
    };
    match std::fs::read(&icon) {
        Ok(ico) => match resource_object(&ico) {
            Ok(obj) => {
                let path = PathBuf::from(out_dir).join("icon_res.o");
                if let Err(e) = std::fs::write(&path, &obj) {
                    println!("cargo:warning=не удалось записать icon_res.o: {e}");
                    return;
                }
                // Передаём объект линкеру как обычный входной файл.
                println!("cargo:rustc-link-arg-bins={}", path.display());
                // Символ `.rsrc` — корень для сборщика мусора линкера, чтобы
                // секция ресурсов не была выброшена из Release-сборки.
                println!("cargo:rustc-link-arg-bins=-u");
                println!("cargo:rustc-link-arg-bins=.rsrc");
            }
            Err(e) => println!("cargo:warning=не удалось собрать ресурс иконки: {e}"),
        },
        Err(e) => println!(
            "cargo:warning=иконка {} не найдена ({e}); exe будет без значка",
            icon.display()
        ),
    }
}

// ----------------------------------------------------------------------
// Ресурсы Windows: ICO -> дерево RT_ICON / RT_GROUP_ICON -> COFF `.rsrc`
// ----------------------------------------------------------------------

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const LANG_NEUTRAL: u32 = 0x0409; // английский (США) — язык по умолчанию для ресурсов

struct IconImage {
    /// Ширина в байтах для каталога ICO: 0 означает 256 пикселей.
    width: u8,
    height: u8,
    planes: u16,
    bit_count: u16,
    data: Vec<u8>,
}

enum ResNode {
    Dir(Vec<(u32, ResNode)>),
    Data(Vec<u8>),
}

fn resource_object(ico: &[u8]) -> Result<Vec<u8>, String> {
    let images = parse_ico(ico)?;
    if images.is_empty() {
        return Err("ICO не содержит изображений".into());
    }

    let icon_names: Vec<(u32, ResNode)> = images
        .iter()
        .enumerate()
        .map(|(i, img)| {
            (
                (i + 1) as u32,
                ResNode::Dir(vec![(
                    LANG_NEUTRAL,
                    ResNode::Data(img.data.clone()),
                )]),
            )
        })
        .collect();
    let group = ResNode::Dir(vec![(LANG_NEUTRAL, ResNode::Data(group_icon_data(&images)))]);
    let root = ResNode::Dir(vec![
        (RT_ICON, ResNode::Dir(icon_names)),
        (RT_GROUP_ICON, ResNode::Dir(vec![(1, group)])),
    ]);

    // 1. Каталог ресурсов и записи IMAGE_RESOURCE_DATA_ENTRY.
    let mut buf: Vec<u8> = Vec::new();
    let mut data_entries: Vec<(usize, Vec<u8>)> = Vec::new();
    match &root {
        ResNode::Dir(entries) => emit_dir(entries, &mut buf, &mut data_entries),
        ResNode::Data(_) => unreachable!(),
    }

    // 2. Сами данные (иконки и группа) + заполнение OffsetToData.
    let mut relocs: Vec<usize> = Vec::new();
    for (entry_off, payload) in data_entries {
        while buf.len() % 4 != 0 {
            buf.push(0);
        }
        let rva = buf.len() as u32;
        buf.extend_from_slice(&payload);
        buf[entry_off..entry_off + 4].copy_from_slice(&rva.to_le_bytes());
        buf[entry_off + 4..entry_off + 8].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        relocs.push(entry_off);
    }
    relocs.sort_unstable();

    Ok(coff_object(&buf, &relocs))
}

fn emit_dir(
    entries: &[(u32, ResNode)],
    buf: &mut Vec<u8>,
    data_entries: &mut Vec<(usize, Vec<u8>)>,
) {
    let dir_start = buf.len();
    buf.extend_from_slice(&[0u8; 16]); // IMAGE_RESOURCE_DIRECTORY
    let mut entry_pos = Vec::with_capacity(entries.len());
    for _ in entries {
        entry_pos.push(buf.len());
        buf.extend_from_slice(&[0u8; 8]); // IMAGE_RESOURCE_DIRECTORY_ENTRY
    }
    buf[dir_start + 14..dir_start + 16]
        .copy_from_slice(&(entries.len() as u16).to_le_bytes());
    for ((id, node), pos) in entries.iter().zip(entry_pos) {
        buf[pos..pos + 4].copy_from_slice(&id.to_le_bytes());
        match node {
            ResNode::Dir(sub) => {
                let off = buf.len() as u32;
                buf[pos + 4..pos + 8]
                    .copy_from_slice(&(off | 0x8000_0000).to_le_bytes());
                emit_dir(sub, buf, data_entries);
            }
            ResNode::Data(data) => {
                let off = buf.len() as u32;
                buf[pos + 4..pos + 8].copy_from_slice(&off.to_le_bytes());
                buf.extend_from_slice(&[0u8; 16]); // IMAGE_RESOURCE_DATA_ENTRY
                data_entries.push((off as usize, data.clone()));
            }
        }
    }
}

fn parse_ico(ico: &[u8]) -> Result<Vec<IconImage>, String> {
    if ico.len() < 6 {
        return Err("слишком короткий ICO".into());
    }
    let reserved = u16::from_le_bytes([ico[0], ico[1]]);
    let kind = u16::from_le_bytes([ico[2], ico[3]]);
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    if reserved != 0 || kind != 1 {
        return Err("файл не является ICO".into());
    }
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count as usize {
        let e = 6 + i * 16;
        if ico.len() < e + 16 {
            return Err("оборван каталог ICO".into());
        }
        let width = ico[e];
        let height = ico[e + 1];
        let planes = u16::from_le_bytes([ico[e + 4], ico[e + 5]]);
        let bit_count = u16::from_le_bytes([ico[e + 6], ico[e + 7]]);
        let size = u32::from_le_bytes([ico[e + 8], ico[e + 9], ico[e + 10], ico[e + 11]]) as usize;
        let offset =
            u32::from_le_bytes([ico[e + 12], ico[e + 13], ico[e + 14], ico[e + 15]]) as usize;
        if offset.checked_add(size).is_none_or(|end| end > ico.len()) || size == 0 {
            return Err("повреждённые данные ICO".into());
        }
        out.push(IconImage {
            width,
            height,
            planes,
            bit_count,
            data: ico[offset..offset + size].to_vec(),
        });
    }
    Ok(out)
}

/// Содержимое ресурса RT_GROUP_ICON (GRPICONDIR + GRPICONDIRENTRY).
fn group_icon_data(images: &[IconImage]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + images.len() * 14);
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    for (i, img) in images.iter().enumerate() {
        out.push(img.width);
        out.push(img.height);
        out.push(0); // число цветов палитры
        out.push(0); // reserved
        out.extend_from_slice(&img.planes.to_le_bytes());
        out.extend_from_slice(&img.bit_count.to_le_bytes());
        out.extend_from_slice(&(img.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&((i + 1) as u16).to_le_bytes()); // nID = RT_ICON id
    }
    out
}

/// COFF-объект для x86_64 с единственной секцией `.rsrc`.
/// Все смещения внутри дерева ресурсов относительны, поэтому в перемещениях
/// (IMAGE_REL_AMD64_ADDR32NB) нуждаются только поля OffsetToData.
fn coff_object(rsrc: &[u8], relocs: &[usize]) -> Vec<u8> {
    let mut data = rsrc.to_vec();
    while data.len() % 4 != 0 {
        data.push(0);
    }
    let raw_ptr = 60u32; // 20 (заголовок) + 40 (заголовок секции)
    let rel_ptr = raw_ptr + data.len() as u32;
    let sym_ptr = rel_ptr + relocs.len() as u32 * 10;
    let mut out = Vec::with_capacity(sym_ptr as usize + 32);

    // IMAGE_FILE_HEADER
    out.extend_from_slice(&0x8664u16.to_le_bytes()); // Machine = AMD64
    out.extend_from_slice(&1u16.to_le_bytes()); // NumberOfSections
    out.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    out.extend_from_slice(&sym_ptr.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes()); // NumberOfSymbols
    out.extend_from_slice(&0u16.to_le_bytes()); // SizeOfOptionalHeader
    out.extend_from_slice(&0u16.to_le_bytes()); // Characteristics

    // IMAGE_SECTION_HEADER
    let mut name = [0u8; 8];
    name[..5].copy_from_slice(b".rsrc");
    out.extend_from_slice(&name);
    out.extend_from_slice(&0u32.to_le_bytes()); // VirtualSize
    out.extend_from_slice(&0u32.to_le_bytes()); // VirtualAddress
    out.extend_from_slice(&(data.len() as u32).to_le_bytes()); // SizeOfRawData
    out.extend_from_slice(&raw_ptr.to_le_bytes());
    out.extend_from_slice(&rel_ptr.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // PointerToLinenumbers
    out.extend_from_slice(&(relocs.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // NumberOfLinenumbers
    // CNT_INITIALIZED_DATA | MEM_READ | ALIGN_4BYTES
    out.extend_from_slice(&(0x4000_0040u32 | 0x0030_0000).to_le_bytes());

    out.extend_from_slice(&data);

    for &off in relocs {
        out.extend_from_slice(&(off as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // индекс символа `.rsrc`
        out.extend_from_slice(&3u16.to_le_bytes()); // IMAGE_REL_AMD64_ADDR32NB
    }

    // Символ `.rsrc` (STATIC, секция 1, значение 0).
    let mut sym = [0u8; 8];
    sym[..5].copy_from_slice(b".rsrc");
    out.extend_from_slice(&sym);
    out.extend_from_slice(&0u32.to_le_bytes()); // Value
    out.extend_from_slice(&1i16.to_le_bytes()); // SectionNumber
    out.extend_from_slice(&0u16.to_le_bytes()); // Type
    out.push(3); // StorageClass = IMAGE_SYM_CLASS_STATIC
    out.push(0); // NumberOfAuxSymbols
    out.extend_from_slice(&4u32.to_le_bytes()); // пустая таблица строк

    out
}
