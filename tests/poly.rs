//! Integration tests for polynomial interpolation (`math::poly::interpolate_polynomial_at`) over
//! `Mersenne61`, including its error cases.

mod common;

use proptest::prelude::*;
use rand::{rngs::StdRng, SeedableRng};
use scl_rs::{
    math::{
        field::mersenne61::Mersenne61,
        poly::{interpolate_polynomial_at, Error, Polynomial},
    },
    prelude::Ring,
};

proptest! {
    /// Checks that interpolating a random polynomial of degree below 16 from its evaluations at
    /// `1..=degree + 1` gives its value at a random `x`, and its constant term at `0`.
    #[test]
    fn interpolation_recovers_polynomial(
        seed in any::<[u8; 32]>(),
        degree in 0usize..16,
        x in common::field_element::<Mersenne61>(),
    ) {
        let mut rng = StdRng::from_seed(seed);
        let poly = Polynomial::random(degree, &mut rng);
        let real_eval = poly.evaluate(&x);

        let alphas: Vec<_> = (1..=(degree as u64 + 1)).map(Mersenne61::from).collect();
        let evals: Vec<_> = alphas.iter().map(|alpha| poly.evaluate(alpha)).collect();
        let interpolation = interpolate_polynomial_at(&evals, &alphas, &x).unwrap();
        prop_assert_eq!(interpolation, real_eval);
        prop_assert_eq!(interpolate_polynomial_at(&evals, &alphas, &Mersenne61::ZERO).unwrap(), poly[0]);
    }
}

/// Checks that interpolating with no nodes returns `Error::EmptyInterpolation` instead of
/// panicking.
#[test]
fn interpolate_with_empty_input_is_rejected() {
    let empty: [Mersenne61; 0] = [];
    let x = Mersenne61::from(5);
    // No nodes to interpolate from: a structured error, not a panic.
    let result = interpolate_polynomial_at(&empty, &empty, &x);
    assert!(matches!(result, Err(Error::EmptyInterpolation)));
}

/// Checks that interpolating two evaluations over one node returns `Error::LengthMismatch` with
/// both counts, instead of panicking.
#[test]
fn interpolate_with_length_mismatch_is_rejected() {
    let evaluations = [Mersenne61::from(1), Mersenne61::from(2)];
    let alphas = [Mersenne61::from(3)];
    let x = Mersenne61::from(5);
    // Two evaluations but one node: a structured error, not a panic.
    let result = interpolate_polynomial_at(&evaluations, &alphas, &x);
    assert!(matches!(
        result,
        Err(Error::LengthMismatch {
            nodes: 1,
            evaluations: 2
        })
    ));
}

/// A coefficient that is zero half of the time and a uniform element otherwise.
///
/// A uniform element of `Mersenne61` is zero with probability about 2^-61, so without the explicit
/// zero arm the generator would never produce interior zeros or the all-zero vector.
fn coefficient() -> impl Strategy<Value = Mersenne61> {
    prop_oneof![
        Just(Mersenne61::ZERO),
        common::field_element::<Mersenne61>()
    ]
}

/// 1 to 15 coefficients followed by up to 7 extra zeros. The vector is never empty because
/// `Polynomial::new` rejects an empty one; `from_empty_array_is_the_zero_polynomial` covers that
/// case.
fn padded_coefficients() -> impl Strategy<Value = Vec<Mersenne61>> {
    (prop::collection::vec(coefficient(), 1..16), 0usize..8).prop_map(
        |(mut coefficients, padding)| {
            coefficients.resize(coefficients.len() + padding, Mersenne61::ZERO);
            coefficients
        },
    )
}

// The crate-private `Polynomial::trim` is out of reach here, so these tests reach it through
// `Polynomial::new`, which trims the coefficients it is given.
proptest! {
    /// Checks that `Polynomial::new` keeps the shortest prefix of its coefficients that drops only
    /// zeros: the result is not empty, every coefficient it drops is zero, and its leading
    /// coefficient is nonzero unless the result is the zero polynomial `[0]`. These conditions
    /// determine the output uniquely, so the test needs no reference implementation.
    #[test]
    fn new_drops_exactly_the_trailing_zeros(padded in padded_coefficients()) {
        let poly = Polynomial::new(padded.clone()).unwrap();
        let kept = poly.coefficients();

        prop_assert!(!kept.is_empty());
        prop_assert!(padded.starts_with(kept));
        prop_assert!(padded[kept.len()..].iter().all(|c| *c == Mersenne61::ZERO));
        prop_assert!(*kept == [Mersenne61::ZERO] || *kept.last().unwrap() != Mersenne61::ZERO);
    }

    /// Checks that `Polynomial::new` keeps the polynomial: its value at a random `x` equals
    /// `sum(padded[i] · x^i)` over all the coefficients given, and rebuilding it from its own
    /// coefficients gives the same polynomial.
    #[test]
    fn new_keeps_the_polynomial(
        padded in padded_coefficients(),
        x in common::field_element::<Mersenne61>(),
    ) {
        let poly = Polynomial::new(padded.clone()).unwrap();

        // The value of the untrimmed coefficients, computed without `Polynomial::evaluate`.
        let mut expected = Mersenne61::ZERO;
        let mut power = Mersenne61::ONE;
        for coefficient in &padded {
            expected = expected + &(*coefficient * &power);
            power = power * &x;
        }
        prop_assert_eq!(poly.evaluate(&x), expected);

        let rebuilt = Polynomial::new(poly.coefficients().to_vec()).unwrap();
        prop_assert_eq!(rebuilt, poly);
    }
}

