//! Riftlight patch: wheel motion along one axis.

/// Exact critically damped spring step. The velocity is in pixels per
/// second. A single tick covers about 99% of its distance in 160 ms.
pub(crate) fn step(distance: f32, velocity: &mut f32, seconds: f32) -> f32 {
    const RATE: f32 = 1. / 0.024;
    // Drop momentum on reversal and cap it when the target moves closer
    // so the animation never travels past the requested position.
    let limit = distance * RATE;
    let start = velocity.clamp(limit.min(0.), limit.max(0.));
    let change = (limit - start) * seconds;
    let decay = (-seconds * RATE).exp();
    *velocity = (start + change * RATE) * decay;
    distance - (distance + change) * decay
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_position_at_different_refresh_rates() {
        let travel = |hz: usize| {
            let mut position = 0.;
            let mut velocity = 0.;
            for _ in 0..hz / 10 {
                position += step(100. - position, &mut velocity, 1. / hz as f32);
            }
            position
        };
        assert!((travel(60) - travel(180)).abs() < 0.001);
        assert!((90.0..95.0).contains(&travel(180)));
    }

    #[test]
    fn added_ticks_keep_momentum_and_reversals_change_direction_immediately() {
        let mut velocity = 0.;
        let first = step(100., &mut velocity, 0.01);
        let next = step(200. - first, &mut velocity, 0.01);
        assert!(next > step(200. - first, &mut 0., 0.01));
        assert!((0.0..1.0).contains(&step(1., &mut velocity, 0.01)));
        assert!(step(-100., &mut velocity, 0.01) < 0.);
        assert_eq!(step(0., &mut velocity, 0.01), 0.);
    }
}
