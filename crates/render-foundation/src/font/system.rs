//! 跨 browser / renderer / compositor 进程一致的系统字体加载。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::loader::{FontLoader, FontSource};

/// 已加载的平台字体集合。
pub struct PlatformFonts {
    /// 字体加载器。
    pub loader: FontLoader,
    /// 主 UI / sans 字体 ID。
    pub primary_id: Option<u32>,
}

/// 按跨进程稳定顺序加载 primary、bold 与 fallback 字体。
pub fn load_platform_fonts() -> PlatformFonts {
    let mut loader = FontLoader::new();
    // P9-D2 DF-1（R5072 返修）：跨角色共享已载路径集合——极简环境（如仅
    // fonts-dejavu-core）primary 与 bold-regular 会命中同一 DejaVuSans.ttf，二次
    // 载入生成重复 face 使 family_map=[Reg,RegDup,Bold]、自动注册的 {family}:700
    // 指向 RegDup（w700 落 regular，对 base 回归）。同路径只载一次，族谱由真实
    // Bold face 补齐。
    let mut loaded_paths = std::collections::HashSet::new();
    let primary = load_first(&mut loader, primary_font_paths(), 0, "primary", &mut loaded_paths);
    let Some(primary_id) = primary else {
        tracing::warn!("No platform primary font found; text rendering will be limited");
        return PlatformFonts {
            loader,
            primary_id: None,
        };
    };

    // P9-D2（R5072）：primary 族同样须 [Regular, Bold] 成对——GitHub 栈含
    // "Noto Sans"（先于 sans-serif），只载 NotoSans-Regular 时该族单 face，w700
    // 标题命中 regular 停在栈中途（真机复验实证：补齐 sans-serif:700 后首页标题
    // 仍细体）。
    let _ = load_first(
        &mut loader,
        primary_bold_font_paths(),
        0,
        "primary-bold",
        &mut loaded_paths,
    );
    // P9-D2（R5072）：bold 角色须与同族 Regular 成对注册——family_map 约定首 face
    // Regular、第二 face Bold（build_font_resolver 据此注册 {family} 与 {family}:700，
    // CSS Fonts 4 §5.2）。只载 Bold 时该族单 face：任意字重（含 w400）都命中 Bold，
    // 且族内无 :700 键（probe2 A3："DejaVu Sans" w400 渲染粗体）。两清单同族序一致，
    // 保证 Regular 先于 Bold 进 family_map。
    let _ = load_first(
        &mut loader,
        bold_regular_font_paths(),
        0,
        "bold-regular",
        &mut loaded_paths,
    );
    let _ = load_first(&mut loader, bold_font_paths(), 0, "bold", &mut loaded_paths);

    // R4377：generic 族 face 与 reftest harness 对齐（R1259 serif / R1263 sans / R4373 mono
    // 谱系——chromium fontconfig 默认：serif/initial = Times New Roman → Liberation Serif、
    // sans-serif = Arial → Liberation Sans、monospace = Noto Sans Mono CJK SC）。生产侧此前
    // 不载这些 face：`font-family: serif/monospace` 经 build_font_resolver 的通用族名匹配
    // 全部落 default（NotoSans）——与 chromium 渲染分歧（monospace 文本宽 ~20% 等）。
    // 仅加载为 family 成员（family_map 供名匹配），**不进 fallback chain**（缺字回退行为
    // 零变化）；加载顺序在 primary/bold 之后、CJK chain 之前（各进程同序 → font_id 一致）。
    for path in generic_family_font_paths() {
        // P9-D2 DF-1：角色清单已载的同路径（如 bold-regular 兜底命中
        // LiberationSans-Regular）不再二次载入——family_map 已注册该 face。
        if loaded_paths.contains(*path) {
            continue;
        }
        match read_font_file(Path::new(*path)) {
            Some(source) => {
                if let Err(error) = loader.load_font_source_at_index(source, 0) {
                    tracing::debug!(path, %error, "Failed to load generic family font");
                } else {
                    loaded_paths.insert((*path).to_string());
                }
            }
            None => tracing::debug!(path, error = "io", "Generic family font not found"),
        }
    }

    let mut fallback_ids = Vec::new();
    for (path, face_index) in fallback_font_candidates() {
        let Some(source) = read_font_file(&path) else {
            continue;
        };
        match loader.load_font_source_at_index(Arc::clone(&source), face_index) {
            Ok(id) if id != primary_id => {
                tracing::info!(
                    path = %path.display(),
                    face_index,
                    font_id = id,
                    "Loaded platform fallback font"
                );
                fallback_ids.push(id);
            }
            Ok(_) => {}
            Err(error) => tracing::debug!(path = %path.display(), %error, "Failed to load fallback font"),
        }
        // R4373 谱系：monospace 通用族 face——NotoSansCJK ttc face 7 = "Noto Sans Mono CJK SC"
        // （fc-match monospace 别名真身，ch = 0.5em）。仅 NotoSansCJK 才有该 face 布局；
        // 其他 TTC（PingFang 等）按 face 7 加载会误收非 mono face，故限定文件名。
        let is_noto_cjk = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name == "NotoSansCJK-Regular.ttc");
        if is_noto_cjk && let Err(error) = loader.load_font_source_at_index(Arc::clone(&source), 7) {
            tracing::debug!(path = %path.display(), %error, "No monospace face in ttc");
        }
    }
    loader.set_fallback_chain(fallback_ids);
    if loader.fallback_chain().is_empty() {
        tracing::warn!("No CJK fallback font found; set ZW_CJK_FONT_PATH or ZW_CJK_FONT_DIR before starting ZeroWeb");
    }
    loader.register_unavailable_family_substitutes();

    PlatformFonts {
        loader,
        primary_id: Some(primary_id),
    }
}

