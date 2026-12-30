use super::math::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToneMapper {
    AcesFilmic,
    Reinhard,
}

impl ToneMapper {
    pub fn name(self) -> &'static str {
        match self {
            ToneMapper::AcesFilmic => "ACES Filmic",
            ToneMapper::Reinhard => "Reinhard",
        }
    }

    pub fn id(self) -> u32 {
        match self {
            ToneMapper::AcesFilmic => 0,
            ToneMapper::Reinhard => 1,
        }
    }

    pub fn next(self) -> Self {
        match self {
            ToneMapper::AcesFilmic => ToneMapper::Reinhard,
            ToneMapper::Reinhard => ToneMapper::AcesFilmic,
        }
    }
}

pub fn tonemap(color: Color, exposure: f32, mapper: ToneMapper) -> Color {
    match mapper {
        ToneMapper::AcesFilmic => tonemap_aces(color, exposure),
        ToneMapper::Reinhard => tonemap_reinhard(color, exposure),
    }
}

pub fn tonemap_reinhard(color: Color, exposure: f32) -> Color {
    let exposed = Color::rgb(
        (color.r() * exposure).max(0.0),
        (color.g() * exposure).max(0.0),
        (color.b() * exposure).max(0.0),
    );
    Color::rgb(
        exposed.r() / (exposed.r() + 1.0),
        exposed.g() / (exposed.g() + 1.0),
        exposed.b() / (exposed.b() + 1.0),
    )
}

/// Narkowicz (2015) ACES filmic fit with 0.6 exposure calibration.
pub fn tonemap_aces(color: Color, exposure: f32) -> Color {
    fn channel(x: f32) -> f32 {
        let x = x.max(0.0);
        let num = x * (2.51 * x + 0.03);
        let den = x * (2.43 * x + 0.59) + 0.14;
        (num / den).clamp(0.0, 1.0)
    }
    let scaled = color * (exposure * 0.6);
    Color::rgb(
        channel(scaled.r()),
        channel(scaled.g()),
        channel(scaled.b()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tonemappers_are_monotonic_and_bounded() {
        for mapper in [ToneMapper::AcesFilmic, ToneMapper::Reinhard] {
            assert_eq!(tonemap(Color::BLACK, 1.0, mapper), Color::BLACK);
            let neg = tonemap(Color::rgb(-2.0, -0.5, 0.0), 1.0, mapper);
            assert_eq!(neg, Color::BLACK);

            let low = tonemap(Color::rgb(0.2, 0.2, 0.2), 1.0, mapper).r();
            let mid = tonemap(Color::rgb(1.0, 1.0, 1.0), 1.0, mapper).r();
            let high = tonemap(Color::rgb(1e4, 1e4, 1e4), 1.0, mapper).r();
            assert!(low < mid && mid < high);
            assert!(high <= 1.0 && high.is_finite());
        }
        assert_eq!(ToneMapper::AcesFilmic.next(), ToneMapper::Reinhard);
        assert_eq!(ToneMapper::Reinhard.next(), ToneMapper::AcesFilmic);
    }
}
