use super::math::Color;

pub struct AccumulationBuffer {
    pub width: u32,
    pub height: u32,
    data: Vec<Color>,
    pub sample_count: u32,
}

impl AccumulationBuffer {
    pub fn new(width: u32, height: u32) -> Self {
        let size = (width * height) as usize;
        AccumulationBuffer {
            width,
            height,
            data: vec![Color::BLACK; size],
            sample_count: 0,
        }
    }

    pub fn clear(&mut self) {
        for pixel in &mut self.data {
            *pixel = Color::BLACK;
        }
        self.sample_count = 0;
    }

    pub fn add_sample(&mut self, x: u32, y: u32, color: Color) {
        let idx = (y * self.width + x) as usize;
        self.data[idx] += color;
    }

    pub fn increment_sample_count(&mut self) {
        self.sample_count += 1;
    }

    pub fn get_averaged_color(&self, x: u32, y: u32) -> Color {
        if self.sample_count == 0 {
            return Color::BLACK;
        }
        let idx = (y * self.width + x) as usize;
        self.data[idx] / self.sample_count as f32
    }
}
