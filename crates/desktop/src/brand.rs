use std::io::Cursor;
pub struct IconImage {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}
fn decode(png: &[u8]) -> Result<IconImage, Box<dyn std::error::Error>> {
    let mut decoder = png::Decoder::new(Cursor::new(png));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info()?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or("icon size")?];
    let info = reader.next_frame(&mut buf)?;
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => buf[..info.buffer_size()]
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        _ => return Err("unsupported icon color".into()),
    };
    Ok(IconImage {
        rgba,
        width: info.width,
        height: info.height,
    })
}
pub struct Brand {
    pub small: IconImage,
    pub large: IconImage,
}
impl Brand {
    /// Actual owner-delivered icon sizes: minimalist palace for small title/icon,
    /// full landscape porcelain seal at hero scale. Never shrink the hero as the
    /// small icon; the Windows EXE embeds the complete multi-size ICO.
    pub fn load() -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            small: decode(include_bytes!("../../../assets/brand/Men-Su-48.png"))?,
            large: decode(include_bytes!("../../../assets/brand/Men-Su-512.png"))?,
        })
    }
}
