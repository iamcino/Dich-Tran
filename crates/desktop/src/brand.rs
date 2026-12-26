use std::io::Cursor;

pub struct Brand {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}
impl Brand {
    /// Pick the largest PNG image inside the owner-provided multi-resolution ICO.
    pub fn load() -> Result<Self, Box<dyn std::error::Error>> {
        let ico = include_bytes!("../../../assets/brand/Dich-Tran-Men-Su.ico");
        let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
        let png = (0..count)
            .filter_map(|i| {
                let e = ico.get(6 + i * 16..6 + (i + 1) * 16)?;
                let size = u32::from_le_bytes(e[8..12].try_into().ok()?) as usize;
                let start = u32::from_le_bytes(e[12..16].try_into().ok()?) as usize;
                let bytes = ico.get(start..start.checked_add(size)?)?;
                bytes
                    .starts_with(b"\x89PNG\r\n\x1a\n")
                    .then_some((if e[0] == 0 { 256 } else { u16::from(e[0]) }, bytes))
            })
            .max_by_key(|(size, _)| *size)
            .ok_or("no PNG icon")?
            .1;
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
        Ok(Self {
            rgba,
            width: info.width,
            height: info.height,
        })
    }
}
