// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Where the arguments of a function are in a 32-bit process, which depends on its calling convention.

#![cfg_attr(
    not(target_arch = "x86"),
    allow(dead_code, reason = "only 32-bit processes need the places")
)]

use pascal_script::bytecode::CallConv;

/// The place of an argument.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Place {
    /// EAX, EDX or ECX, by their number.
    Register(usize),
    /// So many places of 4 bytes above the last thing on the stack.
    Stack(usize),
}

/// What an argument needs.
#[derive(Clone, Copy, Debug)]
pub(super) struct Need {
    /// How many places of 4 bytes.
    pub(super) places: usize,
    /// Whether it can be in a register.
    pub(super) fits_register: bool,
}

impl Need {
    pub(super) const ADDRESS: Self = Self {
        places: 1,
        fits_register: true,
    };
}

/// Finds the places of the arguments, and how many of 4 bytes they take on the stack.
///
/// The arguments are in the order of [`order`].
pub(super) fn places(convention: CallConv, needs: &[Need]) -> (Vec<Place>, usize) {
    let mut free_registers = match convention {
        CallConv::Register => 0..3,
        _ => 0..0,
    };
    let in_registers: Vec<Option<usize>> = needs
        .iter()
        .map(|need| need.fits_register.then(|| free_registers.next()).flatten())
        .collect();
    let on_stack = |index: &usize| in_registers[*index].is_none();
    // What is pushed last is at the lowest address.
    let from_lowest: Vec<usize> = match is_c(convention) {
        true => (0..needs.len()).filter(on_stack).collect(),
        false => (0..needs.len()).rev().filter(on_stack).collect(),
    };
    let mut places: Vec<Place> = in_registers
        .iter()
        .map(|register| register.map_or(Place::Stack(0), Place::Register))
        .collect();
    let mut next = 0;
    for index in from_lowest {
        places[index] = Place::Stack(next);
        next += needs[index].places;
    }
    (places, next)
}

/// Whether the arguments are pushed from the last one to the first.
pub(super) fn is_c(convention: CallConv) -> bool {
    matches!(convention, CallConv::Cdecl | CallConv::Stdcall)
}

/// Puts the object of a method, the address for the result, and the parameters in the order that a convention has.
pub(super) fn order<T>(
    convention: CallConv,
    safecall: bool,
    object: Option<T>,
    result: Option<T>,
    params: Vec<T>,
) -> Vec<T> {
    let mut all = Vec::new();
    match convention {
        CallConv::Cdecl | CallConv::Stdcall if !safecall => {
            all.extend(object);
            all.extend(result);
            all.extend(params);
        }
        CallConv::Pascal => {
            all.extend(params);
            all.extend(result);
            all.extend(object);
        }
        _ => {
            all.extend(object);
            all.extend(params);
            all.extend(result);
        }
    }
    all
}

/// The 10 bytes of an `Extended` with the value of a `Double`.
pub(super) fn to_extended(value: f64) -> [u8; 10] {
    let bits = value.to_bits();
    let (exponent, fraction) = ((bits >> 52 & 0x7ff) as i32, bits & ((1 << 52) - 1));
    let (exponent, mantissa) = match (exponent, fraction) {
        (0, 0) => (0, 0),
        (0, _) => {
            // The smallest numbers of a `Double` are usual ones here.
            let shift = fraction.leading_zeros();
            (16383 - 1022 - (shift as i32 - 11), fraction << shift)
        }
        (0x7ff, _) => (0x7fff, 1 << 63 | fraction << 11),
        _ => (exponent - 1023 + 16383, 1 << 63 | fraction << 11),
    };
    let mut bytes = [0; 10];
    bytes[..8].copy_from_slice(&mantissa.to_le_bytes());
    let sign = (bits >> 63) as u16;
    bytes[8..].copy_from_slice(&(sign << 15 | exponent as u16).to_le_bytes());
    bytes
}

/// The value of an `Extended`, as near as a `Double` has it.
pub(super) fn from_extended(bytes: [u8; 10]) -> f64 {
    let (low, high) = bytes.split_at(8);
    let mantissa = u64::from_le_bytes(low.try_into().expect("there are 8 bytes"));
    let high = u16::from_le_bytes(high.try_into().expect("there are 2 bytes"));
    let value = match (high & 0x7fff, mantissa << 1) {
        (0x7fff, 0) => f64::INFINITY,
        (0x7fff, _) => f64::NAN,
        _ if mantissa == 0 => 0.0,
        (exponent, _) => {
            // The conversion rounds to the nearest one. In two steps, a power does not leave the range of a `Double`
            // before the number does.
            let exponent = i32::from(exponent) - 16383 - 63;
            let half = exponent / 2;
            mantissa as f64 * 2_f64.powi(half) * 2_f64.powi(exponent - half)
        }
    };
    match high >> 15 {
        0 => value,
        _ => -value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: Need = Need {
        places: 2,
        fits_register: false,
    };

    #[test]
    fn registers_are_used_from_the_left() {
        // function(A: Integer; B: Double; C, D, E: Integer)
        let needs = [
            Need::ADDRESS,
            WIDE,
            Need::ADDRESS,
            Need::ADDRESS,
            Need::ADDRESS,
        ];
        let (found, size) = places(CallConv::Register, &needs);
        use Place::{Register, Stack};
        assert_eq!(
            found,
            [Register(0), Stack(1), Register(1), Register(2), Stack(0)]
        );
        assert_eq!(size, 3);
    }

    #[test]
    fn c_has_the_first_argument_at_the_lowest_address() {
        let needs = [Need::ADDRESS, WIDE, Need::ADDRESS];
        let (found, size) = places(CallConv::Stdcall, &needs);
        assert_eq!(found, [Place::Stack(0), Place::Stack(1), Place::Stack(3)]);
        assert_eq!(size, 4);
        let (found, _) = places(CallConv::Pascal, &needs);
        assert_eq!(found, [Place::Stack(3), Place::Stack(1), Place::Stack(0)]);
    }

    #[test]
    fn results_stand_where_the_convention_has_them() {
        let all = |convention, safecall| {
            order(convention, safecall, Some('o'), Some('r'), vec!['a', 'b'])
                .into_iter()
                .collect::<String>()
        };
        assert_eq!(all(CallConv::Register, false), "oabr");
        assert_eq!(all(CallConv::Pascal, false), "abro");
        assert_eq!(all(CallConv::Stdcall, false), "orab");
        assert_eq!(all(CallConv::Stdcall, true), "oabr");
    }

    #[test]
    fn extended_keeps_each_double() {
        // 1.5 is 1.1 in binary, with the exponent 0.
        assert_eq!(to_extended(-1.5), [0, 0, 0, 0, 0, 0, 0, 0xc0, 0xff, 0xbf]);
        for value in [
            0.0,
            1.0,
            -2.75,
            1e300,
            1e-300,
            f64::MAX,
            f64::MIN_POSITIVE,
            5e-324,
            1e-310,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            assert_eq!(from_extended(to_extended(value)), value);
        }
        assert!(from_extended(to_extended(f64::NAN)).is_nan());
    }
}
