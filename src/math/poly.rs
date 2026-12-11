//! Implementation of polynomials over rings. These polynomials have serialization and deserialization compatible with the [`serde`] crate.

use super::ring::Ring;
use crate::{
    abbreviate::Abbreviate,
    math::{field::FiniteField, poly::Error::DivByZero},
};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    ops::{Add, AddAssign, Index, IndexMut, Mul, MulAssign, Neg, Sub, SubAssign},
};
use thiserror::Error;

/// Errors for all the polynomial operations.
#[non_exhaustive]
#[derive(Debug, Error)]
pub enum Error<T> {
    /// This error is triggered when there is an interpolation and the elements in the x-axis are
    /// not all different.
    #[error("error in the interpolation, not all the elements in the list are different: {0:?}")]
    NotAllDifferentInterpolation(Vec<T>),

    /// The polynomial has no coefficients.
    #[error("the polynomial has no coefficients")]
    EmptyCoefficients,

    /// An interpolation was requested with no nodes.
    #[error("the interpolation was called with no nodes")]
    EmptyInterpolation,

    /// The number of evaluations does not match the number of interpolation nodes.
    #[error("interpolation length mismatch: {nodes} nodes but {evaluations} evaluations")]
    LengthMismatch {
        /// Number of interpolation nodes (the x-coordinates).
        nodes: usize,
        /// Number of evaluations (the y-coordinates).
        evaluations: usize,
    },

    /// A polynomial division was asked to divide by the zero polynomial.
    #[error("trying a division by the zero polynomial")]
    DivByZero,
}

/// Specialized type for the [`enum@Error`] type.
pub type Result<T, R> = std::result::Result<T, Error<R>>;

/// Represents a polynomial whose coefficients are elements in a finite field.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Polynomial<T>(Vec<T>);

impl<T: Ring> Polynomial<T> {
    /// Returns the zero polynomial, stored as the single coefficient `[0]`, which is the trimmed
    /// form that [`is_zero`](Self::is_zero) recognizes.
    pub fn zero() -> Self {
        Self(vec![T::ZERO])
    }

    /// Evaluates the polynomial on a given value using the Horner's rule.
    pub fn evaluate(&self, value: &T) -> T {
        let mut result = *self.0.last().unwrap();
        for coeff in self.0[0..self.0.len() - 1].iter().rev() {
            result = coeff.add(&result.mul(value));
        }
        result
    }

    /// Returns the coefficients of the polynomial.
    pub fn coefficients(&self) -> &[T] {
        &self.0
    }

    /// Returns the most significant coefficient, the one of the highest power of `X`, which is
    /// the last one stored.
    ///
    /// For a trimmed polynomial, which [`new`](Self::new), `from`, [`random`](Self::random) and
    /// the arithmetic operators guarantee, this is the leading coefficient: nonzero, except for
    /// the zero polynomial, where it is zero. A polynomial with trailing zeros, for example one
    /// changed through `IndexMut`, gives its last stored coefficient, which can be zero. The
    /// result is `None` only for a polynomial with no coefficients, which no constructor produces
    /// but deserializing an empty list does.
    pub fn most_sig_coeff(&self) -> Option<T> {
        self.0.iter().copied().last()
    }

    /// Returns whether this is the zero polynomial, stored as the single coefficient `[0]`.
    ///
    /// The check relies on the coefficients being trimmed, which [`new`](Self::new), `from` and
    /// [`random`](Self::random) guarantee. A polynomial with trailing zeros, for example one
    /// changed through `IndexMut`, is reported as nonzero even when all its coefficients are zero.
    pub fn is_zero(&self) -> bool {
        self.degree() == 0 && self[0] == T::ZERO
    }

    /// Returns the degree of the polynomial.
    pub fn degree(&self) -> usize {
        self.0.len() - 1
    }

    /// Generates a random polynomial of a given degree using a given pseudo-random generator.
    pub fn random<R: Rng>(degree: usize, rng: &mut R) -> Self {
        let mut coefficients = Vec::with_capacity(degree + 1);
        for _ in 0..degree + 1 {
            coefficients.push(T::random(rng));
        }
        Self(coefficients).trim()
    }