fn load_first(
    loader: &mut FontLoader,
    paths: &[&str],
    face_index: u32,
    role: &str,
    loaded_paths: &mut std::collections::HashSet<String>,
) -> Option<u32> {
    paths.iter().find_map(|path| {
        // P9-D2 DF-1：同路径已被更早角色载入时跳过（重复 face 会占据 family_map
        // 第二位，使自动注册的 {family}:700 指向重复 Regular 而非 Bold）。
        if loaded_paths.contains(*path) {
            return None;
        }
        let source = read_font_file(Path::new(*path))?;
        let id = loader.load_font_source_at_index(source, face_index).ok()?;
        loaded_paths.insert((*path).to_string());
        tracing::info!(path, font_id = id, "Loaded platform {role} font");
        Some(id)
    })
}

/// 读取字体文件为共享数据源（`None` = 文件不可读）。
///
/// T101：常规非空文件优先只读 `mmap`——NotoSansCJK ttc 级大字体（~40MiB）驻留为
/// file-backed 干净页（随页缓存跨进程共享、内存压力下内核可直接回收），不再整份
/// 拷入 anon 堆。非常规文件/零长度/映射失败回退 `fs::read` 堆拷贝，可用性不变。
///
/// 风险边界：文件被**原地覆写**（非 rename 替换）后访问映射页会 SIGBUS；标准字体
/// 管理器（fontconfig/fc-cache、系统包管理器）均走 rename 替换，旧 inode 映射继续
/// 有效，风险接受。
fn read_font_file(path: &Path) -> Option<Arc<FontSource>> {
    let owned = || std::fs::read(path).ok().map(|data| Arc::new(FontSource::Owned(data)));
    let Ok(file) = std::fs::File::open(path) else {
        return None;
    };
    let Ok(metadata) = file.metadata() else {
        return None;
    };
    if !metadata.is_file() || metadata.len() == 0 {
        return owned();
    }
    // SAFETY: 只读私有映射；文件内容在进程生命周期内被原地覆写时访问页会 SIGBUS
    // （见函数文档风险披露），无其他不安全前提。
    match unsafe { memmap2::MmapOptions::new().map(&file) } {
        Ok(mmap) => Some(Arc::new(FontSource::Mapped(mmap))),
        Err(error) => {
            tracing::debug!(path = %path.display(), %error, "font mmap failed; falling back to read");
            owned()
        }
    }
}

