//! Bounded RPN matrices with real or complex scalar entries.

use super::{invalid, number::RpnNumber, value::Value, RpnError};
use std::cmp::Ordering::{Equal, Greater};

pub const MAX_AXIS: usize = 8;

#[derive(Clone, Debug)]
pub struct Matrix<N> {
    pub(crate) rows: usize,
    pub(crate) columns: usize,
    pub(crate) cells: Vec<Value<N>>,
}

struct Elimination<N> {
    determinant: Value<N>,
    right: Option<Matrix<N>>,
}

fn shape() -> RpnError {
    RpnError::new("RPN-112", "The matrix sizes do not match.")
}

fn index() -> RpnError {
    RpnError::new("RPN-113", "The matrix row or column is out of range.")
}

fn one<N: RpnNumber>() -> Result<Value<N>, RpnError> {
    Ok(Value::Real(N::parse_input("1")?.ok_or_else(invalid)?))
}

impl<N: RpnNumber> Matrix<N> {
    pub(crate) fn new(rows: usize, columns: usize, cells: Vec<Value<N>>) -> Result<Self, RpnError> {
        if !(1..=MAX_AXIS).contains(&rows) || !(1..=MAX_AXIS).contains(&columns) {
            return Err(index());
        }
        if cells.len() != rows * columns || !cells.iter().all(Value::is_scalar) {
            return Err(shape());
        }
        Ok(Self {
            rows,
            columns,
            cells,
        })
    }

    pub(crate) fn zeros(rows: usize, columns: usize) -> Result<Self, RpnError> {
        if !(1..=MAX_AXIS).contains(&rows) || !(1..=MAX_AXIS).contains(&columns) {
            return Err(index());
        }
        Self::new(rows, columns, vec![Value::zero(); rows * columns])
    }

    pub(crate) fn get(&self, row: usize, column: usize) -> Result<&Value<N>, RpnError> {
        if row >= self.rows || column >= self.columns {
            return Err(index());
        }
        self.cells
            .get(row * self.columns + column)
            .ok_or_else(index)
    }

    pub(crate) fn put(
        &mut self,
        row: usize,
        column: usize,
        value: Value<N>,
    ) -> Result<(), RpnError> {
        self.get(row, column)?;
        if !value.is_scalar() {
            return Err(invalid());
        }
        self.cells[row * self.columns + column] = value;
        Ok(())
    }

    pub(crate) fn identity(order: usize) -> Result<Self, RpnError> {
        let mut result = Self::zeros(order, order)?;
        for i in 0..order {
            result.put(i, i, one()?)?;
        }
        Ok(result)
    }

    pub(crate) fn transpose(&self) -> Result<Self, RpnError> {
        let mut out = Self::zeros(self.columns, self.rows)?;
        for row in 0..self.rows {
            for col in 0..self.columns {
                out.put(col, row, self.get(row, col)?.clone())?;
            }
        }
        Ok(out)
    }

    pub(crate) fn add_sub(&self, rhs: &Self, op: char) -> Result<Self, RpnError> {
        if self.rows != rhs.rows || self.columns != rhs.columns {
            return Err(shape());
        }
        Self::new(
            self.rows,
            self.columns,
            self.cells
                .iter()
                .zip(&rhs.cells)
                .map(|(a, b)| Value::arith(op, a, b))
                .collect::<Result<_, _>>()?,
        )
    }

    pub(crate) fn multiply(&self, rhs: &Self) -> Result<Self, RpnError> {
        if self.columns != rhs.rows {
            return Err(shape());
        }
        let mut out = Self::zeros(self.rows, rhs.columns)?;
        for row in 0..self.rows {
            for column in 0..rhs.columns {
                let mut sum = Value::zero();
                for inner in 0..self.columns {
                    let product =
                        Value::arith('*', self.get(row, inner)?, rhs.get(inner, column)?)?;
                    sum = Value::arith('+', &sum, &product)?;
                }
                out.put(row, column, sum)?;
            }
        }
        Ok(out)
    }

    pub(crate) fn scale(&self, value: &Value<N>, op: char) -> Result<Self, RpnError> {
        if !value.is_scalar() {
            return Err(invalid());
        }
        Self::new(
            self.rows,
            self.columns,
            self.cells
                .iter()
                .map(|entry| Value::arith(op, entry, value))
                .collect::<Result<_, _>>()?,
        )
    }