/// Checks that a polynomial built from no coefficients through `From<[T; 0]>` is the zero
/// polynomial `[0]`: `Polynomial::new` rejects an empty vector, but `From` passes it to `trim`.
#[test]
fn from_empty_array_is_the_zero_polynomial() {
    let poly = Polynomial::<Mersenne61>::from([]);
    assert_eq!(poly.coefficients(), &[Mersenne61::ZERO]);
}

/// A polynomial of degree at most 14 built by `Polynomial::new`, so it is trimmed. Because half of
/// the coefficients drawn are zero, the zero polynomial and constants come up often enough to be
/// covered.
fn polynomial() -> impl Strategy<Value = Polynomial<Mersenne61>> {
    padded_coefficients().prop_map(|coefficients| Polynomial::new(coefficients).unwrap())
}

/// Returns `true` for the zero polynomial, which `Polynomial::new` always gives as `[0]`.
fn is_zero(poly: &Polynomial<Mersenne61>) -> bool {
    *poly.coefficients() == [Mersenne61::ZERO]
}

// The first two tests below determine `&p * &q` completely. The first bounds its degree by
// `deg p + deg q`; the second makes it agree with `p · q` at `deg p + deg q + 1` distinct points.
// Their difference then has more roots than its degree allows, so it is zero (Shoup, "A
// Computational Introduction to Number Theory and Algebra", v2, Theorem 7.14). No reference
// implementation of the product is needed.
proptest! {
    /// Checks that the degree of a product is the sum of the degrees, and that a product with
    /// the zero polynomial is `[0]`. Over a field, which is an integral domain, `deg(pq) = deg p +
    /// deg q` (Shoup v2, Theorem 7.9(i)); the zero polynomial is a separate case because this
    /// crate gives `[0]` degree 0, where Shoup gives it degree −∞.
    #[test]
    fn mul_adds_the_degrees(p in polynomial(), q in polynomial()) {
        let product = &p * &q;

        if is_zero(&p) || is_zero(&q) {
            prop_assert!(is_zero(&product));
        } else {
            prop_assert_eq!(product.degree(), p.degree() + q.degree());
        }
    }

    /// Checks that `(p · q)(α) = p(α) · q(α)` (Shoup v2, Theorem 7.11) at the
    /// `deg p + deg q + 1` points `α = 0, 1, …, deg p + deg q`.
    #[test]
    fn mul_evaluates_to_the_product_of_the_evaluations(p in polynomial(), q in polynomial()) {
        let product = &p * &q;

        for alpha in (0..=(p.degree() + q.degree()) as u64).map(Mersenne61::from) {
            prop_assert_eq!(product.evaluate(&alpha), p.evaluate(&alpha) * &q.evaluate(&alpha));
        }
    }

    /// Checks that `p * q`, `p * &q`, `&p * q` and `p *= &q` give the same polynomial as
    /// `&p * &q`.
    #[test]
    fn mul_forms_agree(p in polynomial(), q in polynomial()) {
        let expected = &p * &q;

        prop_assert_eq!(p.clone() * q.clone(), expected.clone());
        prop_assert_eq!(p.clone() * &q, expected.clone());
        prop_assert_eq!(&p * q.clone(), expected.clone());
        let mut assigned = p;
        assigned *= &q;
        prop_assert_eq!(assigned, expected);
    }
}

/// Returns `-p` by negating every coefficient. Negation keeps a nonzero leading coefficient
/// nonzero, so the result is trimmed like `p`.
fn negate(p: &Polynomial<Mersenne61>) -> Polynomial<Mersenne61> {
    Polynomial::new(p.coefficients().iter().map(|c| -*c).collect()).unwrap()
}

