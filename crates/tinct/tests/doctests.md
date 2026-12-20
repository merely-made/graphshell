```rust
use tinct::{Seeds, Srgb, derive_palette};
let seeds = Seeds {
    primary: Srgb::rgb(0x33, 0x66, 0xC8),
    secondary: Srgb::rgb(0x2E, 0x9D, 0xA6),
    tertiary: Srgb::rgb(0xE0, 0xA8, 0x46),
    neutral: Srgb::rgb(0x10, 0x14, 0x22),
    text_header: None,
    text_body: None,
    success: Srgb::rgb(0x4F, 0xB3, 0x6E),
    danger: Srgb::rgb(0xD5, 0x4E, 0x4E),
    dark: true,
};
let palette = derive_palette(&seeds);
assert!(tinct::contrast(palette.text, palette.surface) >= 4.5);
```
