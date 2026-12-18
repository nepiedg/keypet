use eframe::egui::IconData;

pub const SIZE: u32 = 32;
const BACKGROUND: [u8; 3] = [31, 166, 164];
const BACKGROUND_HIGHLIGHT: [u8; 3] = [54, 191, 186];
const KEYCAP: [u8; 3] = [248, 251, 255];
const KEYCAP_SHADOW: [u8; 3] = [210, 227, 239];

pub fn rgba_icon() -> Vec<u8> {
    let mut pixels = vec![0; (SIZE * SIZE * 4) as usize];
    for y in 0..SIZE as i32 {
        for x in 0..SIZE as i32 {
            if !inside_rounded_rect(x, y, 0, 0, SIZE as i32, SIZE as i32, 7) {
                continue;
            }

            let color = if is_keycap(x, y) {
                if is_keycap(x, y - 1) {
                    KEYCAP
                } else {
                    KEYCAP_SHADOW
                }
            } else if y < 5 {
                BACKGROUND_HIGHLIGHT
            } else {
                BACKGROUND
            };

            let index = ((y as u32 * SIZE + x as u32) * 4) as usize;
            pixels[index] = color[0];
            pixels[index + 1] = color[1];
            pixels[index + 2] = color[2];
            pixels[index + 3] = 255;
        }
    }
    pixels
}

pub fn egui_icon() -> IconData {
    IconData {
        rgba: rgba_icon(),
        width: SIZE,
        height: SIZE,
    }
}

fn inside_rounded_rect(
    x: i32,
    y: i32,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    radius: i32,
) -> bool {
    if x < left || y < top || x >= right || y >= bottom {
        return false;
    }

    let inner_left = (left + radius) as f32;
    let inner_right = (right - radius) as f32;
    let inner_top = (top + radius) as f32;
    let inner_bottom = (bottom - radius) as f32;
    let center_x = (x as f32 + 0.5).clamp(inner_left, inner_right);
    let center_y = (y as f32 + 0.5).clamp(inner_top, inner_bottom);
    let dx = x as f32 + 0.5 - center_x;
    let dy = y as f32 + 0.5 - center_y;
    dx * dx + dy * dy <= radius as f32 * radius as f32
}

fn is_keycap(x: i32, y: i32) -> bool {
    let top_keys = (6..=10).contains(&x) || (13..=17).contains(&x) || (20..=24).contains(&x);
    let middle_keys = (5..=10).contains(&x) || (12..=17).contains(&x) || (19..=24).contains(&x);
    (top_keys && (7..=11).contains(&y))
        || (middle_keys && (14..=18).contains(&y))
        || ((8..=23).contains(&x) && (21..=25).contains(&y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_has_correct_size_and_visible_pixels() {
        let rgba = rgba_icon();
        assert_eq!(rgba.len(), (SIZE * SIZE * 4) as usize);
        assert_eq!(&rgba[0..4], &[0, 0, 0, 0]);
        assert!((0..rgba.len())
            .step_by(4)
            .any(|index| rgba[index + 3] == 255));
    }
}
