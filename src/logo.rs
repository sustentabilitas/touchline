use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use image::imageops::FilterType;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use tap::Pipe;

/// A 2D grid of terminal cells representing a club crest using Unicode half-blocks (`▀` / `▄`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogoCells {
    pub width: u32,
    pub rows: Vec<Vec<LogoCell>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogoCell {
    pub ch: char,
    pub fg: Option<(u8, u8, u8)>,
    pub bg: Option<(u8, u8, u8)>,
}

impl LogoCells {
    pub fn to_lines(&self) -> Vec<Line<'static>> {
        self.rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cell| {
                        let mut style = Style::default();
                        if let Some((r, g, b)) = cell.fg {
                            style = style.fg(Color::Rgb(r, g, b));
                        }
                        if let Some((r, g, b)) = cell.bg {
                            style = style.bg(Color::Rgb(r, g, b));
                        }
                        Span::styled(cell.ch.to_string(), style)
                    })
                    .collect::<Vec<_>>()
                    .pipe(Line::from)
            })
            .collect()
    }
}

/// Decodes a PNG club crest into `width` columns × `height_rows` terminal rows (2 vertical pixels per row).
pub fn decode_png_to_cells(bytes: &[u8], width: u32, height_rows: u32) -> Result<LogoCells> {
    let img = image::load_from_memory(bytes)
        .context("failed decoding club crest PNG")?
        .resize_exact(width, height_rows * 2, FilterType::Triangle)
        .to_rgba8();

    let visible = |px: &image::Rgba<u8>| (px[3] >= 64).then_some((px[0], px[1], px[2]));

    let rows = (0..height_rows)
        .map(|row_idx| {
            let top_y = row_idx * 2;
            let bot_y = top_y + 1;
            (0..width)
                .map(|x| match (visible(img.get_pixel(x, top_y)), visible(img.get_pixel(x, bot_y))) {
                    (Some(top), Some(bot)) => LogoCell {
                        ch: '▀',
                        fg: Some(top),
                        bg: Some(bot),
                    },
                    (Some(top), None) => LogoCell {
                        ch: '▀',
                        fg: Some(top),
                        bg: None,
                    },
                    (None, Some(bot)) => LogoCell {
                        ch: '▄',
                        fg: Some(bot),
                        bg: None,
                    },
                    (None, None) => LogoCell {
                        ch: ' ',
                        fg: None,
                        bg: None,
                    },
                })
                .collect()
        })
        .collect();

    Ok(LogoCells { width, rows })
}

pub async fn fetch_or_load_logo(
    client: &reqwest::Client,
    state_dir: &Path,
    team_id: &str,
    logo_url: &str,
) -> Option<LogoCells> {
    if team_id.is_empty() && logo_url.is_empty() {
        return None;
    }
    let cache_path = state_dir.join(format!("logo-{}.png", if team_id.is_empty() { "club" } else { team_id }));
    let bytes = if let Ok(cached) = fs::read(&cache_path) {
        cached
    } else if !logo_url.is_empty() {
        let resp = client.get(logo_url).send().await.ok()?.error_for_status().ok()?;
        let data = resp.bytes().await.ok()?.to_vec();
        let _ = fs::create_dir_all(state_dir);
        let _ = fs::write(&cache_path, &data);
        data
    } else {
        return None;
    };

    decode_png_to_cells(&bytes, 6, 3).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};
    use std::io::Cursor;

    #[test]
    fn decodes_png_into_half_block_cells() {
        let mut buf: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(4, 4);
        for y in 0..4 {
            for x in 0..4 {
                let px = if y < 2 {
                    Rgba([220, 20, 30, 255])
                } else {
                    Rgba([255, 255, 255, 255])
                };
                buf.put_pixel(x, y, px);
            }
        }
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(buf)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();

        let cells = decode_png_to_cells(&png, 6, 3).unwrap();
        assert_eq!(cells.width, 6);
        assert_eq!(cells.rows.len(), 3);
        assert_eq!(cells.to_lines().len(), 3);
        assert_eq!(cells.rows[0][0].ch, '▀');
    }
}
