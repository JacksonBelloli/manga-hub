use std::path::Path;

use tokio::io::AsyncReadExt;

pub const MIN_IMAGE_BYTES: u64 = 12;
pub const MAX_PAGE_IMAGE_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Jpeg,
    Png,
    Webp,
    Gif,
    Avif,
}

impl ImageFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Gif => "gif",
            Self::Avif => "avif",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ImageValidationError {
    #[error("Image file could not be read: {0}")]
    Io(#[from] std::io::Error),

    #[error("Image file is empty or truncated ({size} bytes)")]
    TooSmall { size: u64 },

    #[error("Image file exceeds maximum allowed size ({size} bytes)")]
    TooLarge { size: u64 },

    #[error("Unrecognized or unsupported image format")]
    UnsupportedFormat,
}

pub fn detect_image_format(header: &[u8]) -> Option<ImageFormat> {
    if header.len() >= 3 && header[0] == 0xFF && header[1] == 0xD8 && header[2] == 0xFF {
        return Some(ImageFormat::Jpeg);
    }

    if header.len() >= 8 && header[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        return Some(ImageFormat::Png);
    }

    if header.len() >= 12 && &header[0..4] == b"RIFF" && &header[8..12] == b"WEBP" {
        return Some(ImageFormat::Webp);
    }

    if header.len() >= 6 && (&header[..6] == b"GIF87a" || &header[..6] == b"GIF89a") {
        return Some(ImageFormat::Gif);
    }

    if header.len() >= 12 && &header[4..8] == b"ftyp" {
        let brand = &header[8..12];
        if brand == b"avif" || brand == b"avis" || brand == b"mif1" {
            return Some(ImageFormat::Avif);
        }
    }

    None
}

pub async fn validate_image_file(path: &Path) -> Result<(ImageFormat, u64), ImageValidationError> {
    let metadata = tokio::fs::metadata(path).await?;
    let size = metadata.len();

    if size < MIN_IMAGE_BYTES {
        return Err(ImageValidationError::TooSmall { size });
    }

    if size > MAX_PAGE_IMAGE_BYTES {
        return Err(ImageValidationError::TooLarge { size });
    }

    let mut file = tokio::fs::File::open(path).await?;
    let mut header = [0u8; 32];
    let bytes_read = file.read(&mut header).await?;

    let format =
        detect_image_format(&header[..bytes_read]).ok_or(ImageValidationError::UnsupportedFormat)?;

    Ok((format, size))
}
