use super::math::Color;

pub fn tonemap_reinhard(color: Color, exposure: f32) -> Color {
    let exposed = color * exposure;
    Color::rgb(
        exposed.r() / (exposed.r() + 1.0),
        exposed.g() / (exposed.g() + 1.0),
        exposed.b() / (exposed.b() + 1.0),
    )
}
