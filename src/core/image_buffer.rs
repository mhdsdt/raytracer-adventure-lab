pub struct ImageBuffer {
    pub width: u32,
    pub pixels: Vec<u32>,
}

impl ImageBuffer {
    pub fn new(width: u32, height: u32) -> Self {
        ImageBuffer {
            width,
            pixels: vec![0; (width * height) as usize],
        }
    }
}
