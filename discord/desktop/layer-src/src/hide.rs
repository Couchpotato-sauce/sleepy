//! The native half of the old `tools.sleepy.hide` wasm theme.
//!
//! Phoenix draws its Nitro, Shop and Quests rows itself; there is no UI-op
//! stream. This layer zeroes the alpha of the three promo icons, their label
//! glyphs and their hover quads in the same primitive uploads Erebus used to
//! hand to wasmtime. The bounds are the 1x sidebar layout, and the scale is
//! learned from the 20 px Friends icon so other UI scales work too.

use std::sync::atomic::{AtomicU32, Ordering};

use erebus_theme::primitives::{Bounds, MonochromeSprite, PolychromeSprite, Quad, SubpixelSprite};

use crate::primitives::PrimitiveKind;

const ICON_SIZE: f32 = 20.0;
const ICON_X: f32 = 89.0;
const FRIENDS_Y: f32 = 100.0;
const ROWS_Y: [f32; 3] = [140.0, 180.0, 220.0];
const ROW_QUAD_X: f32 = 81.0;
const ROW_QUAD_W: f32 = 286.0;
const ROW_QUAD_H: f32 = 38.0;

/// The learned UI scale, as `f32` bits; zero means "not seen yet".
static SCALE: AtomicU32 = AtomicU32::new(0);

fn scale() -> f32 {
    let bits = SCALE.load(Ordering::Relaxed);
    if bits == 0 { 1.0 } else { f32::from_bits(bits) }
}

fn set_scale(value: f32) {
    SCALE.store(value.to_bits(), Ordering::Relaxed);
}

fn near(value: f32, expected: f32, slack: f32) -> bool {
    (value - expected).abs() <= slack
}

fn is_promo_icon(bounds: &Bounds, mask: &Bounds) -> bool {
    let width = bounds.size.width;
    let height = bounds.size.height;
    if width < 16.0 || width > 28.0 || (width - height).abs() > 1.0 {
        return false;
    }
    let scale = width / ICON_SIZE;
    // The DM sidebar starts below the Friends header; the guild channel list
    // starts at the guild banner. Without this gate the same x/y coordinates
    // also match channel icons and corrupt the server view.
    if mask.origin.y / scale < 100.0 {
        return false;
    }
    let x = bounds.origin.x / scale;
    let y = bounds.origin.y / scale;
    if !near(x, ICON_X, 3.0) {
        return false;
    }
    if near(y, FRIENDS_Y, 4.0) {
        set_scale(scale);
        return false;
    }
    let promo = ROWS_Y.iter().any(|row| near(y, *row, 12.0));
    if promo {
        set_scale(scale);
    }
    promo
}

fn is_row_quad(bounds: &Bounds, mask: &Bounds) -> bool {
    let scale = scale();
    if mask.origin.y / scale < 100.0 {
        return false;
    }
    let x = bounds.origin.x / scale;
    let y = bounds.origin.y / scale;
    let w = bounds.size.width / scale;
    let h = bounds.size.height / scale;
    near(x, ROW_QUAD_X, 2.0)
        && near(w, ROW_QUAD_W, 4.0)
        && near(h, ROW_QUAD_H, 4.0)
        && ROWS_Y.iter().any(|row| near(y, row - 9.0, 12.0))
}

fn is_row_label(bounds: &Bounds, mask: &Bounds) -> bool {
    let scale = scale();
    if mask.origin.y / scale < 100.0 {
        return false;
    }
    let x = bounds.origin.x / scale;
    let y = bounds.origin.y / scale;
    (112.0..=200.0).contains(&x) && ROWS_Y.iter().any(|row| y >= row - 4.0 && y <= row + 16.0)
}

/// Applies the hide to one primitive array. Returns whether any byte changed.
pub fn apply(kind: PrimitiveKind, bytes: &mut [u8]) -> bool {
    match kind {
        PrimitiveKind::MonochromeSprite => {
            let items = unsafe {
                std::slice::from_raw_parts_mut(
                    bytes.as_mut_ptr().cast::<MonochromeSprite>(),
                    bytes.len() / std::mem::size_of::<MonochromeSprite>(),
                )
            };
            let mut changed = false;
            for sprite in items {
                if is_promo_icon(&sprite.bounds, &sprite.content_mask.bounds)
                    && sprite.color.a != 0.0
                {
                    sprite.color.a = 0.0;
                    changed = true;
                }
            }
            changed
        }
        PrimitiveKind::SubpixelSprite => {
            let items = unsafe {
                std::slice::from_raw_parts_mut(
                    bytes.as_mut_ptr().cast::<SubpixelSprite>(),
                    bytes.len() / std::mem::size_of::<SubpixelSprite>(),
                )
            };
            let mut changed = false;
            for sprite in items {
                if is_row_label(&sprite.bounds, &sprite.content_mask.bounds)
                    && sprite.color.a != 0.0
                {
                    sprite.color.a = 0.0;
                    changed = true;
                }
            }
            changed
        }
        PrimitiveKind::Quad => {
            let items = unsafe {
                std::slice::from_raw_parts_mut(
                    bytes.as_mut_ptr().cast::<Quad>(),
                    bytes.len() / std::mem::size_of::<Quad>(),
                )
            };
            let mut changed = false;
            for quad in items {
                if is_row_quad(&quad.bounds, &quad.content_mask.bounds)
                    && (quad.background.solid.a != 0.0 || quad.border_color.a != 0.0)
                {
                    quad.background.solid.a = 0.0;
                    quad.border_color.a = 0.0;
                    changed = true;
                }
            }
            changed
        }
        PrimitiveKind::PolychromeSprite => {
            let _ = std::mem::size_of::<PolychromeSprite>();
            false
        }
        _ => false,
    }
}