    pub(crate) fn swap_rows(&mut self, a: usize, b: usize) -> Result<(), RpnError> {
        self.get(a, 0)?;
        self.get(b, 0)?;
        for c in 0..self.columns {
            self.cells.swap(a * self.columns + c, b * self.columns + c);
        }
        Ok(())
    }

    pub(crate) fn scale_row(
        &mut self,
        row: usize,
        factor: &Value<N>,
        op: char,
    ) -> Result<(), RpnError> {
        for column in 0..self.columns {
            let value = Value::arith(op, self.get(row, column)?, factor)?;
            self.put(row, column, value)?;
        }
        Ok(())
    }

    pub(crate) fn add_row(
        &mut self,
        dest: usize,
        from: usize,
        factor: &Value<N>,
    ) -> Result<(), RpnError> {
        for column in 0..self.columns {
            let addend = Value::arith('*', self.get(from, column)?, factor)?;
            let value = Value::arith('+', self.get(dest, column)?, &addend)?;
            self.put(dest, column, value)?;
        }
        Ok(())
    }

    fn elimination(&self, mut rhs: Option<Self>) -> Result<Option<Elimination<N>>, RpnError> {
        if self.rows != self.columns || rhs.as_ref().is_some_and(|b| b.rows != self.rows) {
            return Err(shape());
        }
        let mut a = self.clone();
        let mut determinant = one()?;
        let mut scale = N::zero();
        for value in &self.cells {
            let magnitude = value.scalar_magnitude()?;
            if N::arith('-', &magnitude, &scale)?.sign() == Greater {
                scale = magnitude;
            }
        }
        let epsilon =
            N::parse_input(if N::DECIMAL { "1e-30" } else { "1e-13" })?.ok_or_else(invalid)?;
        let mut negative = false;
        for i in 0..self.rows {
            let mut selected = i;
            let mut largest = a.get(i, i)?.scalar_magnitude()?;
            for row in i + 1..self.rows {
                let strength = a.get(row, i)?.scalar_magnitude()?;
                if N::arith('-', &strength, &largest)?.sign() == Greater {
                    largest = strength;
                    selected = row;
                }
            }
            if largest.sign() == Equal {
                return Ok(None);
            }
            let relative_pivot = N::arith('/', &largest, &scale)?;
            if N::arith('-', &relative_pivot, &epsilon)?.sign() != Greater {
                return Err(RpnError::new(
                    "RPN-114",
                    "The matrix is too close to singular to give a reliable answer.",
                ));
            }
            if selected != i {
                a.swap_rows(selected, i)?;
                if let Some(b) = rhs.as_mut() {
                    b.swap_rows(selected, i)?;
                }
                negative = !negative;
            }
            let pivot = a.get(i, i)?.clone();
            // Solving should not fail merely because the determinant is
            // outside the range while the solution itself is in range.
            if rhs.is_none() {
                determinant = Value::arith('*', &determinant, &pivot)?;
            }
            a.scale_row(i, &pivot, '/')?;
            a.put(i, i, one()?)?;
            if let Some(b) = rhs.as_mut() {
                b.scale_row(i, &pivot, '/')?;
            }
            for row in 0..self.rows {
                if row == i {
                    continue;
                }
                let entry = a.get(row, i)?.clone();
                if entry.scalar_magnitude()?.sign() == Equal {
                    continue;
                }
                let factor = Value::arith('-', &Value::zero(), &entry)?;
                a.add_row(row, i, &factor)?;
                a.put(row, i, Value::zero())?;
                if let Some(b) = rhs.as_mut() {
                    b.add_row(row, i, &factor)?;
                }
            }
        }
        if negative {
            determinant = Value::arith('-', &Value::zero(), &determinant)?;
        }
        Ok(Some(Elimination {
            determinant,
            right: rhs,
        }))
    }

    pub(crate) fn determinant(&self) -> Result<Value<N>, RpnError> {
        Ok(self
            .elimination(None)?
            .map_or_else(Value::zero, |result| result.determinant))
    }

    pub(crate) fn solve(&self, right: Self) -> Result<Self, RpnError> {
        self.elimination(Some(right))?
            .and_then(|result| result.right)
            .ok_or_else(|| {
                RpnError::new(
                    "RPN-114",
                    "The matrix is singular. There is no unique solution.",
                )
            })
    }

    pub(crate) fn inverse(&self) -> Result<Self, RpnError> {
        self.solve(Self::identity(self.rows)?)
    }
}
