/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use super::TextInput;

#[test]
fn byte_positions_snap_to_complete_graphemes() {
    let mut input = TextInput::new("🇺🇸e\u{301}👩‍🚀");
    assert_eq!(input.caret(), 3);
    for byte in 0..8 {
        assert_eq!(input.grapheme_of_byte(byte), 0);
        input.set_caret_byte(byte, false);
        assert_eq!(input.caret(), 0, "byte {byte} is within the flag");
    }
    for byte in 8..11 {
        assert_eq!(input.grapheme_of_byte(byte), 1);
        input.set_caret_byte(byte, false);
        assert_eq!(
            input.caret(),
            1,
            "byte {byte} is within the combining cluster"
        );
    }
    input.set_caret_byte(11, false);
    assert_eq!(input.caret(), 2);
    input.set_caret_byte(usize::MAX, false);
    assert_eq!(input.caret(), 3);
}
