//! Model output → binary document mask.

/// Which pixels belong to the document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mask {
    pub width: usize,
    pub height: usize,
    /// Row-major, `true` = document.
    pub pixels: Vec<bool>,
}

/// Smallest axis-aligned rectangle around all document pixels, inclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundingBox {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
}

impl Mask {
    /// A pixel is document when its logit is positive, i.e. its probability
    /// is above 0.5.
    ///
    /// # Panics
    /// If `logits` is not `width * height` long.
    pub fn from_logits(logits: &[f32], width: usize, height: usize) -> Self {
        assert_eq!(logits.len(), width * height, "logit count mismatch");
        Self {
            width,
            height,
            pixels: logits.iter().map(|logit| *logit > 0.0).collect(),
        }
    }

    /// Share of document pixels, 0.0 to 1.0.
    pub fn coverage(&self) -> f32 {
        if self.pixels.is_empty() {
            return 0.0;
        }
        let document = self.pixels.iter().filter(|p| **p).count();
        document as f32 / self.pixels.len() as f32
    }

    /// Bounding box of the document pixels, `None` if there are none.
    pub fn bounding_box(&self) -> Option<BoundingBox> {
        let mut found: Option<BoundingBox> = None;
        for (index, _) in self.pixels.iter().enumerate().filter(|(_, p)| **p) {
            let (x, y) = (index % self.width, index / self.width);
            found = Some(match found {
                None => BoundingBox {
                    left: x,
                    top: y,
                    right: x,
                    bottom: y,
                },
                Some(b) => BoundingBox {
                    left: b.left.min(x),
                    top: b.top.min(y),
                    right: b.right.max(x),
                    bottom: b.bottom.max(y),
                },
            });
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positive_logits_are_document() {
        let mask = Mask::from_logits(&[-1.0, 0.0, 0.1, 5.0], 2, 2);
        assert_eq!(mask.pixels, vec![false, false, true, true]);
        assert_eq!((mask.width, mask.height), (2, 2));
    }

    #[test]
    fn coverage_is_the_share_of_document_pixels() {
        let mask = Mask::from_logits(&[1.0, -1.0, -1.0, -1.0], 2, 2);
        assert_eq!(mask.coverage(), 0.25);
        assert_eq!(Mask::from_logits(&[1.0; 4], 2, 2).coverage(), 1.0);
    }

    #[test]
    fn empty_mask_has_no_coverage() {
        assert_eq!(Mask::from_logits(&[], 0, 0).coverage(), 0.0);
    }

    #[test]
    fn bounding_box_spans_all_document_pixels() {
        #[rustfmt::skip]
        let logits = [
            -1.0, -1.0, -1.0, -1.0,
            -1.0,  1.0, -1.0, -1.0,
            -1.0, -1.0, -1.0,  1.0,
            -1.0, -1.0, -1.0, -1.0,
        ];
        let mask = Mask::from_logits(&logits, 4, 4);
        assert_eq!(
            mask.bounding_box(),
            Some(BoundingBox {
                left: 1,
                top: 1,
                right: 3,
                bottom: 2
            })
        );
    }

    #[test]
    fn bounding_box_grows_in_every_direction() {
        #[rustfmt::skip]
        let logits = [
            -1.0, -1.0,  1.0,
             1.0, -1.0, -1.0,
            -1.0,  1.0, -1.0,
        ];
        let mask = Mask::from_logits(&logits, 3, 3);
        assert_eq!(
            mask.bounding_box(),
            Some(BoundingBox {
                left: 0,
                top: 0,
                right: 2,
                bottom: 2
            })
        );
    }

    #[test]
    fn no_document_no_bounding_box() {
        assert_eq!(Mask::from_logits(&[-1.0; 4], 2, 2).bounding_box(), None);
    }

    #[test]
    #[should_panic(expected = "logit count mismatch")]
    fn wrong_logit_count_panics() {
        Mask::from_logits(&[1.0], 2, 2);
    }
}