// As for multiplication, the first two tests below determine `&p + &q` completely. Every
// coefficient of `p + q` above `max(deg p, deg q)` is `0 + 0`, so the first test bounds its
// degree by that maximum and also checks that the sum is trimmed. The second makes it agree with
// `p + q` at `max(deg p, deg q) + 1` distinct points, and Shoup v2, Theorem 7.14 then makes the
// two equal. The third test covers cancellation, which random inputs almost never produce.
proptest! {
    /// Checks that a sum is trimmed and that its degree is at most `max(deg p, deg q)`. The
    /// degree can be lower than that maximum, when the leading coefficients cancel.
    #[test]
    fn add_is_trimmed_with_degree_at_most_the_max(p in polynomial(), q in polynomial()) {
        let sum = &p + &q;
        let kept = sum.coefficients();

        prop_assert!(sum.degree() <= p.degree().max(q.degree()));
        prop_assert!(*kept == [Mersenne61::ZERO] || *kept.last().unwrap() != Mersenne61::ZERO);
    }

    /// Checks that `(p + q)(α) = p(α) + q(α)` (Shoup v2, Theorem 7.11) at the
    /// `max(deg p, deg q) + 1` points `α = 0, 1, …, max(deg p, deg q)`.
    #[test]
    fn add_evaluates_to_the_sum_of_the_evaluations(p in polynomial(), q in polynomial()) {
        let sum = &p + &q;

        for alpha in (0..=p.degree().max(q.degree()) as u64).map(Mersenne61::from) {
            prop_assert_eq!(sum.evaluate(&alpha), p.evaluate(&alpha) + &q.evaluate(&alpha));
        }
    }

    /// Checks that `p + (-p + r) = r`. When `deg r < deg p`, the leading coefficients of `p`
    /// cancel and the sum must be trimmed down to `r`; when `r` is zero, everything cancels.
    #[test]
    fn add_cancels_leading_coefficients(p in polynomial(), r in polynomial()) {
        let q = &negate(&p) + &r;

        prop_assert_eq!(&p + &q, r);
    }

    /// Checks that `p + q`, `p + &q`, `&p + q` and `p += &q` give the same polynomial as
    /// `&p + &q`.
    #[test]
    fn add_forms_agree(p in polynomial(), q in polynomial()) {
        let expected = &p + &q;

        prop_assert_eq!(p.clone() + q.clone(), expected.clone());
        prop_assert_eq!(p.clone() + &q, expected.clone());
        prop_assert_eq!(&p + q.clone(), expected.clone());
        let mut assigned = p;
        assigned += &q;
        prop_assert_eq!(assigned, expected);
    }
}

// Negation is checked against `negate` above, which builds `-p` through `Polynomial::new` without
// using `Neg`. Subtraction follows the pattern of addition:
// `sub_is_trimmed_and_evaluates_to_the_difference` determines `&p - &q` completely (Shoup v2,
// Theorem 7.14), and `sub_undoes_add` covers cancellation, which random inputs almost never
// produce.
proptest! {
    /// Checks that `-&p` and `-p` negate every coefficient and give a trimmed polynomial.
    #[test]
    fn neg_negates_every_coefficient(p in polynomial()) {
        let expected = negate(&p);

        prop_assert_eq!(-&p, expected.clone());
        prop_assert_eq!(-p, expected);
    }

    /// Checks that a difference is trimmed, that its degree is at most `max(deg p, deg q)`, and
    /// that `(p - q)(α) = p(α) - q(α)` at the `max(deg p, deg q) + 1` points
    /// `α = 0, 1, …, max(deg p, deg q)`. The evaluation property is Shoup v2, Theorem 7.11,
    /// applied to `p + (-1) · q`.
    #[test]
    fn sub_is_trimmed_and_evaluates_to_the_difference(p in polynomial(), q in polynomial()) {
        let difference = &p - &q;
        let max = p.degree().max(q.degree());

        prop_assert!(difference.degree() <= max);
        prop_assert!(
            is_zero(&difference) || *difference.coefficients().last().unwrap() != Mersenne61::ZERO
        );
        for alpha in (0..=max as u64).map(Mersenne61::from) {
            prop_assert_eq!(
                difference.evaluate(&alpha),
                p.evaluate(&alpha) - &q.evaluate(&alpha)
            );
        }
    }

    /// Checks that `(p + q) - q = p`. When `deg q > deg p`, the leading coefficients of `q`
    /// cancel and the difference must be trimmed down to `p`; when `p` is zero, everything
    /// cancels.
    #[test]
    fn sub_undoes_add(p in polynomial(), q in polynomial()) {
        prop_assert_eq!(&(&p + &q) - &q, p);
    }

    /// Checks that `p - q`, `p - &q`, `&p - q` and `p -= &q` give the same polynomial as
    /// `&p - &q`.
    #[test]
    fn sub_forms_agree(p in polynomial(), q in polynomial()) {
        let expected = &p - &q;

        prop_assert_eq!(p.clone() - q.clone(), expected.clone());
        prop_assert_eq!(p.clone() - &q, expected.clone());
        prop_assert_eq!(&p - q.clone(), expected.clone());
        let mut assigned = p;
        assigned -= &q;
        prop_assert_eq!(assigned, expected);
    }
}

