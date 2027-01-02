/// Os tempos, em ordem.
pub struct Summary(Vec<f64>);

impl Summary {
    pub fn new(times: impl Iterator<Item = f64>) -> Self {
        let mut all: Vec<f64> = times.collect();
        all.sort_by(f64::total_cmp);
        Self(all)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// O tempo que esta parte dos pedidos não passa.
    pub fn percentile(&self, part: f64) -> f64 {
        let last = self.0.len().saturating_sub(1);
        let at = (part * last as f64).round() as usize;
        self.0.get(at).copied().unwrap_or(0.0)
    }
}