    /// Changes the value of the constant coefficient of the polynomial.
    pub fn set_constant_coeff(&mut self, value: T) {
        self[0] = value;
    }

    /// Creates a polynomial from its coefficients.
    ///
    /// # Errors
    ///
    /// If the array of coefficients is empty, the function returns [`Error::EmptyCoefficients`].
    pub fn new(coef: Vec<T>) -> Result<Self, T> {
        if coef.is_empty() {
            Err(Error::EmptyCoefficients)
        } else {
            Ok(Self(coef).trim())
        }
    }

    /// Returns a copy without the trailing zero coefficients, so that the last coefficient is
    /// nonzero. The zero polynomial, including one with no coefficients, becomes `[0]`.
    ///
    /// [`new`](Self::new), `from`, [`random`](Self::random) and the arithmetic operators keep
    /// polynomials trimmed, so two polynomials are equal exactly when their coefficient vectors
    /// are, and [`degree`](Self::degree) is the true degree.
    pub(crate) fn trim(&self) -> Self {
        match self.0.iter().rposition(|e| *e != T::ZERO) {
            Some(idx) => Self(self.0[..=idx].to_vec()),
            None => Self::zero(),
        }
    }

    /// Divides this polynomial by `h` with remainder: returns the quotient `q` and the remainder
    /// `r` such that `self = q · h + r`, where `r` is the zero polynomial or `deg r < deg h`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::DivByZero`] if `h` is the zero polynomial.
    pub fn div_rem<const LIMBS: usize>(&self, h: &Polynomial<T>) -> Result<(Self, Self), T>
    where
        T: FiniteField<LIMBS>,
    {
        if h.is_zero() {
            return Err(DivByZero);
        }

        if self.degree() < h.degree() {
            return Ok((Self::zero(), self.clone()));
        }

        let mut q_coeffs = vec![T::ZERO; self.degree() - h.degree() + 1];
        let mut r_coeffs = vec![T::ZERO; self.degree() + 1];

        // SAFETY: the polynomial is not the zero polynomial.
        let t = h.most_sig_coeff().unwrap().inverse().unwrap();

        for (i, a) in self.coefficients().iter().enumerate() {
            r_coeffs[i] = *a;
        }

        for i in (0..=self.degree() - h.degree()).rev() {
            q_coeffs[i] = t * &r_coeffs[i + h.degree()];
            for (j, b) in h.coefficients().iter().enumerate() {
                r_coeffs[i + j] = r_coeffs[i + j] - &(q_coeffs[i] * b);
            }
        }

        Ok((Self(q_coeffs).trim(), Self(r_coeffs).trim()))
    }
}

impl<T> Abbreviate for Polynomial<T> {
    const ABBREVIATION: &'static str = "poly";
}

impl<T: Ring> Index<usize> for Polynomial<T> {
    type Output = T;

    fn index(&self, index: usize) -> &Self::Output {
        &self.0[index]
    }
}

impl<T: Ring> IndexMut<usize> for Polynomial<T> {
    fn index_mut(&mut self, index: usize) -> &mut Self::Output {
        &mut self.0[index]
    }
}

impl<const N: usize, T: Ring> From<[T; N]> for Polynomial<T> {
    fn from(coefficients: [T; N]) -> Self {
        Self(Vec::from_iter(coefficients)).trim()
    }
}

/// Computes the lagrange basis evaluated at `x`.
///
/// # Errors
///
/// The function returns [`Error::NotAllDifferentInterpolation`] if the list of nodes are not all
/// different.
pub fn compute_lagrange_basis<const LIMBS: usize, T: FiniteField<LIMBS>>(
    nodes: &[T],
    x: &T,
) -> Result<Vec<T>, T> {
    if !all_different(nodes) {
        return Err(Error::NotAllDifferentInterpolation(nodes.to_vec()));
    }
    let mut lagrange_basis = Vec::with_capacity(nodes.len());
    for j in 0..nodes.len() {
        let mut basis = T::ONE;
        let x_j = &nodes[j];
        for (m, node) in nodes.iter().enumerate() {
            if m != j {
                let x_m = node;
                let numerator = x.sub(x_m);
                let denominator = x_j.sub(x_m);

                // The unwrap is safe because x_j - x_m is not zero.
                let term = numerator.mul(&denominator.inverse().unwrap());
                basis = basis.mul(&term);
            }
        }
        lagrange_basis.push(basis);
    }
    Ok(lagrange_basis)
}

