use super::math::Color;

/// Reinhard tonemapping with exposure control.
/// Maps HDR linear color to [0, 1] range suitable for display.
pub fn tonemap_reinhard(color: Color, exposure: f32) -> Color {
    let exposed = color * exposure;
    Color::rgb(
        exposed.r() / (exposed.r() + 1.0),
        exposed.g() / (exposed.g() + 1.0),
        exposed.b() / (exposed.b() + 1.0),
    )
}
