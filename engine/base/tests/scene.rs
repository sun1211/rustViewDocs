//! Moving path data as `$SRC` `scene/offset.ts` does; the expected strings are its own answers.

use vd_engine_base::scene;

#[test]
fn translate_moves_absolute_coordinates_only() {
    assert_eq!(scene::translate_path("M1,2 l3 4 A5 5 0 0 1 6 7Z", 10.0, 20.0), "M 11 22 l 3 4 A 5 5 0 0 1 16 27 Z");
}

#[test]
fn a_number_with_an_exponent_is_left_as_written() {
    // `$SRC` takes it for a command, so the numbers after it keep their value too
    assert_eq!(scene::translate_path("M1 2 L1e+2 4", 10.0, 20.0), "M 11 22 L 1e+2 4");
}
