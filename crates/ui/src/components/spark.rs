use firstbeep_core::mission::Param;
use leptos::prelude::*;

use crate::state::{Topic, use_ctx};

const SECONDS: usize = 120;
const WIDTH: f32 = 96.0;
const HEIGHT: f32 = 24.0;

/// The last two minutes as a small line.
#[component]
pub fn Spark(param: Param) -> impl IntoView {
    let ctx = use_ctx();
    let path = ctx.memo(Topic::Values, move |ground| {
        let since = ground.history.last_t() - SECONDS as f64;
        outline(ground.history.since(param, since), (param.swing + param.noise) as f32 * 3.0)
    });
    view! {
        <svg class="spark" viewBox=format!("0 0 {WIDTH} {HEIGHT}") preserveAspectRatio="none" aria-hidden="true">
            <path d=move || path.get() vector-effect="non-scaling-stroke"/>
        </svg>
    }
}

/// The line as an SVG path. `usual` is the smallest range shown, so that plain
/// noise does not look like a change.
fn outline(values: &[f32], usual: f32) -> String {
    let known = || values.iter().copied().filter(|v| !v.is_nan());
    let (Some(low), Some(high)) = (known().reduce(f32::min), known().reduce(f32::max)) else {
        return String::new();
    };
    let range = (high - low).max(usual).max(1e-6);
    let middle = (high + low) / 2.0;
    let mut path = String::new();
    let mut is_drawing = false;
    for (i, value) in values.iter().enumerate().step_by(3) {
        if value.is_nan() {
            is_drawing = false;
            continue;
        }
        let x = i as f32 * WIDTH / SECONDS as f32;
        let y = HEIGHT / 2.0 - (value - middle) / range * (HEIGHT - 4.0);
        path.push_str(&format!("{}{x:.1} {y:.1}", if is_drawing { 'L' } else { 'M' }));
        is_drawing = true;
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_lift_the_pen() {
        let mut values = vec![1.0; 12];
        values[3] = f32::NAN;
        assert_eq!(outline(&values, 1.0), "M0.0 12.0M4.8 12.0L7.2 12.0");
        assert_eq!(outline(&[f32::NAN; 5], 1.0), "");
    }
}