proptest! {
    /// Checks that `&p * &c` multiplies every coefficient by `c` and is trimmed, and that `p * &c`
    /// and `p *= &c` give the same polynomial. Half of the constants drawn are zero, so the
    /// trimming of `c = 0` down to `[0]` is covered.
    #[test]
    fn scalar_mul_scales_every_coefficient(p in polynomial(), c in coefficient()) {
        let expected = Polynomial::new(p.coefficients().iter().map(|a| *a * &c).collect()).unwrap();

        prop_assert_eq!(&p * &c, expected.clone());
        prop_assert_eq!(p.clone() * &c, expected.clone());
        let mut assigned = p;
        assigned *= &c;
        prop_assert_eq!(assigned, expected);
    }
}

/// A nonzero polynomial of degree at most 14, to divide by. About one draw in fifteen of
/// `polynomial()` is zero and is rejected.
fn divisor() -> impl Strategy<Value = Polynomial<Mersenne61>> {
    polynomial().prop_filter("a divisor must be nonzero", |h| !is_zero(h))
}

/// Returns `true` if `poly` is trimmed: its leading coefficient is nonzero, or it is `[0]`.
fn is_trimmed(poly: &Polynomial<Mersenne61>) -> bool {
    is_zero(poly) || *poly.coefficients().last().unwrap() != Mersenne61::ZERO
}

// `div_rem_satisfies_the_division_identity` determines `g.div_rem(&h)` completely: for `h ≠ 0`
// exactly one pair `(q, r)` has `g = q·h + r` and `deg r < deg h` (Shoup v2, Theorem 7.10, which
// needs `lc(h)` to be a unit, as every nonzero element of a field is). So a result that passes its
// checks is the right one, and no reference implementation is needed. This crate gives the zero
// remainder degree 0 rather than −∞, so the degree check accepts `[0]` separately; for a constant
// `h` it is the only remainder allowed. `div_rem_recovers_quotient_and_remainder` builds `g` from
// a chosen `(q, r)`, to cover exact division and remainders well below degree `deg h − 1`, which
// random `g` almost never produce.
proptest! {
    /// Checks that `g = q·h + r`, that `r` is zero or `deg r < deg h`, and that `q` and `r` are
    /// trimmed. `deg g < deg h` comes up often, and then the only valid quotient is zero.
    #[test]
    fn div_rem_satisfies_the_division_identity(g in polynomial(), h in divisor()) {
        let (q, r) = g.div_rem(&h).unwrap();

        prop_assert!(is_trimmed(&q));
        prop_assert!(is_trimmed(&r));
        prop_assert!(is_zero(&r) || r.degree() < h.degree());
        prop_assert_eq!(&(&q * &h) + &r, g);
    }

    /// Checks that dividing `g = q·h + r`, with `r` zero or `deg r < deg h`, gives back exactly
    /// `(q, r)`. Half of the remainder's coefficients are drawn as zero, so exact division
    /// (`r = 0`) and remainders that trim to a lower degree are covered, and a zero `q` covers
    /// `deg g < deg h`.
    #[test]
    fn div_rem_recovers_quotient_and_remainder(
        q in polynomial(),
        h in divisor(),
        remainder in prop::collection::vec(coefficient(), 0..15),
    ) {
        // Keep at most `deg h` coefficients, so that `deg r < deg h`. For a constant `h` nothing
        // is kept, and the remainder is zero.
        let mut remainder = remainder;
        remainder.truncate(h.degree());
        if remainder.is_empty() {
            remainder.push(Mersenne61::ZERO);
        }
        let r = Polynomial::new(remainder).unwrap();
        let g = &(&q * &h) + &r;

        prop_assert_eq!(g.div_rem(&h).unwrap(), (q, r));
    }

    /// Checks that dividing by the zero polynomial returns `Error::DivByZero` instead of
    /// panicking.
    #[test]
    fn div_rem_by_zero_is_rejected(g in polynomial()) {
        let result = g.div_rem(&Polynomial::zero());
        prop_assert!(matches!(result, Err(Error::DivByZero)));
    }
}
