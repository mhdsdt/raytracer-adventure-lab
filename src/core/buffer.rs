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
        self.data.fill(Color::BLACK);
        self.sample_count = 0;
    }

    pub fn data_mut(&mut self) -> &mut [Color] {
        &mut self.data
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

pub struct ImageBuffer {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}

impl ImageBuffer {
    pub fn new(width: u32, height: u32) -> Self {
        ImageBuffer {
            width,
            height,
            pixels: vec![0; (width * height) as usize],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accumulation_averages_and_clears() {
        let mut acc = AccumulationBuffer::new(4, 2);
        assert_eq!(acc.get_averaged_color(1, 1), Color::BLACK);

        acc.data_mut()[5] += Color::rgb(2.0, 4.0, 6.0);
        acc.increment_sample_count();
        acc.data_mut()[5] += Color::rgb(4.0, 2.0, 0.0);
        acc.increment_sample_count();

        assert_eq!(acc.get_averaged_color(1, 1), Color::rgb(3.0, 3.0, 3.0));

        acc.clear();
        assert_eq!(acc.sample_count, 0);
        assert_eq!(acc.get_averaged_color(1, 1), Color::BLACK);
    }

    #[test]
    fn image_buffer_preserves_dimensions() {
        let img = ImageBuffer::new(16, 9);
        assert_eq!(img.width, 16);
        assert_eq!(img.height, 9);
        assert_eq!(img.pixels.len(), 144);
    }
}
