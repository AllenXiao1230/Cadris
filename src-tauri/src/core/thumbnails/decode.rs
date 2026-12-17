use super::raw_preview::{
    extract_embedded_jpeg_preview, read_raw_exif_orientation, RAW_EXTENSIONS,
};
use crate::{core::paths::image_extension, models::ThumbnailVariant};
use fast_image_resize as fir;
use image::{
    codecs::png::{CompressionType, FilterType, PngEncoder},
    ImageDecoder, ImageEncoder,
};
use std::{cell::RefCell, fs, io::Cursor, path::Path};

#[cfg(target_os = "macos")]
use std::{
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

thread_local! {
    static THUMB_RESIZER: RefCell<fir::Resizer> = RefCell::new(fir::Resizer::new());
}

fn thumbnail_dimensions(width: u32, height: u32, edge: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= edge {
        return (width, height);
    }
    let scale = edge as f64 / longest as f64;
    (
        (width as f64 * scale).round().max(1.0) as u32,
        (height as f64 * scale).round().max(1.0) as u32,
    )
}

fn resize_options_for(variant: ThumbnailVariant, profile: &str) -> fir::ResizeOptions {
    let filter = match (variant, profile) {
        (ThumbnailVariant::Grid, "speed") => fir::FilterType::Bilinear,
        (ThumbnailVariant::Grid, "balanced") => fir::FilterType::CatmullRom,
        _ => fir::FilterType::Lanczos3,
    };
    fir::ResizeOptions::new().resize_alg(fir::ResizeAlg::Convolution(filter))
}

fn resize_for_thumbnail(
    decoded: image::DynamicImage,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<image::DynamicImage, String> {
    let preserve_alpha =
        matches!(variant, ThumbnailVariant::Original) && decoded.color().has_alpha();
    let options = resize_options_for(variant, profile);
    if preserve_alpha {
        let rgba = decoded.into_rgba8();
        let (width, height) = rgba.dimensions();
        let (thumbnail_width, thumbnail_height) = variant
            .edge(profile)
            .map(|edge| thumbnail_dimensions(width, height, edge))
            .unwrap_or((width, height));
        if (width, height) == (thumbnail_width, thumbnail_height) {
            return Ok(image::DynamicImage::ImageRgba8(rgba));
        }
        let source =
            fir::images::Image::from_vec_u8(width, height, rgba.into_raw(), fir::PixelType::U8x4)
                .map_err(|error| format!("無法準備縮圖像素：{error}"))?;
        let mut target =
            fir::images::Image::new(thumbnail_width, thumbnail_height, fir::PixelType::U8x4);
        THUMB_RESIZER
            .with(|resizer| resizer.borrow_mut().resize(&source, &mut target, &options))
            .map_err(|error| format!("無法縮放縮圖：{error}"))?;
        let image =
            image::RgbaImage::from_raw(thumbnail_width, thumbnail_height, target.into_vec())
                .ok_or_else(|| "無法建立縮放後的縮圖".to_string())?;
        return Ok(image::DynamicImage::ImageRgba8(image));
    }

    let rgb = decoded.into_rgb8();
    let (width, height) = rgb.dimensions();
    let (thumbnail_width, thumbnail_height) = variant
        .edge(profile)
        .map(|edge| thumbnail_dimensions(width, height, edge))
        .unwrap_or((width, height));
    if (width, height) == (thumbnail_width, thumbnail_height) {
        return Ok(image::DynamicImage::ImageRgb8(rgb));
    }
    let source =
        fir::images::Image::from_vec_u8(width, height, rgb.into_raw(), fir::PixelType::U8x3)
            .map_err(|error| format!("無法準備縮圖像素：{error}"))?;
    let mut target =
        fir::images::Image::new(thumbnail_width, thumbnail_height, fir::PixelType::U8x3);
    THUMB_RESIZER
        .with(|resizer| resizer.borrow_mut().resize(&source, &mut target, &options))
        .map_err(|error| format!("無法縮放縮圖：{error}"))?;
    let image = image::RgbImage::from_raw(thumbnail_width, thumbnail_height, target.into_vec())
        .ok_or_else(|| "無法建立縮放後的縮圖".to_string())?;
    Ok(image::DynamicImage::ImageRgb8(image))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum GeneratedFormat {
    Jpeg,
    Png,
}

impl GeneratedFormat {
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
        }
    }
}

fn has_effective_alpha(image: &image::DynamicImage) -> bool {
    if !image.color().has_alpha() {
        return false;
    }
    match image {
        image::DynamicImage::ImageRgba8(buffer) => buffer.pixels().any(|pixel| pixel[3] < 255),
        image::DynamicImage::ImageLumaA8(buffer) => buffer.pixels().any(|pixel| pixel[1] < 255),
        image::DynamicImage::ImageRgba16(buffer) => {
            buffer.pixels().any(|pixel| pixel[3] < u16::MAX)
        }
        image::DynamicImage::ImageLumaA16(buffer) => {
            buffer.pixels().any(|pixel| pixel[1] < u16::MAX)
        }
        image::DynamicImage::ImageRgba32F(buffer) => {
            buffer.pixels().any(|pixel| pixel[3] < 1.0 - f32::EPSILON)
        }
        _ => false,
    }
}

fn write_preview_image(
    decoded: image::DynamicImage,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
    icc_profile: Option<&[u8]>,
) -> Result<Option<GeneratedFormat>, String> {
    let thumbnail = resize_for_thumbnail(decoded, variant, profile)?;
    let write_png =
        matches!(variant, ThumbnailVariant::Original) && has_effective_alpha(&thumbnail);
    let file =
        fs::File::create(temporary_path).map_err(|error| format!("無法建立縮圖：{error}"))?;
    if write_png {
        let mut encoder =
            PngEncoder::new_with_quality(file, CompressionType::Fast, FilterType::Sub);
        if let Some(icc) = icc_profile.filter(|bytes| !bytes.is_empty()) {
            let _ = encoder.set_icc_profile(icc.to_vec());
        }
        encoder
            .write_image(
                thumbnail.as_bytes(),
                thumbnail.width(),
                thumbnail.height(),
                thumbnail.color().into(),
            )
            .map_err(|error| format!("無法寫入原始尺寸預覽：{error}"))?;
        Ok(Some(GeneratedFormat::Png))
    } else {
        let rgb_thumbnail = if thumbnail.color().has_alpha() {
            image::DynamicImage::ImageRgb8(thumbnail.into_rgb8())
        } else {
            thumbnail
        };
        let mut encoder =
            image::codecs::jpeg::JpegEncoder::new_with_quality(file, variant.jpeg_quality(profile));
        if let Some(icc) = icc_profile.filter(|bytes| !bytes.is_empty()) {
            let _ = encoder.set_icc_profile(icc.to_vec());
        }
        encoder
            .encode_image(&rgb_thumbnail)
            .map_err(|error| format!("無法寫入縮圖：{error}"))?;
        Ok(Some(GeneratedFormat::Jpeg))
    }
}

fn create_embedded_raw_thumbnail(
    photo_path: &Path,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<Option<GeneratedFormat>, String> {
    let Some(extension) = image_extension(photo_path) else {
        return Ok(None);
    };
    if !RAW_EXTENSIONS.contains(&extension.as_str()) {
        return Ok(None);
    }
    let min_edge = match variant {
        ThumbnailVariant::Grid => 320,
        ThumbnailVariant::Detail => 900,
        ThumbnailVariant::Original => 1200,
    };
    let Some(bytes) = extract_embedded_jpeg_preview(photo_path, min_edge, variant.edge(profile))
    else {
        return Ok(None);
    };
    let Ok(reader) = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format() else {
        return Ok(None);
    };
    let Ok(mut decoder) = reader.into_decoder() else {
        return Ok(None);
    };
    let icc_profile = decoder.icc_profile().ok().flatten();
    let orientation = match decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms)
    {
        image::metadata::Orientation::NoTransforms => read_raw_exif_orientation(photo_path)
            .unwrap_or(image::metadata::Orientation::NoTransforms),
        embedded_orientation => embedded_orientation,
    };
    let Some((_permit, decoded)) = crate::core::image_budget::decode(decoder, orientation) else {
        return Ok(None);
    };
    write_preview_image(
        decoded,
        temporary_path,
        variant,
        profile,
        icc_profile.as_deref(),
    )
}

pub(crate) fn create_rust_thumbnail(
    photo_path: &Path,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<Option<GeneratedFormat>, String> {
    // TIFF-based RAW formats (NEF/ARW/DNG/CR2/ORF/RW2) carry tiny IFD0 thumbnails (~160x120)
    // that the `image` TIFF decoder would mistakenly decode as full-resolution Originals.
    if image_extension(photo_path).is_some_and(|ext| RAW_EXTENSIONS.contains(&ext.as_str())) {
        return Ok(None);
    }
    let Ok(reader) = image::ImageReader::open(photo_path) else {
        return Ok(None);
    };
    let Ok(reader) = reader.with_guessed_format() else {
        return Ok(None);
    };
    let Ok(mut decoder) = reader.into_decoder() else {
        return Ok(None);
    };
    let icc_profile = decoder.icc_profile().ok().flatten();
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let Some((_permit, decoded)) = crate::core::image_budget::decode(decoder, orientation) else {
        return Ok(None);
    };
    write_preview_image(
        decoded,
        temporary_path,
        variant,
        profile,
        icc_profile.as_deref(),
    )
}

/// Native macOS ImageIO decoder/encoder via C FFI (zero subprocess overhead for HEIC/RAW/AVIF).
#[cfg(target_os = "macos")]
mod macos_imageio {
    use super::GeneratedFormat;
    use crate::models::ThumbnailVariant;
    use std::{ffi::c_void, os::unix::ffi::OsStrExt, path::Path, ptr};

    type CFTypeRef = *const c_void;
    type CFAllocatorRef = *const c_void;
    type CFURLRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFNumberRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CGImageSourceRef = *const c_void;
    type CGImageDestinationRef = *const c_void;
    type CGImageRef = *const c_void;

    const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const CF_NUMBER_SINT32_TYPE: isize = 3;
    const CF_NUMBER_FLOAT64_TYPE: isize = 6;
    const ORIGINAL_MAX_EDGE: i32 = 16_384;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFBooleanTrue: CFTypeRef;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;

        fn CFRelease(cf: CFTypeRef);
        fn CFURLCreateFromFileSystemRepresentation(
            allocator: CFAllocatorRef,
            buffer: *const u8,
            buf_len: isize,
            is_directory: u8,
        ) -> CFURLRef;
        fn CFStringCreateWithBytes(
            alloc: CFAllocatorRef,
            bytes: *const u8,
            num_bytes: isize,
            encoding: u32,
            is_external_representation: u8,
        ) -> CFStringRef;
        fn CFNumberCreate(
            allocator: CFAllocatorRef,
            the_type: isize,
            value_ptr: *const c_void,
        ) -> CFNumberRef;
        fn CFDictionaryCreate(
            allocator: CFAllocatorRef,
            keys: *const CFTypeRef,
            values: *const CFTypeRef,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> CFDictionaryRef;
    }

    #[link(name = "ImageIO", kind = "framework")]
    extern "C" {
        static kCGImageSourceCreateThumbnailFromImageAlways: CFStringRef;
        static kCGImageSourceCreateThumbnailWithTransform: CFStringRef;
        static kCGImageSourceThumbnailMaxPixelSize: CFStringRef;
        static kCGImageDestinationLossyCompressionQuality: CFStringRef;

        fn CGImageSourceCreateWithURL(url: CFURLRef, options: CFDictionaryRef) -> CGImageSourceRef;
        fn CGImageSourceCreateThumbnailAtIndex(
            isrc: CGImageSourceRef,
            index: usize,
            options: CFDictionaryRef,
        ) -> CGImageRef;
        fn CGImageDestinationCreateWithURL(
            url: CFURLRef,
            uti: CFStringRef,
            count: usize,
            options: CFDictionaryRef,
        ) -> CGImageDestinationRef;
        fn CGImageDestinationAddImage(
            idst: CGImageDestinationRef,
            image: CGImageRef,
            properties: CFDictionaryRef,
        );
        fn CGImageDestinationFinalize(idst: CGImageDestinationRef) -> bool;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGImageRelease(image: CGImageRef);
        fn CGImageGetAlphaInfo(image: CGImageRef) -> u32;
    }

    const CG_IMAGE_ALPHA_NONE: u32 = 0;
    const CG_IMAGE_ALPHA_NONE_SKIP_LAST: u32 = 5;
    const CG_IMAGE_ALPHA_NONE_SKIP_FIRST: u32 = 6;

    struct CfOwned(CFTypeRef);

    impl CfOwned {
        fn wrap(ptr: CFTypeRef) -> Option<Self> {
            (!ptr.is_null()).then_some(Self(ptr))
        }

        fn as_ptr(&self) -> CFTypeRef {
            self.0
        }
    }

    impl Drop for CfOwned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    CFRelease(self.0);
                }
            }
        }
    }

    struct CgImageOwned(CGImageRef);

    impl CgImageOwned {
        fn wrap(ptr: CGImageRef) -> Option<Self> {
            (!ptr.is_null()).then_some(Self(ptr))
        }

        fn as_ptr(&self) -> CGImageRef {
            self.0
        }
    }

    impl Drop for CgImageOwned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    CGImageRelease(self.0);
                }
            }
        }
    }

    fn cf_url(path: &Path) -> Option<CfOwned> {
        let bytes = path.as_os_str().as_bytes();
        let raw = unsafe {
            CFURLCreateFromFileSystemRepresentation(
                ptr::null(),
                bytes.as_ptr(),
                bytes.len() as isize,
                0,
            )
        };
        CfOwned::wrap(raw)
    }

    fn cf_string(text: &str) -> Option<CfOwned> {
        let raw = unsafe {
            CFStringCreateWithBytes(
                ptr::null(),
                text.as_ptr(),
                text.len() as isize,
                CF_STRING_ENCODING_UTF8,
                0,
            )
        };
        CfOwned::wrap(raw)
    }

    fn cf_number_i32(value: i32) -> Option<CfOwned> {
        let raw = unsafe {
            CFNumberCreate(
                ptr::null(),
                CF_NUMBER_SINT32_TYPE,
                (&value as *const i32).cast::<c_void>(),
            )
        };
        CfOwned::wrap(raw)
    }

    fn cf_number_f64(value: f64) -> Option<CfOwned> {
        let raw = unsafe {
            CFNumberCreate(
                ptr::null(),
                CF_NUMBER_FLOAT64_TYPE,
                (&value as *const f64).cast::<c_void>(),
            )
        };
        CfOwned::wrap(raw)
    }

    fn cf_dictionary(keys: &[CFTypeRef], values: &[CFTypeRef]) -> Option<CfOwned> {
        debug_assert_eq!(keys.len(), values.len());
        let raw = unsafe {
            CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                keys.len() as isize,
                &kCFTypeDictionaryKeyCallBacks as *const c_void,
                &kCFTypeDictionaryValueCallBacks as *const c_void,
            )
        };
        CfOwned::wrap(raw)
    }

    pub(super) fn create_imageio_thumbnail(
        photo_path: &Path,
        temporary_path: &Path,
        variant: ThumbnailVariant,
        profile: &str,
    ) -> Option<GeneratedFormat> {
        let src_url = cf_url(photo_path)?;
        let dst_url = cf_url(temporary_path)?;
        let source =
            CfOwned::wrap(unsafe { CGImageSourceCreateWithURL(src_url.as_ptr(), ptr::null()) })?;

        let max_edge = variant
            .edge(profile)
            .map(|edge| edge.min(ORIGINAL_MAX_EDGE as u32) as i32)
            .unwrap_or(ORIGINAL_MAX_EDGE);
        let max_edge_num = cf_number_i32(max_edge)?;

        let thumb_keys = unsafe {
            [
                kCGImageSourceCreateThumbnailFromImageAlways,
                kCGImageSourceCreateThumbnailWithTransform,
                kCGImageSourceThumbnailMaxPixelSize,
            ]
        };
        let thumb_vals = unsafe { [kCFBooleanTrue, kCFBooleanTrue, max_edge_num.as_ptr()] };
        let thumb_options = cf_dictionary(&thumb_keys, &thumb_vals)?;

        let cg_image = CgImageOwned::wrap(unsafe {
            CGImageSourceCreateThumbnailAtIndex(source.as_ptr(), 0, thumb_options.as_ptr())
        })?;

        let alpha_info = unsafe { CGImageGetAlphaInfo(cg_image.as_ptr()) };
        let has_alpha = !matches!(
            alpha_info,
            CG_IMAGE_ALPHA_NONE | CG_IMAGE_ALPHA_NONE_SKIP_LAST | CG_IMAGE_ALPHA_NONE_SKIP_FIRST
        );
        let write_png = matches!(variant, ThumbnailVariant::Original) && has_alpha;
        let uti_name = if write_png {
            "public.png"
        } else {
            "public.jpeg"
        };
        let uti = cf_string(uti_name)?;
        let destination = CfOwned::wrap(unsafe {
            CGImageDestinationCreateWithURL(dst_url.as_ptr(), uti.as_ptr(), 1, ptr::null())
        })?;

        let dest_props = if write_png {
            None
        } else {
            let quality = (variant.jpeg_quality(profile) as f64 / 100.0).clamp(0.1, 1.0);
            let quality_num = cf_number_f64(quality);
            quality_num.and_then(|num| {
                let keys = unsafe { [kCGImageDestinationLossyCompressionQuality] };
                let vals = [num.as_ptr()];
                cf_dictionary(&keys, &vals)
            })
        };

        let ok = unsafe {
            CGImageDestinationAddImage(
                destination.as_ptr(),
                cg_image.as_ptr(),
                dest_props.as_ref().map_or(ptr::null(), CfOwned::as_ptr),
            );
            CGImageDestinationFinalize(destination.as_ptr()) && temporary_path.is_file()
        };
        ok.then_some(if write_png {
            GeneratedFormat::Png
        } else {
            GeneratedFormat::Jpeg
        })
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn create_macos_imageio_thumbnail(
    photo_path: &Path,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
) -> Option<GeneratedFormat> {
    macos_imageio::create_imageio_thumbnail(photo_path, temporary_path, variant, profile)
}

#[cfg(target_os = "macos")]
fn create_sips_thumbnail(
    photo_path: &Path,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<Option<GeneratedFormat>, String> {
    const SIPS_TIMEOUT: Duration = Duration::from_secs(30);
    let mut command = Command::new("/usr/bin/sips");
    command
        .args([
            "-s",
            "format",
            "jpeg",
            "-s",
            "formatOptions",
            &variant.jpeg_quality(profile).to_string(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(edge) = variant.edge(profile) {
        command.args(["-Z", &edge.to_string()]);
    }
    let mut child = command
        .arg(photo_path)
        .arg("--out")
        .arg(temporary_path)
        .spawn()
        .map_err(|error| format!("無法啟動 macOS 影像預覽：{error}"))?;
    let deadline = Instant::now() + SIPS_TIMEOUT;
    let mut poll_ms = 5_u64;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return Ok(
                    (status.success() && temporary_path.is_file()).then_some(GeneratedFormat::Jpeg)
                )
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("macOS 影像預覽轉換逾時".into());
                }
                thread::sleep(Duration::from_millis(poll_ms));
                poll_ms = (poll_ms + 3).min(20);
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("無法等待 macOS 影像預覽：{error}"));
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn create_platform_thumbnail(
    photo_path: &Path,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<Option<GeneratedFormat>, String> {
    if let Some(format) =
        create_macos_imageio_thumbnail(photo_path, temporary_path, variant, profile)
    {
        return Ok(Some(format));
    }
    let _ = fs::remove_file(temporary_path);
    create_sips_thumbnail(photo_path, temporary_path, variant, profile)
}

/// Native Windows Imaging Component (WIC) decoder via COM (HEIC/HEIF/RAW/WebP/TIFF/JPEG/PNG).
#[cfg(target_os = "windows")]
mod windows_wic {
    use super::{
        read_raw_exif_orientation, thumbnail_dimensions, write_preview_image, GeneratedFormat,
        RAW_EXTENSIONS,
    };
    use crate::{core::paths::image_extension, models::ThumbnailVariant};
    use std::{os::windows::ffi::OsStrExt, path::Path, ptr};
    use windows::{
        core::{w, Interface, PCWSTR},
        Win32::{
            Foundation::{GENERIC_READ, RPC_E_CHANGED_MODE},
            Graphics::Imaging::{
                CLSID_WICImagingFactory, GUID_WICPixelFormat24bppRGB, GUID_WICPixelFormat32bppRGBA,
                IWICBitmapFrameDecode, IWICBitmapSource, IWICImagingFactory,
                WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
                WICBitmapInterpolationModeHighQualityCubic, WICBitmapPaletteTypeCustom,
                WICDecodeMetadataCacheOnDemand,
            },
            System::Com::{
                CoCreateInstance, CoInitializeEx, CoUninitialize,
                StructuredStorage::{PropVariantClear, PropVariantToUInt16, PROPVARIANT},
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
            },
        },
    };

    const ORIGINAL_MAX_EDGE: u32 = 16_384;
    const MAX_WIC_BUFFER_BYTES: usize = 256 * 1024 * 1024;

    struct ComGuard {
        should_uninitialize: bool,
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.should_uninitialize {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    thread_local! {
        static WIC_COM_INIT: Option<ComGuard> = {
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if hr.ok().is_ok() {
                Some(ComGuard {
                    should_uninitialize: true,
                })
            } else if hr == RPC_E_CHANGED_MODE {
                // Thread already initialized COM in another apartment model (e.g. STA).
                // WIC still works, and we must not call CoUninitialize on someone else's init.
                Some(ComGuard {
                    should_uninitialize: false,
                })
            } else {
                None
            }
        };
    }

    fn ensure_com_initialized() -> bool {
        WIC_COM_INIT.with(Option::is_some)
    }

    fn read_wic_orientation(frame: &IWICBitmapFrameDecode) -> Option<image::metadata::Orientation> {
        let reader = unsafe { frame.GetMetadataQueryReader() }.ok()?;
        for query in [
            w!("System.Photo.Orientation"),
            w!("/app1/ifd/{ushort=274}"),
            w!("/ifd/{ushort=274}"),
        ] {
            let mut value = PROPVARIANT::default();
            let got = unsafe { reader.GetMetadataByName(query, &mut value) }.is_ok();
            let parsed = if got {
                unsafe { PropVariantToUInt16(&value) }.ok()
            } else {
                None
            };
            let _ = unsafe { PropVariantClear(&mut value) };
            if let Some(orientation) = parsed
                .and_then(|code| u8::try_from(code).ok())
                .and_then(image::metadata::Orientation::from_exif)
            {
                return Some(orientation);
            }
        }
        None
    }

    fn copy_wic_pixels(
        factory: &IWICImagingFactory,
        source: &IWICBitmapSource,
        width: u32,
        height: u32,
        preserve_alpha: bool,
    ) -> Option<image::DynamicImage> {
        let (target_format, channels) = if preserve_alpha {
            (GUID_WICPixelFormat32bppRGBA, 4_usize)
        } else {
            (GUID_WICPixelFormat24bppRGB, 3_usize)
        };
        let stride_usize = (width as usize).checked_mul(channels)?;
        let stride = u32::try_from(stride_usize).ok()?;
        let buffer_len = stride_usize.checked_mul(height as usize)?;
        if buffer_len == 0 || buffer_len > MAX_WIC_BUFFER_BYTES {
            return None;
        }

        let converter = unsafe { factory.CreateFormatConverter() }.ok()?;
        unsafe {
            converter.Initialize(
                source,
                &target_format,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
        }
        .ok()?;

        let mut pixels = Vec::new();
        pixels.try_reserve_exact(buffer_len).ok()?;
        pixels.resize(buffer_len, 0_u8);
        unsafe { converter.CopyPixels(ptr::null(), stride, &mut pixels) }.ok()?;

        if preserve_alpha {
            image::RgbaImage::from_raw(width, height, pixels).map(image::DynamicImage::ImageRgba8)
        } else {
            image::RgbImage::from_raw(width, height, pixels).map(image::DynamicImage::ImageRgb8)
        }
    }

    fn decode_wic_image(
        photo_path: &Path,
        variant: ThumbnailVariant,
        profile: &str,
    ) -> Option<image::DynamicImage> {
        if !ensure_com_initialized() {
            return None;
        }
        let factory: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .ok()?;

        let wide_path: Vec<u16> = photo_path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let decoder = unsafe {
            factory.CreateDecoderFromFilename(
                PCWSTR::from_raw(wide_path.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
        }
        .ok()?;
        let frame = unsafe { decoder.GetFrame(0) }.ok()?;
        let orientation = read_wic_orientation(&frame)
            .or_else(|| read_raw_exif_orientation(photo_path))
            .unwrap_or(image::metadata::Orientation::NoTransforms);

        let frame_source: IWICBitmapSource = frame.cast().ok()?;
        let mut src_width = 0_u32;
        let mut src_height = 0_u32;
        unsafe { frame_source.GetSize(&mut src_width, &mut src_height) }.ok()?;
        if src_width == 0 || src_height == 0 {
            return None;
        }

        let max_edge = variant
            .edge(profile)
            .map(|edge| edge.min(ORIGINAL_MAX_EDGE))
            .unwrap_or(ORIGINAL_MAX_EDGE);
        let (dst_width, dst_height) = thumbnail_dimensions(src_width, src_height, max_edge);
        let is_opaque_camera_format = image_extension(photo_path).is_some_and(|ext| {
            matches!(ext.as_str(), "jpg" | "jpeg" | "heic" | "heif")
                || RAW_EXTENSIONS.contains(&ext.as_str())
        });
        let preserve_alpha =
            matches!(variant, ThumbnailVariant::Original) && !is_opaque_camera_format;

        let scaled_image = if (dst_width, dst_height) != (src_width, src_height) {
            let interpolation = match (variant, profile) {
                (ThumbnailVariant::Grid, "speed" | "balanced") => WICBitmapInterpolationModeFant,
                _ => WICBitmapInterpolationModeHighQualityCubic,
            };
            unsafe { factory.CreateBitmapScaler() }
                .and_then(|scaler| {
                    unsafe {
                        scaler.Initialize(&frame_source, dst_width, dst_height, interpolation)
                    }?;
                    scaler.cast::<IWICBitmapSource>()
                })
                .ok()
                .and_then(|scaled_source| {
                    copy_wic_pixels(
                        &factory,
                        &scaled_source,
                        dst_width,
                        dst_height,
                        preserve_alpha,
                    )
                })
        } else {
            None
        };

        let mut decoded = scaled_image.or_else(|| {
            copy_wic_pixels(
                &factory,
                &frame_source,
                src_width,
                src_height,
                preserve_alpha,
            )
        })?;
        decoded.apply_orientation(orientation);
        Some(decoded)
    }

    pub(super) fn create_wic_thumbnail(
        photo_path: &Path,
        temporary_path: &Path,
        variant: ThumbnailVariant,
        profile: &str,
    ) -> Result<Option<GeneratedFormat>, String> {
        let Some(decoded) = decode_wic_image(photo_path, variant, profile) else {
            return Ok(None);
        };
        let icc_profile = crate::core::color::extract_file_icc_profile(photo_path);
        write_preview_image(
            decoded,
            temporary_path,
            variant,
            profile,
            icc_profile.as_deref(),
        )
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn create_windows_wic_thumbnail(
    photo_path: &Path,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<Option<GeneratedFormat>, String> {
    windows_wic::create_wic_thumbnail(photo_path, temporary_path, variant, profile)
}

#[cfg(target_os = "windows")]
fn create_platform_thumbnail(
    photo_path: &Path,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<Option<GeneratedFormat>, String> {
    create_windows_wic_thumbnail(photo_path, temporary_path, variant, profile)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn create_platform_thumbnail(
    _: &Path,
    _: &Path,
    _: ThumbnailVariant,
    _: &str,
) -> Result<Option<GeneratedFormat>, String> {
    Ok(None)
}

fn create_jxl_thumbnail(
    photo_path: &Path,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<Option<GeneratedFormat>, String> {
    if image_extension(photo_path).as_deref() != Some("jxl") {
        return Ok(None);
    }
    let Some((_permit, decoded, icc_profile)) =
        crate::core::raw_engine::decode_jxl_image(photo_path)
    else {
        return Ok(None);
    };
    write_preview_image(
        decoded,
        temporary_path,
        variant,
        profile,
        icc_profile.as_deref(),
    )
}

fn create_rawler_thumbnail(
    photo_path: &Path,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<Option<GeneratedFormat>, String> {
    let Some(extension) = image_extension(photo_path) else {
        return Ok(None);
    };
    if !RAW_EXTENSIONS.contains(&extension.as_str()) {
        return Ok(None);
    }
    let Some((_permit, decoded)) = crate::core::raw_engine::decode_rawler_image(photo_path) else {
        return Ok(None);
    };
    write_preview_image(decoded, temporary_path, variant, profile, None)
}

pub(super) fn generate_thumbnail_file(
    photo_path: &Path,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<Option<GeneratedFormat>, String> {
    // For RAW grid/detail previews, extract embedded JPEG first (30-100x faster than full RAW demosaic).
    if !matches!(variant, ThumbnailVariant::Original) {
        if let Some(format) =
            create_embedded_raw_thumbnail(photo_path, temporary_path, variant, profile)?
        {
            return Ok(Some(format));
        }
    }
    if let Some(format) = create_rust_thumbnail(photo_path, temporary_path, variant, profile)? {
        return Ok(Some(format));
    }
    if let Some(format) = create_jxl_thumbnail(photo_path, temporary_path, variant, profile)? {
        return Ok(Some(format));
    }
    {
        // Native codecs can allocate the full frame even for a scaled thumbnail; cap Original at
        // 256 MiB (half of CAPACITY) so one RAW/HEIC decode does not stall all concurrent thumbnails.
        let _permit =
            crate::core::image_budget::reserve(if matches!(variant, ThumbnailVariant::Original) {
                256 << 20
            } else {
                160 << 20
            });
        if let Some(format) =
            create_platform_thumbnail(photo_path, temporary_path, variant, profile)?
        {
            return Ok(Some(format));
        }
    }
    if matches!(variant, ThumbnailVariant::Original) {
        if let Some(format) =
            create_embedded_raw_thumbnail(photo_path, temporary_path, variant, profile)?
        {
            return Ok(Some(format));
        }
    }
    create_rawler_thumbnail(photo_path, temporary_path, variant, profile)
}
