//! The welcome scene: a V and a K standing apart with a broken bridge between them. The pieces
//! join, then people walk in from both sides and meet in the middle.
#[cfg(feature = "hydrate")]
mod gl;
#[cfg(any(feature = "hydrate", test))]
mod motion;

use crate::components::{btn, icon};
use leptos::{html, prelude::*};

/// What the scene is doing. `Waiting` lasts until the browser code draws the first frame.
#[derive(Clone, Copy, PartialEq)]
pub enum State {
    Waiting,
    Broken,
    Joining,
    Connected,
    /// No WebGL here: the drawn version stays.
    Flat,
}
impl State {
    fn name(self) -> &'static str {
        match self {
            State::Waiting => "waiting",
            State::Broken => "broken",
            State::Joining => "joining",
            State::Connected => "connected",
            State::Flat => "flat",
        }
    }
}

#[component]
pub fn Bridge(label: &'static str, again: &'static str) -> impl IntoView {
    let canvas = NodeRef::<html::Canvas>::new();
    let state = RwSignal::new(State::Waiting);
    let replays = RwSignal::new(0u32);
    // Where the pointer is over the scene, from -1 to 1. The view turns a little towards it.
    let pointer = RwSignal::new((0.0f32, 0.0f32));
    #[cfg(feature = "hydrate")]
    gl::run(canvas, state, replays, pointer);

    view! {
        <div
            class="bridge relative min-h-0 w-full flex-1"
            data-state=move || state.get().name()
            on:pointermove=move |ev| {
                if let Some(el) = canvas.get_untracked() {
                    let (w, h) = (el.client_width().max(1) as f32, el.client_height().max(1) as f32);
                    pointer.set((ev.offset_x() as f32 / w * 2.0 - 1.0, ev.offset_y() as f32 / h * 2.0 - 1.0));
                }
            }
            on:pointerleave=move |_| pointer.set((0.0, 0.0))
        >
            <canvas
                node_ref=canvas
                role="img"
                aria-label=label
                class="absolute inset-0 size-full"
                on:webglcontextlost=move |_: leptos::web_sys::Event| {
                    state.try_set(State::Flat);
                }
            ></canvas>
            {drawn()}
            <button
                type="button"
                class=format!("bridge-again absolute bottom-4 left-1/2 -translate-x-1/2 {}", btn("outline", "sm"))
                disabled=move || state.get() != State::Connected
                on:click=move |_| replays.update(|n| *n += 1)
            >
                {icon("rotate-ccw", "size-4")}
                {again}
            </button>
        </div>
    }
}

/// The finished bridge as a flat drawing, for browsers without WebGL or scripts.
fn drawn() -> AnyView {
    view! {
        <svg
            viewBox="-5.2 -5 10.4 5.6"
            class="bridge-drawn pointer-events-none absolute inset-0 size-full"
            fill="none"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
        >
            <path
                stroke="var(--scene-letter)"
                stroke-width=".84"
                d="M-4.05-4.4-2.7-.35-1.35-4.4M1.7-4.4V-.35M1.7-2 3.8-4.3M2.2-2.5 3.9-.35"
            ></path>
            <path
                stroke="var(--scene-bridge)"
                stroke-width=".2"
                d="M-4.5-1.2Q0-2.3 4.5-1.2M-4.5-2Q0-3.1 4.5-2M-3.2-1.5v-.8M-1.1-1.7v-.8M1.1-1.7v-.8M3.2-1.5v-.8"
            ></path>
        </svg>
    }
    .into_any()
}
