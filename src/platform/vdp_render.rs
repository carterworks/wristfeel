//! Draws the picture, one line at a time: two scrolling planes, the window that covers plane A, and the sprites.

const FRAME_WIDTH: usize = 320;
const FRAME_HEIGHT: usize = 240;
pub const VISIBLE_LINES: usize = 224;

const TILE_BYTES: i32 = 32;
pub const COLOUR_INDEX: u8 = 0x3F;
/// In shadow mode a sprite pixel of this colour brightens what is behind it, and one of the next colour darkens it.
const HIGHLIGHT_SPRITE: u8 = 0x3E;
/// The window's edge and the vertical scroll can only change every so many pixels.
const SPAN: usize = 16;
const CELLS: [i32; 4] = [32, 64, 32, 128];

#[derive(Clone, Copy, PartialEq)]
enum Shade {
    Normal,
    Shadow,
    Highlight,
}

/// What a pixel was drawn with, so that a colour change in the middle of a line can draw it again.
#[derive(Clone, Copy)]
struct Drawn {
    colour: u8,
    is_backdrop: bool,
    shade: Shade,
}

/// The part of the chip that drawing needs.
pub struct Picture {
    pub vram: [u8; 0x1_0000],
    pub cram: [u16; 64],
    pub vsram: [u16; 40],
    pub registers: [u8; 24],
    frame: [[u32; FRAME_WIDTH]; FRAME_HEIGHT],
    drawn_line: Option<i32>,
    drawn_width: i32,
    drawn: [Drawn; FRAME_WIDTH],
}

/// A colour index is the palette times 16, plus the colour. Colour 0 of any palette is transparent.
#[derive(Clone, Copy)]
struct Pixel {
    colour: u8,
    priority: bool,
}

impl Pixel {
    const CLEAR: Self = Self {
        colour: 0,
        priority: false,
    };

    fn new(attributes: u16, tile_row: u32, x: i32) -> Self {
        Self {
            colour: (attributes >> 13 & 3) as u8 * 16 + (tile_row >> (28 - 4 * x) & 15) as u8,
            priority: attributes & 0x8000 != 0,
        }
    }

    const fn is_opaque(self) -> bool {
        self.colour & 15 != 0
    }

    /// Which of two layers shows, when `self` is the one in front.
    const fn over(self, behind: Self) -> Self {
        let is_hidden = !self.is_opaque() || behind.priority && !self.priority;
        if is_hidden && behind.is_opaque() {
            behind
        } else {
            self
        }
    }
}

struct Plane {
    base: u32,
    columns: i32,
    rows: i32,
}

struct Sprite {
    x: i32,
    y: i32,
    width: i32,
    visible_width: i32,
    height: i32,
    attributes: u16,
}

type SpriteLine = [Pixel; FRAME_WIDTH];

impl Picture {
    pub const RESET: Self = Self {
        vram: [0; 0x1_0000],
        cram: [0; 64],
        vsram: [0; 40],
        registers: [0; 24],
        frame: [[0; FRAME_WIDTH]; FRAME_HEIGHT],
        drawn_line: None,
        drawn_width: 0,
        drawn: [Drawn {
            colour: 0,
            is_backdrop: false,
            shade: Shade::Normal,
        }; FRAME_WIDTH],
    };

    fn vram_byte(&self, address: u32) -> u8 {
        self.vram[(address & 0xFFFF) as usize]
    }

    fn vram_word(&self, address: u32) -> u16 {
        u16::from_be_bytes([self.vram_byte(address), self.vram_byte(address + 1)])
    }

    pub fn register_bit(&self, register: usize, mask: u8) -> bool {
        self.registers[register] & mask != 0
    }

    pub fn is_wide(&self) -> bool {
        self.register_bit(12, 0x01)
    }

    pub fn width(&self) -> i32 {
        if self.is_wide() { 320 } else { 256 }
    }

    pub fn pixels(&self) -> &[[u32; FRAME_WIDTH]] {
        &self.frame
    }

    /// Blacks out what an earlier, wider picture left behind.
    pub fn blank_margins(&mut self) {
        let width = self.width() as usize;
        let (shown, hidden) = self.frame.split_at_mut(VISIBLE_LINES);
        shown.iter_mut().for_each(|line| line[width..].fill(0));
        hidden.as_flattened_mut().fill(0);
    }

    fn rgb(&self, colour: u8, shade: Shade) -> u32 {
        let entry = u32::from(self.cram[usize::from(colour & COLOUR_INDEX)]);
        let level = |shift: u32| {
            let level = entry >> shift & 7;
            match shade {
                Shade::Shadow => level * 17,
                Shade::Normal => level * 34,
                Shade::Highlight => (level + 7) * 17,
            }
        };
        level(1) << 16 | level(5) << 8 | level(9)
    }

