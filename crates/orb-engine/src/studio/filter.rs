//! Bipolar DJ filter. The exact centre is bit transparent.
#[derive(Default)]
pub(super) struct Filter {
    low: f64,
    mix: f64,
    alpha: f64,
}

impl Filter {
    pub fn run<T: Copy + Into<f64>>(
        &mut self,
        data: &mut [T],
        control: u16,
        cast: impl Fn(f64) -> T,
    ) {
        if control == 500 && self.mix.abs() < 0.00001 {
            self.mix = 0.;
            self.low = data.last().map_or(0., |x| (*x).into());
            return;
        }
        let target = (control.min(1000) as f64 - 500.) / 500.;
        let hz = if target < 0. {
            18000. * 0.004f64.powf(-target)
        } else {
            25. * 360f64.powf(target)
        };
        let coeff = 1. - (-std::f64::consts::TAU * hz / 44100.).exp();
        for sample in data {
            let v = (*sample).into();
            self.mix += (target - self.mix) * 0.004;
            self.alpha += (coeff - self.alpha) * 0.004;
            self.low += (v - self.low) * self.alpha;
            if self.low.abs() < 1e-22 {
                self.low = 0.;
            }
            let wet = if self.mix < 0. {
                self.low
            } else {
                v - self.low
            };
            *sample = cast(v + (wet - v) * (self.mix.abs() * 7.).min(1.));
        }
    }
}

#[test]
fn neutral_is_transparent_and_high_pass_removes_dc() {
    let mut filter = Filter::default();
    let mut a = [0.6f64; 64];
    filter.run(&mut a, 500, |s| s);
    assert_eq!(a, [0.6; 64]);
    for _ in 0..50 {
        a.fill(0.6);
        filter.run(&mut a, 950, |s| s);
    }
    assert!(a[63].abs() < 1e-6);
}
