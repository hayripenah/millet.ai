use crate::TensorError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i8)]
pub enum TernaryValue {
    Neg = -1,
    Zero = 0,
    Pos = 1,
}

impl TernaryValue {
    pub fn from_i8(v: i8) -> Option<Self> {
        match v {
            -1 => Some(Self::Neg),
            0 => Some(Self::Zero),
            1 => Some(Self::Pos),
            _ => None,
        }
    }

    #[inline]
    pub fn as_f32(self) -> f32 {
        self as i8 as f32
    }
}

// 1.58-bit packed: 2 bits/weight in u64 lanes (00=0, 01=+1, 10=-1, 11 unused)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TernaryMat {
    rows: usize,
    cols: usize,
    packed: Vec<u64>,
}

impl TernaryMat {
    pub fn zeros(rows: usize, cols: usize) -> Self {
        let bits = rows.saturating_mul(cols).saturating_mul(2);
        let words = bits.div_ceil(64);
        Self {
            rows,
            cols,
            packed: vec![0; words],
        }
    }

    pub fn from_values(rows: usize, cols: usize, values: &[TernaryValue]) -> Result<Self, TensorError> {
        if values.len() != rows.saturating_mul(cols) {
            return Err(TensorError::ShapeMismatch);
        }
        let mut mat = Self::zeros(rows, cols);
        for (idx, value) in values.iter().copied().enumerate() {
            mat.set(idx / cols, idx % cols, value);
        }
        Ok(mat)
    }

    pub fn from_packed(rows: usize, cols: usize, packed: Vec<u64>) -> Result<Self, TensorError> {
        let words = rows.saturating_mul(cols).saturating_mul(2).div_ceil(64);
        if packed.len() != words {
            return Err(TensorError::ShapeMismatch);
        }
        Ok(Self { rows, cols, packed })
    }

    pub fn packed(&self) -> &[u64] {
        &self.packed
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn get(&self, row: usize, col: usize) -> TernaryValue {
        let idx = row * self.cols + col;
        let bit = idx * 2;
        let word = self.packed[bit / 64];
        let shift = bit % 64;
        match (word >> shift) & 0b11 {
            0b01 => TernaryValue::Pos,
            0b10 => TernaryValue::Neg,
            _ => TernaryValue::Zero,
        }
    }

    pub fn set(&mut self, row: usize, col: usize, value: TernaryValue) {
        let idx = row * self.cols + col;
        let bit = idx * 2;
        let word_i = bit / 64;
        let shift = bit % 64;
        let code: u64 = match value {
            TernaryValue::Zero => 0b00,
            TernaryValue::Pos => 0b01,
            TernaryValue::Neg => 0b10,
        };
        let mask = !(0b11u64 << shift);
        self.packed[word_i] = (self.packed[word_i] & mask) | (code << shift);
    }

    pub fn gemv(&self, x: &[f32], y: &mut [f32]) -> Result<(), TensorError> {
        if x.len() != self.cols || y.len() != self.rows {
            return Err(TensorError::ShapeMismatch);
        }
        for r in 0..self.rows {
            let mut acc = 0.0_f32;
            for c in 0..self.cols {
                acc += self.get(r, c).as_f32() * x[c];
            }
            y[r] = acc;
        }
        Ok(())
    }
}