fn fallback_font_candidates() -> Vec<(PathBuf, u32)> {
    let configured_index = std::env::var("ZW_CJK_FACE_INDEX")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(2);
    let mut candidates = Vec::new();
    if let Some(path) = std::env::var_os("ZW_CJK_FONT_PATH") {
        candidates.push((PathBuf::from(path), configured_index));
    }
    if let Some(directory) = std::env::var_os("ZW_CJK_FONT_DIR").map(PathBuf::from) {
        candidates.push((directory.join("NotoSansCJK-Regular.ttc"), configured_index));
    }
    candidates.extend(platform_fallback_font_candidates());
    deduplicate_paths(candidates)
}

/// 平台 CJK/符号回退候选 `(path, face_index)`。
///
/// macOS 的 PingFang 不在固定 `/System/Library/Fonts/PingFang.ttc`：新版系统把
/// 下载字体资产放在 `AssetsV2/com_apple_MobileAsset_Font*/.../PingFang.ttc`，
/// 且 TTC face 顺序因系统版本而异——按 PostScript 名扫描定位 `PingFangSC-Regular`
/// （简体中文系统默认字体）；找不到时依次回退 Hiragino Sans GB、STHeiti SC、
/// Apple Symbols（STHeiti Light.ttc face 0 为繁体 TC，简体应取 face 1）。
fn platform_fallback_font_candidates() -> Vec<(PathBuf, u32)> {
    #[cfg(target_os = "android")]
    {
        vec![(PathBuf::from("/system/fonts/NotoSansCJK-Regular.ttc"), 2)]
    }
    #[cfg(target_os = "macos")]
    {
        let mut candidates = Vec::new();
        if let Some(candidate) = macos_pingfang_regular_candidate() {
            candidates.push(candidate);
        }
        candidates.push((PathBuf::from("/System/Library/Fonts/Hiragino Sans GB.ttc"), 0));
        candidates.push((PathBuf::from("/System/Library/Fonts/STHeiti Light.ttc"), 1));
        candidates.push((PathBuf::from("/System/Library/Fonts/Apple Symbols.ttf"), 0));
        candidates
    }
    #[cfg(target_os = "windows")]
    {
        vec![
            (PathBuf::from("C:\\Windows\\Fonts\\msyh.ttc"), 0),
            (PathBuf::from("C:\\Windows\\Fonts\\seguiemj.ttf"), 0),
        ]
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows"), not(target_os = "android")))]
    {
        let mut candidates = Vec::new();
        for path in [
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansSC-Regular.otf",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
            "/usr/share/fonts/truetype/noto/NotoEmoji-Regular.ttf",
        ] {
            let face_index = if path.ends_with("NotoSansCJK-Regular.ttc") {
                2
            } else {
                0
            };
            candidates.push((PathBuf::from(path), face_index));
        }
        candidates
    }
}

/// 定位 macOS 简体中文系统 UI 字体 PingFang SC Regular 的 `(path, face_index)`。
#[cfg(target_os = "macos")]
fn macos_pingfang_regular_candidate() -> Option<(PathBuf, u32)> {
    let mut candidates = vec![
        PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
        PathBuf::from("/Library/Fonts/PingFang.ttc"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(PathBuf::from(home).join("Library/Fonts/PingFang.ttc"));
    }
    let mut asset_candidates = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/System/Library/AssetsV2") {
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let Some(file_name) = file_name.to_str() else {
                continue;
            };
            if !file_name.starts_with("com_apple_MobileAsset_Font") {
                continue;
            }
            let Ok(assets) = std::fs::read_dir(entry.path()) else {
                continue;
            };
            for asset in assets.flatten() {
                let path = asset.path().join("AssetData").join("PingFang.ttc");
                if path.is_file() {
                    asset_candidates.push(path);
                }
            }
        }
    }
    asset_candidates.sort();
    candidates.extend(asset_candidates);
    candidates.push(PathBuf::from(
        "/System/Library/PrivateFrameworks/FontServices.framework/Versions/A/Resources/Reserved/PingFangUI.ttc",
    ));
    for path in candidates {
        let Some(source) = read_font_file(&path) else {
            continue;
        };
        if let Some(face_index) =
            find_face_index_by_postscript_name(source.as_ref(), &["PingFangSC-Regular", ".PingFangUITextSC-Default"])
        {
            return Some((path, face_index));
        }
    }
    None
}

