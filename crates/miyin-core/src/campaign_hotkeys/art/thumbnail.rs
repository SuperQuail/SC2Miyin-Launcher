//! 限制源贴图的体积和尺寸，只返回重新编码的小 PNG。不会把包内文件直接交给 WebView。

use whiteout::textures::{DdsParser, PixelFormat, PngParser, PngWriter, TgaParser};

fn size_ok(width: u32, height: u32) -> bool {
    (1..=512).contains(&width) && (1..=512).contains(&height)
}

pub fn png(bytes: &[u8], path: &str) -> Option<Vec<u8>> {
    if bytes.len() > 2 << 20 || bytes.len() < 18 {
        return None;
    }
    let word = |start| {
        bytes
            .get(start..start + 4)?
            .try_into()
            .ok()
            .map(u32::from_le_bytes)
    };
    let mut texture = if bytes.starts_with(b"DDS ") {
        if bytes.len() < 128
            || !size_ok(word(16)?, word(12)?)
            || word(24)? > 1
            || word(28)? > 10
            || word(112)? != 0
            || (&bytes[84..88] == b"DX10" && word(140)? != 1)
        {
            return None;
        }
        DdsParser::new().parse(bytes)?
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        if !size_ok(word(16)?.swap_bytes(), word(20)?.swap_bytes()) {
            return None;
        }
        PngParser::new().parse(bytes)?
    } else if path.ends_with(".tga") {
        let size = word(12)?;
        if !size_ok(size & 0xffff, size >> 16) {
            return None;
        }
        TgaParser::new().parse(bytes)?
    } else {
        return None;
    };
    if !size_ok(texture.width(), texture.height()) || texture.layer_count() != 1 {
        return None;
    }
    texture.convert_to(PixelFormat::RGBA8);
    let largest = texture.width().max(texture.height());
    if largest > 96
        && texture
            .downscale((largest / 97).ilog2() + 1, None)
            .is_some()
    {
        return None;
    }
    let png = PngWriter::new().write(&texture);
    (!png.is_empty() && png.len() <= 64 << 10).then(|| png.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_and_oversized_images_are_ignored() {
        assert!(png(b"DDS ", "a.dds").is_none());
        let mut dds = [0u8; 128];
        dds[..4].copy_from_slice(b"DDS ");
        dds[12..16].copy_from_slice(&64u32.to_le_bytes());
        dds[16..20].copy_from_slice(&4096u32.to_le_bytes());
        assert!(png(&dds, "a.dds").is_none());
        assert!(png(&[0; 54], "x.png").is_none());
    }
}