/// Checks if all the elements of the list are different.
fn all_different<T: Ring>(list: &[T]) -> bool {
    if list.is_empty() {
        return true;
    }
    let mut set = HashSet::with_capacity(list.len());
    for element in list {
        if !set.insert(element) {
            return false;
        }
    }
    true
}

/// Computes the evaluation of the interpolated polynomial at `x` using the naive Lagrange formula.
///
/// # Errors
///
/// Returns [`Error::EmptyInterpolation`] if `alphas` is empty, [`Error::LengthMismatch`] if `alphas`
/// and `evaluations` have different lengths, and [`Error::NotAllDifferentInterpolation`] (via
/// [`compute_lagrange_basis`]) if the nodes in `alphas` are not all distinct.
pub fn interpolate_polynomial_at<const LIMBS: usize, T: FiniteField<LIMBS>>(
    evaluations: &[T],
    alphas: &[T],
    x: &T,
) -> Result<T, T> {
    if alphas.is_empty() {
        return Err(Error::EmptyInterpolation);
    }
    if alphas.len() != evaluations.len() {
        return Err(Error::LengthMismatch {
            nodes: alphas.len(),
            evaluations: evaluations.len(),
        });
    }
    let lagrange_basis = compute_lagrange_basis(alphas, x)?;
    let mut interpolation = T::ZERO;
    for (eval, basis) in evaluations.iter().zip(lagrange_basis) {
        interpolation = interpolation.add(&eval.mul(&basis));
    }
    Ok(interpolation)
}

impl<T: Ring> Mul<&Polynomial<T>> for &Polynomial<T> {
    type Output = Polynomial<T>;

    fn mul(self, rhs: &Polynomial<T>) -> Self::Output {
        let mut coeffs = vec![T::ZERO; self.degree() + rhs.degree() + 1];
        for (i, a) in self.0.iter().enumerate() {
            for (j, b) in rhs.0.iter().enumerate() {
                coeffs[i + j] = coeffs[i + j] + &(*a * b);
            }
        }

        Polynomial(coeffs).trim()
    }
}

impl<T: Ring> Mul<Polynomial<T>> for Polynomial<T> {
    type Output = Self;

    fn mul(self, rhs: Polynomial<T>) -> Self::Output {
        (&self).mul(&rhs)
    }
}

impl<T: Ring> Mul<&Polynomial<T>> for Polynomial<T> {
    type Output = Self;

    fn mul(self, rhs: &Polynomial<T>) -> Self::Output {
        &self * rhs
    }
}

impl<T: Ring> Mul<Polynomial<T>> for &Polynomial<T> {
    type Output = Polynomial<T>;

    fn mul(self, rhs: Polynomial<T>) -> Self::Output {
        self * &rhs
    }
}

/// Multiplies every coefficient by a constant. The result is trimmed, because the leading
/// coefficient times the constant can be zero: always when the constant is zero, and also when
/// both are zero divisors in a ring that is not a field.
impl<T: Ring> Mul<&T> for &Polynomial<T> {
    type Output = Polynomial<T>;

    fn mul(self, rhs: &T) -> Self::Output {
        Polynomial(self.0.iter().map(|coeff| *coeff * rhs).collect()).trim()
    }
}

impl<T: Ring> Mul<&T> for Polynomial<T> {
    type Output = Self;

    fn mul(self, rhs: &T) -> Self::Output {
        &self * rhs
    }
}

impl<T: Ring> Add<&Polynomial<T>> for &Polynomial<T> {
    type Output = Polynomial<T>;

