//! Picture reading for font checks and slider-gap measurement.
//!
//! [`slide_gap`] measures a piece against a background that is already in order.
//! [`gap_left`] first puts vertical strips back, using the character order of the
//! file name as the permutation, then measures the gap.
//! [`GlyphReader`] reads characters and, for a click-in-order captcha, returns
//! the click centers. The weights stay in `model_root`
//! (`glyph_match.py` and `model/best_v3.onnx`); this crate keeps that process warm.
//! [`GlyphReader::order`] uses a text prompt. [`GlyphReader::sequence`] uses the
//! prompt picture, left to right.
//! [`find_patch`] locates a sample picture inside a scene by pixels.
//! [`Siglip`] matches a caption or a sample picture by meaning.

mod embed;
mod find;
mod read;
mod slide;

pub use embed::Siglip;
pub use find::{find_patch, PatchHit};
pub use read::{Glyph, GlyphReader};
pub use slide::{gap_left, restore_png, slide_gap, Gap};
