use crate::core::renderer::RenderProfile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DofPreset {
    Off,
    Subtle,
    Strong,
}

impl DofPreset {
    pub fn name(self) -> &'static str {
        match self {
            DofPreset::Off => "Off",
            DofPreset::Subtle => "Subtle",
            DofPreset::Strong => "Strong",
        }
    }

    pub fn aperture_radius(self) -> f32 {
        match self {
            DofPreset::Off => 0.0,
            DofPreset::Subtle => 0.05,
            DofPreset::Strong => 0.2,
        }
    }

    pub fn next(self) -> Self {
        match self {
            DofPreset::Off => DofPreset::Subtle,
            DofPreset::Subtle => DofPreset::Strong,
            DofPreset::Strong => DofPreset::Off,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualityPreset {
    Draft,
    Preview,
    Quality,
}

impl QualityPreset {
    pub fn name(self) -> &'static str {
        match self {
            QualityPreset::Draft => "Draft",
            QualityPreset::Preview => "Preview",
            QualityPreset::Quality => "Quality",
        }
    }

    pub fn to_render_profile(self) -> RenderProfile {
        match self {
            QualityPreset::Draft => RenderProfile { max_bounces: 4 },
            QualityPreset::Preview => RenderProfile { max_bounces: 8 },
            QualityPreset::Quality => RenderProfile { max_bounces: 16 },
        }
    }

    pub fn next(self) -> Self {
        match self {
            QualityPreset::Draft => QualityPreset::Preview,
            QualityPreset::Preview => QualityPreset::Quality,
            QualityPreset::Quality => QualityPreset::Draft,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_cycles_and_values() {
        assert_eq!(DofPreset::Off.next().next().next(), DofPreset::Off);
        assert!(DofPreset::Off.aperture_radius() < DofPreset::Subtle.aperture_radius());
        assert!(DofPreset::Subtle.aperture_radius() < DofPreset::Strong.aperture_radius());

        assert_eq!(
            QualityPreset::Draft.next().next().next(),
            QualityPreset::Draft
        );
        assert_eq!(QualityPreset::Draft.to_render_profile().max_bounces, 4);
        assert_eq!(QualityPreset::Preview.to_render_profile().max_bounces, 8);
        assert_eq!(QualityPreset::Quality.to_render_profile().max_bounces, 16);
    }
}