    /// The eight pixels of one row of a tile, four bits each, the leftmost in the highest bits.
    fn tile_row(&self, tile: i32, y: i32) -> u32 {
        let address = (tile * TILE_BYTES + y * 4).cast_unsigned();
        u32::from(self.vram_word(address)) << 16 | u32::from(self.vram_word(address + 2))
    }

    /// Draws a stretch of a plane that starts at `x`, `y` of the plane.
    fn draw_plane(&self, plane: &Plane, mut x: i32, y: i32, mut pixels: &mut [Pixel]) {
        let row = y >> 3 & (plane.rows - 1);
        while !pixels.is_empty() {
            let column = x >> 3 & (plane.columns - 1);
            let cell = (row * plane.columns + column).cast_unsigned();
            let attributes = self.vram_word(plane.base + 2 * cell);
            let flip_x = if attributes & 0x0800 == 0 { 0 } else { 7 };
            let flip_y = if attributes & 0x1000 == 0 { 0 } else { 7 };
            let colours = self.tile_row(i32::from(attributes & 0x7FF), y & 7 ^ flip_y);
            let start = x & 7;
            let count = pixels.len().min((8 - start) as usize);
            let (cell_pixels, rest) = pixels.split_at_mut(count);
            for (pixel, x) in cell_pixels.iter_mut().zip(start..) {
                *pixel = Pixel::new(attributes, colours, x ^ flip_x);
            }
            x += 8 - start;
            pixels = rest;
        }
    }

    fn sprite(&self, entry: u32) -> Sprite {
        let size = i32::from(self.vram_byte(entry + 2));
        let width = ((size >> 2 & 3) + 1) * 8;
        Sprite {
            x: i32::from(self.vram_word(entry + 6) & 0x1FF) - 128,
            y: i32::from(self.vram_word(entry) & 0x3FF) - 128,
            width,
            visible_width: width,
            height: ((size & 3) + 1) * 8,
            attributes: self.vram_word(entry + 4),
        }
    }

    /// Where sprites overlap, the one that comes first in the list is on top.
    fn draw_sprite(&self, sprite: &Sprite, line: i32, pixels: &mut SpriteLine) {
        let flip_x = sprite.attributes & 0x0800 != 0;
        let flip_y = sprite.attributes & 0x1000 != 0;
        let down = line - sprite.y;
        let y = if flip_y {
            sprite.height - 1 - down
        } else {
            down
        };
        for across in 0..sprite.visible_width {
            let place = usize::try_from(sprite.x + across).ok();
            let Some(pixel) = place.and_then(|place| pixels.get_mut(place)) else {
                continue;
            };
            if pixel.is_opaque() {
                continue;
            }
            let x = if flip_x {
                sprite.width - 1 - across
            } else {
                across
            };
            let tile =
                i32::from(sprite.attributes & 0x7FF) + (x >> 3) * (sprite.height >> 3) + (y >> 3);
            *pixel = Pixel::new(sprite.attributes, self.tile_row(tile, y & 7), x & 7);
        }
    }

    fn sprite_line(&self, line: i32) -> SpriteLine {
        let (listed, line_limit, base_mask) = if self.is_wide() {
            (80, 20, 0x7E)
        } else {
            (64, 16, 0x7F)
        };
        let base = u32::from(self.registers[5] & base_mask) << 9;
        let mut pixels = [Pixel::CLEAR; FRAME_WIDTH];
        let mut room = self.width();
        let mut found = 0;
        let mut index = 0;
        for _ in 0..listed {
            let entry = base + 8 * index;
            let mut sprite = self.sprite(entry);
            if (sprite.y..sprite.y + sprite.height).contains(&line) {
                let hides_the_rest = sprite.x == -128;
                // It does so only once another sprite has been seen on the line.
                if hides_the_rest && found > 0 {
                    break;
                }
                if !hides_the_rest {
                    if found == line_limit || room == 0 {
                        break;
                    }
                    sprite.visible_width = sprite.width.min(room);
                    room -= sprite.visible_width;
                    found += 1;
                    self.draw_sprite(&sprite, line, &mut pixels);
                }
            }
            index = u32::from(self.vram_byte(entry + 3) & 0x7F);
            if index == 0 || index >= listed {
                break;
            }
        }
        pixels
    }

    fn is_in_window(&self, x: i32, line: i32) -> bool {
        let row = i32::from(self.registers[18] & 0x1F) * 8;
        let column = i32::from(self.registers[17] & 0x1F) * 16;
        (line >= row) == self.register_bit(18, 0x80) || (x >= column) == self.register_bit(17, 0x80)
    }