/// 在字体文件（单 face 或 TTC）中按 PostScript 名优先序定位 face index。
#[cfg(target_os = "macos")]
fn find_face_index_by_postscript_name(data: &[u8], preferred: &[&str]) -> Option<u32> {
    let face_count = if data.len() >= 12 && &data[0..4] == b"ttcf" {
        u32::from_be_bytes([data[8], data[9], data[10], data[11]]).min(128)
    } else {
        1
    };
    for name in preferred {
        for face_index in 0..face_count {
            if crate::font::loader::parse_font_postscript_name_at(data, face_index).as_deref() == Some(*name) {
                return Some(face_index);
            }
        }
    }
    None
}

fn deduplicate_paths(candidates: Vec<(PathBuf, u32)>) -> Vec<(PathBuf, u32)> {
    let mut result = Vec::new();
    for candidate in candidates {
        if !result.iter().any(|(path, _)| path == &candidate.0) {
            result.push(candidate);
        }
    }
    result
}

fn primary_font_paths() -> &'static [&'static str] {
    #[cfg(target_os = "android")]
    {
        &[
            "/system/fonts/Roboto-Regular.ttf",
            "/system/fonts/RobotoFlex-Regular.ttf",
            "/system/fonts/RobotoStatic-Regular.ttf",
        ]
    }
    #[cfg(target_os = "macos")]
    {
        &[
            "/System/Library/Fonts/SFNS.ttf",
            "/System/Library/Fonts/SFCompact.ttf",
            "/System/Library/Fonts/HelveticaNeue.ttc",
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
        ]
    }
    #[cfg(target_os = "windows")]
    {
        &["C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\arial.ttf"]
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows"), not(target_os = "android")))]
    {
        &[
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/opentype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/opentype/cantarell/Cantarell-VF.otf",
            "/usr/share/fonts/truetype/cantarell/Cantarell-Regular.otf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
        ]
    }
}

fn bold_font_paths() -> &'static [&'static str] {
    #[cfg(target_os = "android")]
    {
        // API 36 无独立 Roboto-Bold：可变字体 RobotoFlex 兜底（FontLoader 具备
        // VF 装载能力，见 loader shaping 测试）；DroidSans-Bold 为末位回退。
        &[
            "/system/fonts/Roboto-Bold.ttf",
            "/system/fonts/RobotoFlex-Regular.ttf",
            "/system/fonts/DroidSans-Bold.ttf",
        ]
    }
    #[cfg(target_os = "macos")]
    {
        &[
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
        ]
    }
    #[cfg(target_os = "windows")]
    {
        &["C:\\Windows\\Fonts\\arialbd.ttf", "C:\\Windows\\Fonts\\segoeuib.ttf"]
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows"), not(target_os = "android")))]
    {
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        ]
    }
}

/// P9-D2（R5072）：bold 角色的同族 Regular face，与 `bold_font_paths` 同族序配对，
/// 先于 Bold 加载（family_map 序 [Regular, Bold]，resolver["Arial"] 取 Regular，
/// "Arial:700" 取 Bold）。macOS 的 Arial Regular 必须在此先于 Bold 载入——否则
/// generic 阶段补入的 Arial.ttf 排在 Bold 之后，sans-serif（Arial）命中 Bold。
/// Windows FIXME: 族谱成对加载待清单核对后统一（对齐 harness reftest_fonts 的
/// 成对加载口径）。
fn bold_regular_font_paths() -> &'static [&'static str] {
    #[cfg(target_os = "android")]
    {
        // P9-D2 成对加载（Regular 先于 Bold 进 family_map）：android 无独立
        // Roboto-Bold，Bold 角色由 RobotoFlex 兜底，Regular 对即 Roboto-Regular。
        &["/system/fonts/Roboto-Regular.ttf"]
    }
    #[cfg(target_os = "macos")]
    {
        &["/System/Library/Fonts/Supplemental/Arial.ttf"]
    }
    #[cfg(target_os = "windows")]
    {
        &[] as &[&str]
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows"), not(target_os = "android")))]
    {
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        ]
    }
}

