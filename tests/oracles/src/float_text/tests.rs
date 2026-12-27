//! The number samples of RFC 8785 appendix B, and singles whose text differs from that of the same double.

use super::{double, single};

/// The bits of a double and its text. Neither the NaN nor the infinity has one.
const SAMPLES: [(u64, Option<&str>); 26] = [
    (0x0000_0000_0000_0000, Some("0")),
    (0x8000_0000_0000_0000, Some("0")),
    (0x0000_0000_0000_0001, Some("5e-324")),
    (0x8000_0000_0000_0001, Some("-5e-324")),
    (0x7fef_ffff_ffff_ffff, Some("1.7976931348623157e+308")),
    (0xffef_ffff_ffff_ffff, Some("-1.7976931348623157e+308")),
    (0x4340_0000_0000_0000, Some("9007199254740992")),
    (0xc340_0000_0000_0000, Some("-9007199254740992")),
    (0x4430_0000_0000_0000, Some("295147905179352830000")),
    (0x7fff_ffff_ffff_ffff, None),
    (0x7ff0_0000_0000_0000, None),
    (0x44b5_2d02_c7e1_4af5, Some("9.999999999999997e+22")),
    (0x44b5_2d02_c7e1_4af6, Some("1e+23")),
    (0x44b5_2d02_c7e1_4af7, Some("1.0000000000000001e+23")),
    (0x444b_1ae4_d6e2_ef4e, Some("999999999999999700000")),
    (0x444b_1ae4_d6e2_ef4f, Some("999999999999999900000")),
    (0x444b_1ae4_d6e2_ef50, Some("1e+21")),
    (0x3eb0_c6f7_a0b5_ed8c, Some("9.999999999999997e-7")),
    (0x3eb0_c6f7_a0b5_ed8d, Some("0.000001")),
    (0x41b3_de43_5555_5553, Some("333333333.3333332")),
    (0x41b3_de43_5555_5554, Some("333333333.33333325")),
    (0x41b3_de43_5555_5555, Some("333333333.3333333")),
    (0x41b3_de43_5555_5556, Some("333333333.3333334")),
    (0x41b3_de43_5555_5557, Some("333333333.33333343")),
    (0xbecb_f647_612f_3696, Some("-0.0000033333333333333333")),
    (0x4314_3ff3_c1cb_0959, Some("1424953923781206.2")),
];

#[test]
fn a_double_has_the_text_of_the_standard() {
    for (bits, text) in SAMPLES {
        assert_eq!(double(f64::from_bits(bits)).as_deref(), text, "{bits:016x}");
    }
}

#[test]
fn a_single_has_the_shortest_text_of_its_type() {
    let samples = [
        (0.1, "0.1"),
        (1e13, "10000000000000"),
        (1e21, "1e+21"),
        (1e-7, "1e-7"),
        (-1.5, "-1.5"),
        (-0.0, "0"),
        (16_777_216.0, "16777216"),
    ];
    for (value, text) in samples {
        assert_eq!(single(value).as_deref(), Some(text));
    }
    assert_eq!(
        (single(f32::MAX).as_deref(), single(f32::NAN), single(f32::INFINITY)),
        (Some("3.4028235e+38"), None, None)
    );
}

/// The bits are those of 1048576.25, which lies in the middle of two texts of eight digits, and the even one stands.
#[test]
fn the_even_one_of_two_nearest_texts_stands() {
    assert_eq!(single(f32::from_bits(0x4980_0002)).as_deref(), Some("1048576.2"));
}

/// 2^90 is 1237940039285380274899124224. The nearest text of eight digits, 1.2379400e+27, is 3.93e19 below it. The next
/// single below is only 7.38e19 away, so that text belongs to it.
#[test]
fn the_nearest_text_does_not_stand_if_it_belongs_to_a_neighbour() {
    assert_eq!(single(2_f32.powi(90)).as_deref(), Some("1.2379401e+27"));
}
