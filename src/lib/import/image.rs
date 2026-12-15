// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! `--scale` downscaling of an imported image.

use crate::raster::Image;

/// Treats `image` as an `n`x enlargement and returns the original: every
/// aligned `n`x`n` block must be uniform and becomes one pixel.
pub fn downscale(image: &Image, n: u32) -> Result<Image, String> {
    if n == 1 {
        return Ok(image.clone());
    }
    for (name, size) in [("width", image.width()), ("height", image.height())] {
        if size % n != 0 {
            return Err(format!(
                "{name} {size} is not a multiple of --scale {n} (image is {}x{})",
                image.width(),
                image.height()
            ));
        }
    }
    let at = |x: u32, y: u32| image.pixels()[y as usize * image.width() as usize + x as usize];
    let (w, h) = (image.width() / n, image.height() / n);
    for by in 0..h {
        for bx in 0..w {
            let (x0, y0) = (bx * n, by * n);
            let first = at(x0, y0);
            for y in y0..y0 + n {
                for x in x0..x0 + n {
                    if at(x, y) != first {
                        return Err(format!(
                            "the {n}x{n} block at ({x0}, {y0}) is not a single color \
                             (pixel ({x}, {y}) differs)"
                        ));
                    }
                }
            }
        }
    }
    Ok(Image::from_fn(w, h, |x, y| at(x * n, y * n)))
}