/// P9-D2（R5072）：primary 族（`primary_font_paths` 前两项 NotoSans-Regular）的
/// 同族 Bold face，紧随 primary 加载，保证 family_map 序 [Regular, Bold]。仅覆盖
/// Linux（本切片证据环境）；清单首项须与 primary 实际命中的族对应。macOS/Windows
/// 同病 FIXME：各平台族谱成对加载待清单核对后统一（对齐 harness reftest_fonts
/// 的成对加载口径）。
fn primary_bold_font_paths() -> &'static [&'static str] {
    #[cfg(target_os = "android")]
    {
        // primary 族（Roboto-Regular）的同族 Bold face：android 无独立
        // Roboto-Bold，RobotoFlex VF 兜底（w700 精确度以 VF 实例化为准）。
        &["/system/fonts/Roboto-Bold.ttf", "/system/fonts/RobotoFlex-Regular.ttf"]
    }
    #[cfg(target_os = "macos")]
    {
        &[] as &[&str]
    }
    #[cfg(target_os = "windows")]
    {
        &[] as &[&str]
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows"), not(target_os = "android")))]
    {
        &[
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/opentype/noto/NotoSans-Bold.ttf",
        ]
    }
}

/// R4377：generic 族 face（serif / sans-serif 及各自 bold）——`build_font_resolver`
/// 按 nameID1 族名匹配（`serif_names`/`sans_names` 优先序），缺 face 则通用族落
/// default。清单与 reftest harness（reftest_fonts.rs）chromium 对齐口径一致。
/// macOS/Windows 待各自字体清单核对后补（Linux 先行，与 harness Bold 加载同范围）。
fn generic_family_font_paths() -> &'static [&'static str] {
    #[cfg(target_os = "android")]
    {
        // android 无 Liberation/Noto Serif 谱系文件名约定；通用族（serif 等）
        // 经 build_font_resolver 缺 face 落 default（primary Roboto）——welcome
        // 页 `font-family: sans-serif` 即 primary，零清单亦可。
        &[] as &[&str]
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows"), not(target_os = "android")))]
    {
        &[
            "/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSerif-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        ]
    }
    #[cfg(target_os = "macos")]
    {
        &[
            "/System/Library/Fonts/Supplemental/Times New Roman.ttf",
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/System/Library/Fonts/Supplemental/Verdana.ttf",
            "/System/Library/Fonts/Supplemental/Verdana Bold.ttf",
        ]
    }
    #[cfg(target_os = "windows")]
    {
        &["C:\\Windows\\Fonts\\times.ttf", "C:\\Windows\\Fonts\\arial.ttf"]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidate_paths_are_unique() {
        let candidates = deduplicate_paths(vec![
            (PathBuf::from("a.ttc"), 2),
            (PathBuf::from("a.ttc"), 0),
            (PathBuf::from("b.ttf"), 0),
        ]);
        assert_eq!(candidates, [(PathBuf::from("a.ttc"), 2), (PathBuf::from("b.ttf"), 0)]);
    }

    /// macOS：AssetsV2 字体资产中的 PingFang.ttc 按 PostScript 名定位到
    /// PingFangSC-Regular face，CJK 回退解析落到该 face（而非 STHeiti TC/Light）。
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_fallback_resolves_cjk_to_pingfang_sc_regular() {
        let Some((path, face_index)) = macos_pingfang_regular_candidate() else {
            return;
        };
        let source = read_font_file(&path).expect("PingFang source readable");
        let bytes: &[u8] = source.as_ref();
        assert_eq!(
            crate::font::loader::parse_font_postscript_name_at(bytes, face_index).as_deref(),
            Some("PingFangSC-Regular"),
            "PingFang candidate must select the PingFangSC-Regular face (path={})",
            path.display()
        );
        let platform = load_platform_fonts();
        let primary = platform.primary_id.expect("macOS primary font");
        let resolved = platform.loader.resolve_font_id(primary, '新');
        let data = platform.loader.get_font_data(resolved).expect("resolved font data");
        assert_eq!(
            crate::font::loader::parse_font_postscript_name_at(data, platform.loader.face_index(resolved)).as_deref(),
            Some("PingFangSC-Regular"),
            "CJK fallback must resolve to PingFang SC Regular"
        );
    }

    /// macOS：sans-serif / Arial 解析到 Arial Regular（ArialMT），w700 解析到
    /// Arial-BoldMT——bold-regular 先于 bold 加载保证 family_map 序 [Regular, Bold]，
    /// 避免 generic 阶段后补的 Arial.ttf 排在 Bold 之后让 sans-serif 命中粗体。
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_sans_serif_resolves_to_arial_regular_before_bold() {
        if !Path::new("/System/Library/Fonts/Supplemental/Arial.ttf").exists()
            || !Path::new("/System/Library/Fonts/Supplemental/Arial Bold.ttf").exists()
        {
            return;
        }
        let platform = load_platform_fonts();
        let resolver = platform.loader.build_font_resolver();
        let ps_of = |key: &str| -> Option<String> {
            let id = resolver.get(key).copied()?;
            let data = platform.loader.get_font_data(id)?;
            crate::font::loader::parse_font_postscript_name_at(data, platform.loader.face_index(id))
        };
        assert_eq!(ps_of("Arial").as_deref(), Some("ArialMT"));
        assert_eq!(ps_of("sans-serif").as_deref(), Some("ArialMT"));
        assert_eq!(ps_of("Arial:700").as_deref(), Some("Arial-BoldMT"));
        assert_eq!(ps_of("sans-serif:700").as_deref(), Some("Arial-BoldMT"));
    }

    /// macOS：Verdana 族成对加载（Regular + Bold），按 CSS Fonts 4 §5.2 注册
    /// `Verdana` 与 `Verdana:700`，供 HN 等显式 Verdana 字体栈页面对齐 Chrome。
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_verdana_family_resolves_regular_and_bold() {
        if !Path::new("/System/Library/Fonts/Supplemental/Verdana.ttf").exists()
            || !Path::new("/System/Library/Fonts/Supplemental/Verdana Bold.ttf").exists()
        {
            return;
        }
        let platform = load_platform_fonts();
        let resolver = platform.loader.build_font_resolver();
        let ps_of = |key: &str| -> Option<String> {
            let id = resolver.get(key).copied()?;
            let data = platform.loader.get_font_data(id)?;
            crate::font::loader::parse_font_postscript_name_at(data, platform.loader.face_index(id))
        };
        assert_eq!(ps_of("Verdana").as_deref(), Some("Verdana"));
        assert_eq!(ps_of("Verdana:700").as_deref(), Some("Verdana-Bold"));
    }

    /// 机器本地探针（#[ignore]）：以 android 真机字体文件跑 FontLoader 装载 +
    /// 拉丁/CJK 字形选择，诊断 android 文字渲染。ZW_PROBE_ROBOTO /
    /// ZW_PROBE_NOTO 指向从设备拉取的字体文件；未设置则跳过。
    #[test]
    #[ignore = "machine-local: requires ZW_PROBE_ROBOTO / ZW_PROBE_NOTO"]
    fn android_font_probe() {
        let Ok(roboto_path) = std::env::var("ZW_PROBE_ROBOTO") else {
            return;
        };
        let Ok(noto_path) = std::env::var("ZW_PROBE_NOTO") else {
            return;
        };
        let mut loader = crate::font::loader::FontLoader::new();
        let Some(roboto_source) = read_font_file(Path::new(&roboto_path)) else {
            panic!("read roboto failed");
        };
        let roboto_id = loader
            .load_font_source_at_index(std::sync::Arc::clone(&roboto_source), 0)
            .expect("load roboto");
        let Some(noto_source) = read_font_file(Path::new(&noto_path)) else {
            panic!("read noto failed");
        };
        for face_index in 0..4u32 {
            match loader.load_font_source_at_index(std::sync::Arc::clone(&noto_source), face_index) {
                Ok(id) => {
                    let family = loader
                        .get_font_data(id)
                        .and_then(|data| crate::font::loader::parse_font_family_name_at(data, loader.face_index(id)));
                    println!("noto face {face_index} -> id {id} family {family:?}");
                }
                Err(error) => println!("noto face {face_index} load failed: {error}"),
            }
        }
        let family = loader
            .get_font_data(roboto_id)
            .and_then(|data| crate::font::loader::parse_font_family_name_at(data, loader.face_index(roboto_id)));
        println!("roboto -> id {roboto_id} family {family:?}");
        for ch in ['T', 'h', 'i', 's', 'a', 'x', 'e', 'n', '晚'] {
            let resolve = loader.resolve_font_for_code_point_in_chain(&[roboto_id], ch);
            println!("char {ch:?}: resolve_in_chain=[roboto]={resolve:?} (Some=roboto has glyph, None=missing)");
        }

        // shaping 层 advance 探针：逐 glyph 打印 x_advance/位置，验证 VF Roboto 在
        // rustybuzz/fontdue 下的 advance 是否损坏（"Thi s"/"doma i n" 空隙 + 重叠）。
        let shaper = crate::font::shaper::TextShaper::new(&loader, Some(crate::primitive::FontId(roboto_id)));
        for glyph in shaper.shape_single_line("This domain is", 16.0) {
            println!(
                "shaped c={:?} gid={} font={} x_adv={:.2} unshaped={:.2} x_off={:.2} cluster={}",
                glyph.code_point,
                glyph.glyph_id,
                glyph.font_id.0,
                glyph.advance_x,
                glyph.unshaped_advance_x,
                glyph.x_offset,
                glyph.cluster
            );
        }
    }

    #[test]
    fn platform_has_primary_candidates() {
        assert!(!primary_font_paths().is_empty());
        assert!(
            primary_font_paths()
                .iter()
                .all(|path| std::path::Path::new(path).is_absolute())
        );
    }

    #[test]
    fn platform_font_registration_does_not_expand_fontdue_outlines() {
        let platform = load_platform_fonts();
        assert_eq!(platform.loader.parsed_fontdue_count(), 0);

        let _ = platform.loader.build_font_resolver();
        let _ = platform.loader.build_line_metric_map();
        assert_eq!(
            platform.loader.parsed_fontdue_count(),
            0,
            "startup metadata must not eagerly parse CJK or Emoji glyph geometry"
        );
    }

    /// R4377：generic 族解析与 chromium 对齐（R1259 serif / R1263 sans / R4373 mono 谱系）
    /// ——生产 `load_platform_fonts` 载入 Liberation Serif/Sans 后，`build_font_resolver`
    /// 的 serif/sans-serif/monospace 键应命中对应 face（与 reftest harness 同口径）。
    /// 字体缺失环境（CI 最小容器）静默跳过对应断言。
    #[test]
    fn r4377_platform_generic_families_resolve_like_harness() {
        let platform = load_platform_fonts();
        let resolver = platform.loader.build_font_resolver();
        let family_of = |key: &str| -> Option<String> {
            let id = resolver.get(key).copied()?;
            let data = platform.loader.get_font_data(id)?;
            use crate::font::loader::parse_font_family_name_at;
            parse_font_family_name_at(data, platform.loader.face_index(id))
        };
        if std::path::Path::new("/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf").exists() {
            assert_eq!(
                family_of("serif").as_deref(),
                Some("Liberation Serif"),
                "serif generic must resolve to Liberation Serif (chromium Times New Roman alias), got {:?}",
                family_of("serif")
            );
        }
        if std::path::Path::new("/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf").exists() {
            assert_eq!(
                family_of("sans-serif").as_deref(),
                Some("Liberation Sans"),
                "sans-serif generic must resolve to Liberation Sans (chromium Arial alias), got {:?}",
                family_of("sans-serif")
            );
        }
        if std::path::Path::new("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf").exists()
            && !std::path::Path::new("/usr/share/fonts/truetype/msttcorefonts/SegoeUI.ttf").exists()
        {
            assert_eq!(
                family_of("Segoe UI").as_deref(),
                Some("Noto Sans"),
                "missing Segoe UI must substitute Noto Sans like fontconfig, got {:?}",
                family_of("Segoe UI")
            );
        }
        let cjk_ttc = std::path::Path::new("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc");
        if cjk_ttc.exists() {
            assert_eq!(
                family_of("monospace").as_deref(),
                Some("Noto Sans Mono CJK SC"),
                "monospace generic must resolve to ttc face 7 (fc-match monospace true face), got {:?}",
                family_of("monospace")
            );
        }
    }

    /// P9-D2（R5072）：bold 角色族须有完整 [Regular, Bold] 谱——w400 命中 Regular、
    /// w700 命中 Bold。此前只载 DejaVuSans-Bold：family_map 单 face，"DejaVu Sans"
    /// 任意字重都命中 Bold（probe2 A3）。system-ui/cursive/fantasy 的 :700 与
    /// sans-serif:700 同值；monospace:700 族内回退（生产清单下 mono 族单 face）。
    /// DejaVu Regular 缺失（极简环境）时跳过族谱断言。
    #[test]
    fn p9d2_bold_role_family_pairs_regular_with_bold() {
        let platform = load_platform_fonts();
        let resolver = platform.loader.build_font_resolver();

        if std::path::Path::new("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf").exists() {
            let regular = resolver
                .get("DejaVu Sans")
                .copied()
                .expect("DejaVu Sans registered when its Regular face is loaded");
            let bold = resolver
                .get("DejaVu Sans:700")
                .copied()
                .expect("DejaVu Sans:700 registered (family_map second face)");
            assert_ne!(
                regular, bold,
                "P9-D2: 'DejaVu Sans' w400 must resolve to the Regular face, not the Bold face"
            );
        } else {
            eprintln!("p9d2: DejaVu Sans Regular not found, skip family-pair assertion");
        }

        // primary 族（Noto Sans）：GitHub 栈含 "Noto Sans"（先于 sans-serif），
        // w700 须能命中 Bold face（R5072 首页标题细体残口的回归锚）。
        if std::path::Path::new("/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf").exists() {
            let regular = resolver
                .get("Noto Sans")
                .copied()
                .expect("Noto Sans registered (primary role)");
            let bold = resolver
                .get("Noto Sans:700")
                .copied()
                .expect("Noto Sans:700 registered (primary-bold companion)");
            assert_ne!(
                regular, bold,
                "P9-D2: 'Noto Sans' w700 must reach the Bold face, not stop at Regular"
            );
        }

        assert_eq!(
            resolver.get("system-ui:700"),
            resolver.get("sans-serif:700"),
            "P9-D2: system-ui:700 must share the sans-serif:700 face (same family)"
        );
        assert_eq!(
            resolver.get("cursive:700"),
            resolver.get("sans-serif:700"),
            "P9-D2: cursive:700 must share the sans-serif:700 face (same family)"
        );
        assert_eq!(
            resolver.get("fantasy:700"),
            resolver.get("sans-serif:700"),
            "P9-D2: fantasy:700 must share the sans-serif:700 face (same family)"
        );
        assert_eq!(
            resolver.get("monospace:700"),
            resolver.get("monospace"),
            "P9-D2: monospace:700 must stay within the mono family (single-face family falls back to itself)"
        );
    }

    /// P9-D2 DF-1（R5072 返修）：load_first 跨角色路径去重——同路径二次调用被跳过
    /// （返回 None 且不载入）。缺陷形态：极简环境 primary 与 bold-regular 命中同一
    /// DejaVuSans.ttf，重复 face 占据 family_map 第二位，自动注册的 {family}:700
    /// 指向重复 Regular（w700 落细体）。本机无对应字体时跳过。
    #[test]
    fn p9d2_df1_load_first_dedups_already_loaded_path() {
        let candidate = [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        ]
        .into_iter()
        .find(|p| std::path::Path::new(p).exists());
        let Some(path) = candidate else {
            eprintln!("p9d2 DF-1: no DejaVu/Liberation regular font on this machine, skip dedup assertion");
            return;
        };
        let paths = [path];
        let mut loader = FontLoader::new();
        let mut seen = std::collections::HashSet::new();
        let first = load_first(&mut loader, &paths, 0, "dedup-probe-a", &mut seen);
        assert!(first.is_some(), "first load of an existing font must succeed");
        let second = load_first(&mut loader, &paths, 0, "dedup-probe-b", &mut seen);
        assert!(
            second.is_none(),
            "second load of the same path must be skipped (DF-1 dedup)"
        );
    }
}
