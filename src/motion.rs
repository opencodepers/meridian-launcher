//! Meridian motion helpers.
//!
//! Flight times and two curves from the Meridian design system:
//! - micro 90ms: button lift and other small state changes.
//! - default 190ms: tooltips and surface-level feedback.
//! - larger 320ms: panels and dialogs.
//! - ease: cubic-bezier(0.16, 1, 0.3, 1).
//! - snap: cubic-bezier(0.34, 1.56, 0.64, 1).

use std::time::Duration;

use eframe::egui::{self, Id};

pub const DUR_MICRO: f32 = 0.090;
pub const DUR_DEFAULT: f32 = 0.190;
pub const DUR_LARGE: f32 = 0.320;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    Ease,
    Snap,
}

/// Evaluate a CSS-style cubic-bezier curve at x in 0..=1.
pub fn cubic_bezier(p1x: f32, p1y: f32, p2x: f32, p2y: f32, x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let curve_x = |t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * p1x + 3.0 * u * t * t * p2x + t * t * t
    };
    let curve_y = |t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * p1y + 3.0 * u * t * t * p2y + t * t * t
    };

    // x(t) is monotonic for the curves used here, so bisection is enough.
    let mut low = 0.0_f32;
    let mut high = 1.0_f32;
    for _ in 0..20 {
        let mid = (low + high) * 0.5;
        if curve_x(mid) < x {
            low = mid;
        } else {
            high = mid;
        }
    }
    curve_y((low + high) * 0.5)
}

/// Standard ease: cubic-bezier(0.16, 1, 0.3, 1).
pub fn ease(x: f32) -> f32 {
    cubic_bezier(0.16, 1.0, 0.3, 1.0, x)
}

/// Snap curve with a small overshoot: cubic-bezier(0.34, 1.56, 0.64, 1).
pub fn snap(x: f32) -> f32 {
    cubic_bezier(0.34, 1.56, 0.64, 1.0, x)
}

#[derive(Clone, Copy, Debug, Default)]
struct Anim {
    from: f32,
    target: f32,
    start: f64,
    value: f32,
    primed: bool,
}

/// Move an animated value toward `target` along `curve` over `duration`
/// seconds. The first call primes the value at `target`, so a freshly shown
/// frame is never mid-transition. While moving, a repaint is requested.
pub fn animate(ctx: &egui::Context, id: Id, target: f32, duration: f32, curve: Curve) -> f32 {
    let now = ctx.input(|input| input.time);
    let mut anim = ctx
        .data_mut(|data| data.get_temp::<Anim>(id))
        .unwrap_or_default();

    if !anim.primed {
        anim = Anim {
            from: target,
            target,
            start: now,
            value: target,
            primed: true,
        };
    } else if (anim.target - target).abs() > 0.0005 {
        anim.from = anim.value;
        anim.target = target;
        anim.start = now;
    }

    let span = (now - anim.start) as f32;
    let progress = if duration <= 0.0 {
        1.0
    } else {
        (span / duration).clamp(0.0, 1.0)
    };
    let eased = match curve {
        Curve::Ease => ease(progress),
        Curve::Snap => snap(progress),
    };
    anim.value = anim.from + (anim.target - anim.from) * eased;

    let moving = progress < 1.0;
    if moving {
        ctx.request_repaint_after(Duration::from_millis(16));
    } else {
        anim.value = anim.target;
    }

    ctx.data_mut(|data| data.insert_temp(id, anim));
    anim.value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_hit_their_endpoints_and_shapes() {
        for curve in [ease, snap] {
            assert!((curve(0.0) - 0.0).abs() < 1e-4);
            assert!((curve(1.0) - 1.0).abs() < 1e-4);
        }
        // The ease curve is fast out of the gate and never overshoots.
        assert!(ease(0.25) > 0.5);
        let mut previous = 0.0;
        for step in 1..=20 {
            let value = ease(step as f32 / 20.0);
            assert!(value + 1e-4 >= previous);
            previous = value;
        }
        // The snap curve overshoots 1 before settling.
        let peak = (1..=99)
            .map(|step| snap(step as f32 / 100.0))
            .fold(1.0_f32, f32::max);
        assert!(peak > 1.02, "snap peak was {peak}");
        assert!(snap(0.25) > 0.5);
    }
}
