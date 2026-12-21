fn coordinates_after(
    _result: (),
    corners: &mut Corners,
    look: &MinimapLook,
    batch: &mut HudBatch,
    atlas: &HudAtlas,
) {
    mod minimap_coordinate_render {
        use minimap::state::{COMPASS_NORTH, MARKERS, OUTLINE};
        /// A colored waypoint badge shared by the radar and the floating label.
        pub fn draw_badge(
            batch: &mut crate::hud::HudBatch,
            atlas: &crate::hud::HudAtlas,
            [x, y]: [f32; 2],
            label: &str,
            color: u32,
            size: f32,
        ) {
            use crate::hud::HudBatch;
            let opacity = color >> 24;
            if opacity == 0 {
                return;
            }
            let start = batch.vertices.len();
            // Draw at a fixed logical size, then scale the entire badge around its centre.
            let left = x - 6.0;
            let top = y - 6.0;
            let draw_size = 12.0;
            batch.fill(
                atlas,
                left,
                top,
                draw_size,
                draw_size,
                (opacity * 0xd0 / 255) << 24,
            );
            batch.fill(
                atlas,
                left + 1.0,
                top + 1.0,
                draw_size - 2.0,
                draw_size - 2.0,
                color,
            );

            let scale = (draw_size - 3.0) / 9.0;
            let width = HudBatch::text_width(atlas, label);
            let tx = left + (draw_size - width * scale) / 2.0;
            let ty = top + (draw_size - 8.0 * scale) / 2.0;
            batch.text(atlas, label, tx, ty, (opacity << 24) | 0xffffff, true);
            batch.scale_since(start, x, y, size / draw_size, size / draw_size);
        }

        pub fn draw_markers(
            batch: &mut crate::hud::HudBatch,
            atlas: &crate::hud::HudAtlas,
            x: f32,
            y: f32,
            size: f32,
        ) {
            MARKERS.with_borrow(|markers| {
                for m in markers {
                    let (px, py) = (x + size / 2.0 + m.x, y + size / 2.0 + m.y);
                    if let Some(face) = m.face {
                        let sprite = |[u0, v0, u1, v1]: [f32; 4]| crate::hud::Rect {
                            u0,
                            v0,
                            u1,
                            v1,
                            w: 8,
                            h: 8,
                        };
                        batch.rect_uv(px - 4.0, py - 4.0, 8.0, 8.0, sprite(face), m.color);
                        if let Some(hat) = m.hat {
                            batch.rect_uv(px - 4.5, py - 4.5, 9.0, 9.0, sprite(hat), m.color);
                        }
                    } else {
                        draw_badge(batch, atlas, [px, py], &m.label, m.color, m.size);
                    }
                }
            });
        }

        pub fn draw_compass(
            batch: &mut crate::hud::HudBatch,
            atlas: &crate::hud::HudAtlas,
            x: f32,
            y: f32,
            size: f32,
        ) {
            use crate::hud::HudBatch;
            let Some((nx, ny)) = COMPASS_NORTH.with(|direction| direction.get()) else {
                return;
            };
            let round = OUTLINE.with(|outline| outline.get().1);
            let radius = size / 2.0;
            let reach = radius - 6.0;
            let scale = 0.65;
            for (letter, dx, dy) in [
                ("N", nx, ny),
                ("E", -ny, nx),
                ("S", -nx, -ny),
                ("W", ny, -nx),
            ] {
                let rim = if round {
                    reach
                } else {
                    reach / dx.abs().max(dy.abs())
                };
                let width = HudBatch::text_width(atlas, letter) * scale;
                let tx = (x + radius + dx * rim - width / 2.0).round();
                let ty = (y + radius + dy * rim - 4.0 * scale).round();
                let start = batch.vertices.len();
                batch.text(atlas, letter, tx, ty, 0xf0ffffff, true);
                batch.scale_since(start, tx, ty, scale, scale);
            }
        }
    }
    let (x, y) = minimap::state::MAP_ORIGIN.get();
    minimap_coordinate_render::draw_markers(batch, atlas, x, y, look.size);
    // Draw inside the map's reserved square, so larger frames cannot clip at screen edges.
    minimap::state::OUTLINE.with(|style| {
        let (style, round) = style.get();
        if style == 0 {
            return;
        } // Preserve the original Black appearance exactly.
        // Keep four texture-pixel layers, each half a GUI pixel wide.
        const PIXEL: f32 = 0.5;
        let side = (look.size / PIXEL).round() as i32;
        let radius = side as f32 / 2.0;
        for py in 0..side {
            for px in 0..side {
                let dx = px as f32 + 0.5 - radius;
                let dy = py as f32 + 0.5 - radius;
                let edge = if round {
                    radius - dx.hypot(dy)
                } else {
                    (px.min(py).min(side - 1 - px).min(side - 1 - py)) as f32
                };
                if !(0.0..4.0).contains(&edge) {
                    continue;
                }
                let color = if style == 1 {
                    // From content outward: dark grey, two textured greys, pure black.
                    if edge < 1.0 {
                        rgba(0, 0, 0, 255)
                    } else if edge >= 3.0 {
                        rgba(72, 72, 72, 255)
                    } else {
                        let hash = |x: i32, y: i32| {
                            let n = (x as u32)
                                .wrapping_mul(374761393)
                                .wrapping_add((y as u32).wrapping_mul(668265263));
                            let n = (n ^ (n >> 13)).wrapping_mul(1274126177);
                            n ^ (n >> 16)
                        };
                        let fine = hash(px, py);
                        // Small mineral flecks over broader patches avoid uniform noise.
                        let grain = (fine % 9) as i32 - 4 + (hash(px / 3, py / 2) % 13) as i32 - 6;
                        let fleck = match fine & 31 {
                            0 => -9,
                            1 => 7,
                            _ => 0,
                        };
                        let corner_distance = if round {
                            (dx.abs() - dy.abs()).abs()
                        } else {
                            (px.min(side - 1 - px) as f32).hypot(py.min(side - 1 - py) as f32)
                        };
                        let highlight = (1.0 - corner_distance / 16.0).clamp(0.0, 1.0) * 12.0;
                        let bevel = if dx + dy < 0.0 { 3 } else { -3 };
                        let base = if edge < 2.0 { 186 } else { 134 };
                        let grey = (base + grain + fleck + bevel + highlight.round() as i32)
                            .clamp(0, 255) as u8;
                        rgba(grey, grey, grey, 255)
                    }
                } else if edge < 1.0 || edge >= 3.0 {
                    rgba(8, 8, 8, 255)
                } else {
                    // Keep Bamboo's existing beige frame.
                    let grain = ((px * 17 + py * 31 + (px / 3) * (py / 3) * 7) & 15) as i32 - 8;
                    let light = if dx + dy < 0.0 { 24 } else { -20 };
                    let c = [192, 171, 119].map(|v| (v + grain + light).clamp(0, 255) as u8);
                    rgba(c[0], c[1], c[2], 255)
                };
                batch.fill(
                    atlas,
                    x + px as f32 * PIXEL,
                    y + py as f32 * PIXEL,
                    PIXEL,
                    PIXEL,
                    color,
                );
            }
        }
    });
    minimap_coordinate_render::draw_compass(batch, atlas, x, y, look.size);
    minimap::state::COORDINATES.with(|c| {
        let text = c.borrow();
        let Some(text) = text.as_deref() else {
            return;
        };
        let width = HudBatch::text_width(atlas, text) * 0.5;
        let (x, y) = if look.corner.top() {
            corners.place(look.corner, look.size, 7.0)
        } else {
            (x, y + look.size + 2.0)
        };
        let tx = (x + (look.size - width) / 2.0).round();
        let ty = y + 2.0;
        let start = batch.vertices.len();
        batch.text(atlas, text, tx, ty, rgba(255, 255, 255, 255), true);
        batch.scale_since(start, tx, ty, 0.5, 0.5);
    });
}
