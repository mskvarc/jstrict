//! `Number::toString` of ECMA-262 section 6.1.6.1.20 for radix 10, step by step.
//!
//! The digits come from the standard library, whose exponent form has as few as identify the value.

/// The text of a double, or `None` for an infinity or a NaN, which JSON cannot write.
#[must_use]
pub fn double(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    let shortest = format!("{value:e}");
    let nearest = format!("{value:.*e}", fraction_digits(&shortest));
    lay_out(if nearest.parse() == Ok(value) { &nearest } else { &shortest })
}

/// The text of a single, which is as short as that type allows, or `None` for an infinity or a NaN.
#[must_use]
pub fn single(value: f32) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    let shortest = format!("{value:e}");
    let nearest = format!("{value:.*e}", fraction_digits(&shortest));
    lay_out(if nearest.parse() == Ok(value) { &nearest } else { &shortest })
}

/// The number of digits behind the point of `[-]d[.ddd]e[-]x`.
///
/// The value rounded to as many digits is the choice of the note behind the steps: the nearest of the texts that are
/// equally short, and the even one of two that are equally near. The standard library rounds half up when it looks for
/// the shortest text, and half to even when it is told the number of digits. The floats below a power of two are closer
/// together than those above it, so the text nearest to one can belong to its neighbour, and then the shortest one stands.
fn fraction_digits(text: &str) -> usize {
    text.split_once('.').and_then(|(_, rest)| rest.find('e')).unwrap_or_default()
}

/// Lays out a number that is given as `[-]d[.ddd]e[-]x`.
fn lay_out(shortest: &str) -> Option<String> {
    let (sign, unsigned) = shortest.strip_prefix('-').map_or(("", shortest), |unsigned| ("-", unsigned));
    let (mantissa, exponent) = unsigned.split_once('e')?;
    // Step 2: both zeros are written as `0`.
    if mantissa == "0" {
        return Some("0".to_owned());
    }
    // Step 5: the value is `s * 10^(n - k)`, where `s` has the `k` digits here.
    let digits = mantissa.replace('.', "");
    let k = i32::try_from(digits.len()).ok()?;
    let n = exponent.parse::<i32>().ok()? + 1;
    let zeros = |count: i32| "0".repeat(usize::try_from(count).unwrap_or_default());
    let text = if (-5..=21).contains(&n) {
        // Step 6.
        if n >= k {
            digits + &zeros(n - k)
        } else if n > 0 {
            let (whole, fraction) = digits.split_at_checked(usize::try_from(n).ok()?)?;
            format!("{whole}.{fraction}")
        } else {
            format!("0.{}{digits}", zeros(-n))
        }
    } else {
        // Steps 8 to 10.
        let exponent_sign = if n < 0 { '-' } else { '+' };
        let (first, rest) = digits.split_at_checked(1)?;
        let point = if rest.is_empty() { "" } else { "." };
        format!("{first}{point}{rest}e{exponent_sign}{}", (n - 1).abs())
    };
    // Step 3.
    Some(format!("{sign}{text}"))
}

#[cfg(test)]
mod tests;