    fn horizontal_scroll(&self, line: i32) -> (i32, i32) {
        let entry = match self.registers[11] & 3 {
            0 => 0,
            1 => line & 7,
            2 => line & !7,
            _ => line,
        };
        let address = (u32::from(self.registers[13] & 0x3F) << 10) + 4 * entry.cast_unsigned();
        let scroll = |address| i32::from(self.vram_word(address) & 0x3FF);
        (scroll(address), scroll(address + 2))
    }

    fn vertical_scroll(&self, x: i32) -> (i32, i32) {
        let column = if self.register_bit(11, 0x04) {
            (x >> 4) * 2
        } else {
            0
        };
        let scroll = |column: i32| i32::from(self.vsram[column as usize] & 0x3FF);
        (scroll(column), scroll(column + 1))
    }

    fn mix(&self, sprite: Pixel, a: Pixel, b: Pixel) -> Drawn {
        let shadow_mode = self.register_bit(12, 0x08);
        let changes_shade = shadow_mode && sprite.colour >= HIGHLIGHT_SPRITE;
        let top = if changes_shade { a } else { sprite.over(a) }.over(b);
        let is_lit = a.priority || b.priority;
        let shade = if !shadow_mode {
            Shade::Normal
        } else if changes_shade {
            match (sprite.colour == HIGHLIGHT_SPRITE, is_lit) {
                (true, true) => Shade::Highlight,
                (true, false) => Shade::Normal,
                (false, _) => Shade::Shadow,
            }
        } else if is_lit || sprite.is_opaque() && (sprite.priority || sprite.colour & 15 == 14) {
            Shade::Normal
        } else {
            Shade::Shadow
        };
        Drawn {
            colour: if top.is_opaque() {
                top.colour
            } else {
                self.registers[7] & COLOUR_INDEX
            },
            is_backdrop: !top.is_opaque(),
            shade,
        }
    }

    fn draw_layers(&mut self, line: i32) {
        let columns = CELLS[usize::from(self.registers[16] & 3)];
        let rows = CELLS[usize::from(self.registers[16] >> 4 & 3)];
        let plane = |base| Plane {
            base,
            columns,
            rows,
        };
        let plane_a = plane(u32::from(self.registers[2] & 0x38) << 10);
        let plane_b = plane(u32::from(self.registers[4] & 0x07) << 13);
        let (window_mask, window_columns) = if self.is_wide() {
            (0x3C, 64)
        } else {
            (0x3E, 32)
        };
        let window = Plane {
            base: u32::from(self.registers[3] & window_mask) << 10,
            columns: window_columns,
            rows: 32,
        };
        let (left_a, left_b) = self.horizontal_scroll(line);
        let sprites = self.sprite_line(line);
        let first = if self.register_bit(0, 0x20) { 8 } else { 0 };

        for x in (0..self.width()).step_by(SPAN) {
            let (down_a, down_b) = self.vertical_scroll(x);
            let mut a = [Pixel::CLEAR; SPAN];
            let mut b = a;
            if self.is_in_window(x, line) {
                self.draw_plane(&window, x, line, &mut a);
            } else {
                self.draw_plane(&plane_a, x - left_a, line + down_a, &mut a);
            }
            self.draw_plane(&plane_b, x - left_b, line + down_b, &mut b);
            for (place, (a, b)) in (x as usize..).zip(a.into_iter().zip(b)) {
                if place >= first {
                    self.drawn[place] = self.mix(sprites[place], a, b);
                }
            }
        }
    }

    pub fn draw_line(&mut self, line: i32) {
        self.drawn_line = Some(line);
        self.drawn_width = self.width();
        self.drawn.fill(Drawn {
            colour: self.registers[7] & COLOUR_INDEX,
            is_backdrop: true,
            shade: Shade::Normal,
        });
        if self.register_bit(1, 0x40) {
            self.draw_layers(line);
        }
        self.frame[line as usize].fill(0);
        self.colour_line(line);
    }

    /// Applies the present colours to a line, if no other was drawn since.
    pub fn recolour_if_last_drawn(&mut self, line: i32) {
        if self.drawn_line == Some(line) {
            self.colour_line(line);
        }
    }

    fn colour_line(&mut self, line: i32) {
        let backdrop = self.registers[7] & COLOUR_INDEX;
        for x in 0..self.drawn_width as usize {
            let drawn = self.drawn[x];
            let colour = if drawn.is_backdrop {
                backdrop
            } else {
                drawn.colour
            };
            self.frame[line as usize][x] = self.rgb(colour, drawn.shade);
        }
    }
}
