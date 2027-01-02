use std::cell::RefCell;
use std::rc::Rc;

use leptos::html::{Canvas, Div};
use leptos::prelude::*;

use super::animation::Animation;
use super::pointer::Pointer;
use super::scale::TimeScale;
use super::tooltip::Tooltip;
use super::view::ChartView;
use crate::components::health_class;
use crate::state::{ChartLine, use_ctx};

/// Calls `draw` before every frame until the component is gone.
fn every_frame(draw: impl Fn() + 'static) {
    let component = StoredValue::new(());
    fn next(draw: Rc<dyn Fn()>, component: StoredValue<()>) {
        request_animation_frame(move || {
            if component.try_get_value().is_some() {
                draw();
                next(draw, component);
            }
        });
    }
    next(Rc::new(draw), component);
}

#[component]
pub fn TimeChart(
    #[prop(into)] lines: Signal<Vec<ChartLine>>,
    view: ChartView,
    /// Without packet bars and toolbar space, for stacked charts.
    #[prop(optional)]
    is_compact: bool,
) -> impl IntoView {
    let ctx = use_ctx();
    let canvas = NodeRef::<Canvas>::new();
    let live_dot = NodeRef::<Div>::new();
    let time = RwSignal::new(TimeScale::default());

    let animation = RefCell::new(Animation::new(is_compact));
    every_frame(move || {
        let Some(canvas) = canvas.get_untracked() else { return };
        let Ok(mut animation) = animation.try_borrow_mut() else { return };
        let Some(drawn) = animation.frame(ctx, view, &canvas, lines.get_untracked()) else { return };
        if let Some(dot) = live_dot.get_untracked() {
            match drawn.live_end {
                Some(end) => {
                    let place = format!("transform:translate({:.1}px,{:.1}px)", end.x, end.y);
                    let _ = dot.set_attribute("style", &place);
                    dot.set_class_name(&format!("live-dot {}", health_class(end.health)));
                }
                None => dot.set_class_name("live-dot off"),
            }
        }
        if time.get_untracked() != drawn.time {
            time.set(drawn.time);
            if !is_compact {
                view.plot_share.set(drawn.time.plot_width / drawn.time.width.max(1.0));
            }
        }
    });

    let pointer = Pointer::new(ctx, view, lines, time, is_compact);
    let is_single = Memo::new(move |_| lines.with(|l| l.len() == 1));
    let label = move || {
        let names = lines.with(|l| l.iter().map(|line| line.param.name).collect::<Vec<_>>().join(", "));
        format!(
            "{names} over time. Arrow keys read values, plus and minus zoom, Shift with arrows moves, 0 resets, \
             Enter opens a damaged or missing packet at the value being read."
        )
    };
    let selection = move || {
        pointer.selection().map(|(from, to)| {
            let seconds = (to - from) * time.get().seconds_per_pixel();
            let style = format!("left:{from:.1}px;width:{:.1}px", to - from);
            view! { <div class="brush" style=style><span>{firstbeep_core::format::span(seconds)}</span></div> }
        })
    };
    // What was measured stays in place while the chart moves.
    let measured = move || {
        let (a, b) = view.measured.get()?;
        let time = time.get();
        let (from, to) = (time.x(a).clamp(0.0, time.plot_width), time.x(b).clamp(0.0, time.plot_width));
        let style = format!("left:{from:.1}px;width:{:.1}px", to - from);
        (time.contains(a) || time.contains(b) || (a < time.t0 && b > time.t1)).then(|| {
            view! { <div class="brush ab" style=style><b>"A"</b><b>"B"</b></div> }
        })
    };
    view! {
        <div class="plot" class:compact=is_compact class:multi=move || !is_single.get()>
            <canvas
                node_ref=canvas
                tabindex="0"
                class:can-open=move || pointer.flaw.with(Option::is_some)
                role="img"
                aria-label=label
                on:pointerdown=move |e| pointer.down(&e)
                on:pointermove=move |e| pointer.moved(&e)
                on:pointerup=move |e| pointer.up(&e)
                on:pointercancel=move |e| pointer.cancel(&e)
                on:pointerleave=move |_| pointer.leave()
                on:dblclick=move |_| view.show_live(super::window::DEFAULT_SPAN)
                on:wheel=move |e| pointer.wheel(&e)
                on:blur=move |_| view.hover.set(None)
                on:keydown=move |e| pointer.key(&e)
            ></canvas>
            <div node_ref=live_dot class="live-dot off"></div>
            {selection}
            {measured}
            <Tooltip lines=lines view=view time=time pointer=pointer/>
        </div>
    }
}
