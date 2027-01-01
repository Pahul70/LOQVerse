use crate::input::{instances, Counter};
// Windows reports energy-meter Power counters in milliwatts. These domains
// overlap package power and must never be added to the system total.
#[derive(Default)]
pub struct Domains(Vec<(&'static str, Counter)>);
impl Domains {
    pub fn open() -> Self {
        let mut domains = Vec::new();
        for (path, name) in instances("Energy Meter") {
            let label = match name.as_str() {
                "rapl_package0_pp0" => "CPU cores · inside package",
                "rapl_package0_pp1" => "Integrated graphics · inside package",
                "rapl_package0_dram" => "Memory · DRAM",
                _ => continue,
            };
            if let Some(c) = Counter::open(&path, 0.001) {
                domains.push((label, c));
            }
        }
        Self(domains)
    }
    pub fn append(&self, rows: &mut Vec<(String, f32)>) {
        for (label, counter) in &self.0 {
            if let Some(w) = counter.watts() {
                rows.push((label.to_string(), w));
            }
        }
    }
}
