//! Turns an RGB frame into the model input.
//!
//! The model was trained on 256×256 images normalized with the ImageNet mean
//! and standard deviation (albumentations `Normalize()` defaults), laid out
//! as NCHW (channels first).

use crate::MODEL_SIZE;

/// ImageNet channel means for values scaled to 0..1.
pub const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
/// ImageNet channel standard deviations for values scaled to 0..1.
pub const STD: [f32; 3] = [0.229, 0.224, 0.225];

/// Normalizes one 8-bit channel value.
pub fn normalize(value: u8, channel: usize) -> f32 {
    normalize_f32(f32::from(value), channel)
}

fn normalize_f32(value: f32, channel: usize) -> f32 {
    (value / 255.0 - MEAN[channel]) / STD[channel]
}

/// Resizes `rgb` (row-major, 3 bytes per pixel) bilinearly to
/// `MODEL_SIZE`×`MODEL_SIZE` and returns normalized NCHW values.
///
/// # Panics
/// If `rgb` is not `width * height * 3` bytes long or a side is zero.
pub fn to_model_input(rgb: &[u8], width: usize, height: usize) -> Vec<f32> {
    assert!(width > 0 && height > 0, "empty frame");
    assert_eq!(rgb.len(), width * height * 3, "frame size mismatch");
    let plane = MODEL_SIZE * MODEL_SIZE;
    let mut out = vec![0.0; 3 * plane];
    for y in 0..MODEL_SIZE {
        let (y0, y1, fy) = source_position(y, height);
        for x in 0..MODEL_SIZE {
            let (x0, x1, fx) = source_position(x, width);
            for channel in 0..3 {
                let at = |sx: usize, sy: usize| f32::from(rgb[(sy * width + sx) * 3 + channel]);
                let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
                let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
                let value = top * (1.0 - fy) + bottom * fy;
                out[channel * plane + y * MODEL_SIZE + x] = normalize_f32(value, channel);
            }
        }
    }
    out
}