    fn add(self, rhs: &Polynomial<T>) -> Self::Output {
        // Start from the longer coefficient vector and add the shorter one into it. Swapping the
        // operands is fine because addition in a ring is commutative.
        let (longer, shorter) = if self.0.len() >= rhs.0.len() {
            (self, rhs)
        } else {
            (rhs, self)
        };
        let mut coeffs = longer.0.clone();
        for (coeff, other) in coeffs.iter_mut().zip(&shorter.0) {
            *coeff = *coeff + other;
        }

        Polynomial(coeffs).trim()
    }
}

impl<T: Ring> Add<Polynomial<T>> for Polynomial<T> {
    type Output = Self;

    fn add(self, rhs: Polynomial<T>) -> Self::Output {
        &self + &rhs
    }
}

impl<T: Ring> Add<&Polynomial<T>> for Polynomial<T> {
    type Output = Self;

    fn add(self, rhs: &Polynomial<T>) -> Self::Output {
        &self + rhs
    }
}

impl<T: Ring> Add<Polynomial<T>> for &Polynomial<T> {
    type Output = Polynomial<T>;

    fn add(self, rhs: Polynomial<T>) -> Self::Output {
        self + &rhs
    }
}

/// Subtracts two polynomials coefficient by coefficient. The result is trimmed, because the
/// leading coefficients can cancel.
impl<T: Ring> Sub<&Polynomial<T>> for &Polynomial<T> {
    type Output = Polynomial<T>;

    fn sub(self, rhs: &Polynomial<T>) -> Self::Output {
        // Subtraction is not commutative, so unlike `add` the operands cannot be swapped to start
        // from the longer one. Pad `self` with zeros to the longer length instead.
        let mut coeffs = self.0.clone();
        coeffs.resize(coeffs.len().max(rhs.0.len()), T::ZERO);
        for (coeff, other) in coeffs.iter_mut().zip(&rhs.0) {
            *coeff = *coeff - other;
        }

        Polynomial(coeffs).trim()
    }
}

impl<T: Ring> Sub<Polynomial<T>> for Polynomial<T> {
    type Output = Self;

    fn sub(self, rhs: Polynomial<T>) -> Self::Output {
        &self - &rhs
    }
}

impl<T: Ring> Sub<&Polynomial<T>> for Polynomial<T> {
    type Output = Self;

    fn sub(self, rhs: &Polynomial<T>) -> Self::Output {
        &self - rhs
    }
}

impl<T: Ring> Sub<Polynomial<T>> for &Polynomial<T> {
    type Output = Polynomial<T>;

    fn sub(self, rhs: Polynomial<T>) -> Self::Output {
        self - &rhs
    }
}

/// Negates every coefficient. In a ring `-a = 0` only when `a = 0`, so negation keeps the leading
/// coefficient nonzero and the result needs no trimming.
impl<T: Ring> Neg for &Polynomial<T> {
    type Output = Polynomial<T>;

    fn neg(self) -> Self::Output {
        Polynomial(self.0.iter().map(|coeff| -*coeff).collect())
    }
}

impl<T: Ring> Neg for Polynomial<T> {
    type Output = Self;

    // Negates in place: the polynomial is owned, so its vector can be reused.
    fn neg(mut self) -> Self::Output {
        for coeff in &mut self.0 {
            *coeff = -*coeff;
        }
        self
    }
}

impl<T: Ring> AddAssign<&Polynomial<T>> for Polynomial<T> {
    fn add_assign(&mut self, rhs: &Polynomial<T>) {
        *self = &*self + rhs;
    }
}

impl<T: Ring> SubAssign<&Polynomial<T>> for Polynomial<T> {
    fn sub_assign(&mut self, rhs: &Polynomial<T>) {
        *self = &*self - rhs;
    }
}

impl<T: Ring> MulAssign<&Polynomial<T>> for Polynomial<T> {
    fn mul_assign(&mut self, rhs: &Polynomial<T>) {
        *self = &*self * rhs;
    }
}

impl<T: Ring> MulAssign<&T> for Polynomial<T> {
    fn mul_assign(&mut self, rhs: &T) {
        *self = &*self * rhs;
    }
}
