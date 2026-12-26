//! Tạo file tài nguyên `.res` (manifest + thông tin phiên bản) rồi đưa cho linker.
//! Tự ghi định dạng này để không cần thêm thư viện hay tìm `rc.exe`.

use std::{env, fs, path::PathBuf, process::Command};

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const RT_MANIFEST: u16 = 24;
const LANG_EN_US: u16 = 0x0409;
const UTF16_CODEPAGE: u16 = 1200;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=data/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest = fs::read("app.manifest").expect("đọc app.manifest");
    let mut res = Vec::new();
    push_resource(&mut res, 0, 0, 0, &[]); // Mục rỗng bắt buộc ở đầu file .res
    push_icon(&mut res, &fs::read("data/icon.ico").expect("đọc icon.ico"));
    push_resource(&mut res, RT_VERSION, 1, LANG_EN_US, &version_info());
    push_resource(&mut res, RT_MANIFEST, 1, LANG_EN_US, &manifest);

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let res_path = out.join("app.res");
    fs::write(&res_path, res).expect("ghi app.res");

    // Linker của MSVC nhận .res trực tiếp; bản GNU (chỉ dùng để thử trên Linux) cần đổi sang COFF.
    let linked = if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        let obj = out.join("app.res.o");
        let status = Command::new("x86_64-w64-mingw32-windres")
            .args(["-J", "res", "-O", "coff", "-i"])
            .arg(&res_path)
            .arg("-o")
            .arg(&obj)
            .status()
            .expect("chạy windres");
        assert!(status.success(), "windres lỗi");
        obj
    } else {
        res_path
    };
    println!("cargo:rustc-link-arg-bins={}", linked.display());

    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // Nạp các DLL này lúc mở app làm cửa sổ hiện chậm. Nơi nạp: src/win/delay_load.rs.
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
        for dll in [
            "shell32", "pdh", "version", "dwmapi", "psapi", "oleaut32", "iphlpapi", "wtsapi32",
        ] {
            println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{dll}.dll");
        }
    }
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn align4(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(4), 0);
}

fn push_resource(out: &mut Vec<u8>, kind: u16, id: u16, lang: u16, data: &[u8]) {
    push_u32(out, data.len() as u32);
    push_u32(out, 32); // Kích thước phần đầu
    push_u16(out, 0xFFFF);
    push_u16(out, kind);
    push_u16(out, 0xFFFF);
    push_u16(out, id);
    push_u32(out, 0); // DataVersion
    push_u16(out, 0); // MemoryFlags
    push_u16(out, lang);
    push_u32(out, 0); // Version
    push_u32(out, 0); // Characteristics
    out.extend_from_slice(data);
    align4(out);
}

/// Tách từng cỡ ảnh trong file `.ico` thành RT_ICON và ghi mục lục RT_GROUP_ICON.
/// Mục lục trong tài nguyên giống file `.ico`, chỉ thay vị trí (4 byte) bằng mã ảnh (2 byte).
fn push_icon(out: &mut Vec<u8>, ico: &[u8]) {
    const HEADER: usize = 6;
    const ENTRY: usize = 16;
    let u32_at = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    let mut group = ico[..HEADER].to_vec();
    for id in 1..=count {
        let entry = HEADER + ENTRY * usize::from(id - 1);
        let (length, start) = (u32_at(entry + 8), u32_at(entry + 12));
        push_resource(out, RT_ICON, id, LANG_EN_US, &ico[start..start + length]);
        group.extend_from_slice(&ico[entry..entry + 12]);
        push_u16(&mut group, id);
    }
    push_resource(out, RT_GROUP_ICON, 1, LANG_EN_US, &group);
}

/// Một khối của VERSIONINFO. `value_len` tính bằng byte, hoặc bằng ký tự nếu là chữ.
fn block(key: &str, is_text: bool, value: &[u8], value_len: u16, children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, 0); // Tổng độ dài, điền ở cuối
    push_u16(&mut out, value_len);
    push_u16(&mut out, is_text.into());
    out.extend(utf16z(key));
    align4(&mut out);
    out.extend_from_slice(value);
    for child in children {
        align4(&mut out);
        out.extend_from_slice(child);
    }
    let len = out.len() as u16;
    out[..2].copy_from_slice(&len.to_le_bytes());
    out
}

fn utf16z(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn version_info() -> Vec<u8> {
    let version = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
    let part = |name: &str| -> u32 {
        env::var(name)
            .ok()
            .and_then(|v| v.parse().ok())
            .expect("số phiên bản")
    };
    let high = part("CARGO_PKG_VERSION_MAJOR") << 16 | part("CARGO_PKG_VERSION_MINOR");
    let low = part("CARGO_PKG_VERSION_PATCH") << 16;

    let mut fixed = Vec::new();
    for value in [
        0xFEEF_04BD, // Chữ ký
        0x0001_0000, // Phiên bản cấu trúc
        high,
        low,
        high,
        low,
        0x3F, // Mặt nạ cờ
        0,
        0x0004_0004, // VOS_NT_WINDOWS32
        1,           // VFT_APP
        0,
        0,
        0,
    ] {
        push_u32(&mut fixed, value);
    }

    let author = env::var("CARGO_PKG_AUTHORS").expect("CARGO_PKG_AUTHORS");
    let copyright = format!("© 2026 {author}");
    let strings: Vec<Vec<u8>> = [
        ("CompanyName", author.as_str()),
        ("FileDescription", "QCTaskManager"),
        ("FileVersion", version.as_str()),
        ("InternalName", "qctaskmanager"),
        ("LegalCopyright", copyright.as_str()),
        ("OriginalFilename", "qctaskmanager.exe"),
        ("ProductName", "QCTaskManager"),
        ("ProductVersion", version.as_str()),
    ]
    .iter()
    .map(|(key, text)| {
        let value = utf16z(text);
        let chars = (value.len() / 2) as u16;
        block(key, true, &value, chars, &[])
    })
    .collect();

    let table = block("040904B0", true, &[], 0, &strings);
    let string_info = block("StringFileInfo", true, &[], 0, &[table]);

    let mut translation = Vec::new();
    push_u16(&mut translation, LANG_EN_US);
    push_u16(&mut translation, UTF16_CODEPAGE);
    let var = block("Translation", false, &translation, 4, &[]);
    let var_info = block("VarFileInfo", true, &[], 0, &[var]);

    block(
        "VS_VERSION_INFO",
        false,
        &fixed,
        fixed.len() as u16,
        &[string_info, var_info],
    )
}