/// Maps output index `i` to the two neighbouring source indices and the
/// weight of the second one (half-pixel centres, like OpenCV's `INTER_LINEAR`).
pub fn source_position(i: usize, source_len: usize) -> (usize, usize, f32) {
    let scale = source_len as f32 / MODEL_SIZE as f32;
    let position = ((i as f32 + 0.5) * scale - 0.5).max(0.0);
    // `position` stays below `source_len - 0.5`, so `first` is always in range.
    let first = position.floor() as usize;
    let second = (first + 1).min(source_len - 1);
    (first, second, position - first as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn normalize_uses_imagenet_statistics() {
        assert!(close(normalize(0, 0), -0.485 / 0.229));
        assert!(close(normalize(255, 1), (1.0 - 0.456) / 0.224));
        assert!(close(normalize(255, 2), (1.0 - 0.406) / 0.225));
        assert!(close(normalize(51, 0), (0.2 - 0.485) / 0.229));
    }

    #[test]
    fn output_is_three_planes_of_model_size() {
        let input = to_model_input(&[0; 3], 1, 1);
        assert_eq!(input.len(), 3 * MODEL_SIZE * MODEL_SIZE);
    }

    #[test]
    fn uniform_frame_gives_uniform_planes_in_channel_order() {
        let rgb: Vec<u8> = [10u8, 128, 250].repeat(4 * 6);
        let input = to_model_input(&rgb, 4, 6);
        let plane = MODEL_SIZE * MODEL_SIZE;
        for (channel, value) in [10u8, 128, 250].into_iter().enumerate() {
            let expected = normalize(value, channel);
            let values = &input[channel * plane..(channel + 1) * plane];
            assert!(
                values.iter().all(|v| close(*v, expected)),
                "channel {channel}"
            );
        }
    }

    #[test]
    fn same_size_frame_is_copied_pixel_by_pixel() {
        let mut rgb = vec![0u8; MODEL_SIZE * MODEL_SIZE * 3];
        // One bright red pixel at (x=5, y=7).
        rgb[(7 * MODEL_SIZE + 5) * 3] = 255;
        let input = to_model_input(&rgb, MODEL_SIZE, MODEL_SIZE);
        assert!(close(input[7 * MODEL_SIZE + 5], normalize(255, 0)));
        assert!(close(input[7 * MODEL_SIZE + 6], normalize(0, 0)));
        assert!(close(input[8 * MODEL_SIZE + 5], normalize(0, 0)));
        assert!(close(input[7 * MODEL_SIZE + 4], normalize(0, 0)));
        assert!(close(input[6 * MODEL_SIZE + 5], normalize(0, 0)));
    }

    #[test]
    fn horizontal_halves_keep_their_sides() {
        let (w, h) = (512, 64);
        let mut rgb = vec![0u8; w * h * 3];
        for y in 0..h {
            for x in w / 2..w {
                rgb[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&[255, 255, 255]);
            }
        }
        let input = to_model_input(&rgb, w, h);
        let row = 100 * MODEL_SIZE;
        assert!(close(input[row + 10], normalize(0, 0)));
        assert!(close(input[row + 250], normalize(255, 0)));
    }

    #[test]
    fn vertical_halves_keep_their_sides() {
        let (w, h) = (64, 512);
        let mut rgb = vec![0u8; w * h * 3];
        for byte in &mut rgb[(h / 2) * w * 3..] {
            *byte = 255;
        }
        let input = to_model_input(&rgb, w, h);
        assert!(close(input[10 * MODEL_SIZE + 3], normalize(0, 0)));
        assert!(close(input[250 * MODEL_SIZE + 3], normalize(255, 0)));
    }

    #[test]
    fn upscaling_interpolates_between_pixels() {
        // 2×1 frame: black, white. Output column 128 lies between them.
        let rgb = [0, 0, 0, 255, 255, 255];
        let input = to_model_input(&rgb, 2, 1);
        let (_, _, f) = source_position(MODEL_SIZE / 2, 2);
        assert!(close(input[MODEL_SIZE / 2], normalize_f32(255.0 * f, 0)));
        assert!(f > 0.0 && f < 1.0);
    }

    #[test]
    fn vertical_upscaling_interpolates_between_rows() {
        // 1×2 frame: black row, white row.
        let rgb = [0, 0, 0, 255, 255, 255];
        let input = to_model_input(&rgb, 1, 2);
        let (_, _, f) = source_position(MODEL_SIZE / 2, 2);
        assert!(close(
            input[MODEL_SIZE / 2 * MODEL_SIZE],
            normalize_f32(255.0 * f, 0)
        ));
    }

    #[test]
    fn source_position_scales_with_half_pixel_centres() {
        // Downscale by 2: output 0 sits between source 0 and 1.
        let (a, b, f) = source_position(0, 2 * MODEL_SIZE);
        assert_eq!((a, b), (0, 1));
        assert!(close(f, 0.5));
        let (a, b, f) = source_position(10, 2 * MODEL_SIZE);
        assert_eq!((a, b), (20, 21));
        assert!(close(f, 0.5));
    }

    #[test]
    fn source_position_clamps_at_both_borders() {
        // Upscale: the first output lies before source pixel 0.
        assert_eq!(source_position(0, 4), (0, 1, 0.0));
        let (a, b, _) = source_position(MODEL_SIZE - 1, 4);
        assert_eq!((a, b), (3, 3));
    }

    #[test]
    fn identity_scale_hits_pixels_exactly() {
        let (a, b, f) = source_position(42, MODEL_SIZE);
        assert_eq!((a, b), (42, 43));
        assert!(close(f, 0.0));
    }

    #[test]
    #[should_panic(expected = "frame size mismatch")]
    fn wrong_buffer_length_panics() {
        to_model_input(&[0; 5], 1, 2);
    }

    #[test]
    #[should_panic(expected = "empty frame")]
    fn zero_width_panics() {
        to_model_input(&[], 0, 1);
    }

    #[test]
    #[should_panic(expected = "empty frame")]
    fn zero_height_panics() {
        to_model_input(&[], 1, 0);
    }
}
