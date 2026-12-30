//! Fixed-size sample history. No heap allocation, no animation, unknowns are gaps.
pub const HISTORY_LEN: usize = 60;

#[derive(Clone)]
pub struct History {
    samples: [Option<f32>; HISTORY_LEN],
    head: usize,
    len: usize,
}
impl Default for History {
    fn default() -> Self {
        Self { samples: [None; HISTORY_LEN], head: 0, len: 0 }
    }
}
impl History {
    pub fn push(&mut self, value: Option<f64>) {
        self.samples[self.head] = value.filter(|v| v.is_finite()).map(|v| v.clamp(0.0,100.0) as f32);
        self.head = (self.head + 1) % HISTORY_LEN;
        self.len = (self.len + 1).min(HISTORY_LEN);
    }
    pub fn clear(&mut self) { *self = Self::default(); }
    pub fn iter(&self) -> impl Iterator<Item = (usize, Option<f32>)> + '_ {
        let start = (self.head + HISTORY_LEN - self.len) % HISTORY_LEN;
        (0..self.len).map(move |i| (HISTORY_LEN - self.len + i, self.samples[(start + i) % HISTORY_LEN]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_and_ordered() {
        let mut h = History::default();
        for i in 0..80 { h.push(Some(i as f64)); }
        let v: Vec<_> = h.iter().collect();
        assert_eq!(v.len(), HISTORY_LEN);
        assert_eq!(v[0], (0, Some(20.0)));
        assert_eq!(v[59], (59, Some(79.0)));
    }
    #[test]
    fn invalid_samples_are_gaps_and_reset_is_empty() {
        let mut h = History::default();
        h.push(Some(120.0));
        h.push(Some(f64::NAN));
        assert_eq!(h.iter().collect::<Vec<_>>(), [(58, Some(100.0)), (59, None)]);
        h.clear();
        assert_eq!(h.iter().count(), 0);
    }
}
