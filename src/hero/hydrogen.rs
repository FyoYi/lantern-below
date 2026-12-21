//! Hydrogen's exported sheet has a rectangular cut through the forearm.
//! Restore it in sprite space, before flipping, tinting and weapon drawing.
//! Collision continues to use the original sheet on both client and server.
use super::*;

const ANCHORS: [&[(usize, usize)]; 5] = [
    &[(26, 26), (26, 27), (26, 27), (26, 27), (26, 26), (26, 26)],
    &[
        (26, 26),
        (26, 25),
        (26, 25),
        (26, 27),
        (26, 26),
        (26, 25),
        (26, 25),
        (26, 27),
    ],
    &[(27, 27), (25, 26), (27, 28), (24, 26), (24, 25), (24, 27)],
    &[(26, 27), (26, 26), (25, 26)],
    &[(26, 26), (26, 27), (26, 26), (26, 26)],
];

// The dark seam follows the bent sleeve into a silver cuff and a curled hand.
const REST: [&[u8]; 5] = [b"sssk", b"llmskk", b"mmmlwhk", b"sssdctk", b"dddkkk"];
const STRIDE: [&[u8]; 5] = [b"ssk", b"lmskk", b"mmwhk", b"dsctk", b"ddkk"];
const RUN: [&[u8]; 5] = [b"ssk", b"llmwk", b"mmchk", b"sdtk", b"dk"];

fn compose() -> (Image, [[FrameMask; SHEET_COLS]; SHEET_ROWS]) {
    let mut image =
        Image::from_file_with_format(GEMINI_SMALL_BYTES, Some(ImageFormat::Png)).unwrap();
    let mut masks = decode_sheet_masks(GEMINI_SMALL_BYTES);
    for (row, frames) in ANCHORS.iter().enumerate() {
        for (col, &(x, y)) in frames.iter().enumerate() {
            let sleeve = match (row, col) {
                (2, _) | (3, 2) => RUN,
                (1, 0 | 1 | 4 | 5 | 7) | (3, 1) | (4, 0) => STRIDE,
                _ => REST,
            };
            for (dy, line) in sleeve.iter().enumerate() {
                for (dx, ink) in line.iter().enumerate() {
                    let rgb = match ink {
                        b'k' => [20, 16, 32],
                        b'd' => [35, 32, 63],
                        b's' => [47, 49, 86],
                        b'm' => [61, 65, 112],
                        b'l' => [85, 94, 150],
                        b'w' => [236, 243, 253],
                        b'c' => [150, 154, 201],
                        b'h' => [255, 228, 208],
                        b't' => [225, 172, 159],
                        _ => unreachable!(),
                    };
                    let sx = col * FRAME_DIM + x + dx;
                    let sy = row * FRAME_DIM + y + dy;
                    let offset = (sy * image.width as usize + sx) * 4;
                    image.bytes[offset..offset + 3].copy_from_slice(&rgb);
                    image.bytes[offset + 3] = 255;
                    masks[row][col].rows[y + dy] |= 1 << (x + dx);
                }
            }
        }
    }
    (image, masks)
}

pub(super) fn load() -> HeroSpriteSet {
    let (image, masks) = compose();
    HeroSpriteSet::with_outline(Texture2D::from_image(&image), &masks)
}

#[test]
fn artwork_matches_visible_outline_and_preserves_collision_source() {
    let (image, masks) = compose();
    let raw = decode_sheet_masks(GEMINI_SMALL_BYTES);
    let mut count = 0;
    for (r, frames) in ANCHORS.iter().enumerate() {
        for (c, &(x, y)) in frames.iter().enumerate() {
            count += 1;
            for dy in 1..4 {
                assert_eq!((masks[r][c].rows[y + dy] >> x) & 15, 15);
            }
            for py in 0..FRAME_DIM {
                let changed = masks[r][c].rows[py] ^ raw[r][c].rows[py];
                assert_eq!(changed & raw[r][c].rows[py], 0);
                assert_eq!(changed & !(127 << x), 0);
                if !(y..=y + 4).contains(&py) {
                    assert_eq!(changed, 0);
                }
                for px in 0..FRAME_DIM {
                    let i = ((r * FRAME_DIM + py) * image.width as usize + c * FRAME_DIM + px) * 4;
                    assert_eq!(
                        image.bytes[i + 3] >= 16,
                        masks[r][c].rows[py] & (1 << px) != 0
                    );
                }
            }
        }
    }
    assert_eq!(count, 27);
    assert_eq!(
        skin_hit_masks(HeroSkin::GeminiSmall)[0][0].rows[28] & (1 << 28),
        0
    );
}
