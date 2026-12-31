//! Draws the scene with WebGL 2: one mesh, a shadow pass, a faint reflection and the scene itself.
use super::{
    State,
    motion::{self, Mat, PEOPLE, PIECE, PIECES, V3},
};
use leptos::{html, prelude::*};
use std::{
    cell::RefCell,
    ops::Range,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use wasm_bindgen::JsCast;
use web_sys::{
    HtmlCanvasElement, WebGl2RenderingContext as Gl, WebGlFramebuffer, WebGlProgram, WebGlTexture, WebGlUniformLocation,
};

const VERTEX: &str = r"#version 300 es
layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=2) in vec3 color;
uniform mat4 view, model, light;
out vec3 at, facing, paint;
out vec4 lit;
void main() {
  vec4 p = model * vec4(position, 1.0);
  at = p.xyz;
  facing = mat3(model) * normal;
  paint = color;
  lit = light * p;
  gl_Position = view * p;
}";

const FRAGMENT: &str = r"#version 300 es
precision highp float;
precision highp sampler2DShadow;
in vec3 at, facing, paint;
in vec4 lit;
uniform sampler2DShadow shadows;
uniform vec3 eye, sun;
uniform float night;
uniform int kind; // 0 solid, 1 water, 2 reflection, 3 shadow pass
out vec4 result;
float sunlight(vec3 n) {
  vec3 p = lit.xyz * 0.5 + 0.5;
  p.z -= 0.0012 + 0.0025 * (1.0 - max(dot(n, sun), 0.0));
  float sum = 0.0;
  for (int x = -2; x <= 2; x++) for (int y = -2; y <= 2; y++)
    sum += texture(shadows, vec3(p.xy + vec2(x, y) * 1.3 / 2048.0, p.z));
  return sum / 25.0;
}
void main() {
  if (kind == 3) { result = vec4(1.0); return; }
  vec3 n = normalize(facing), v = normalize(eye - at);
  float edge = 1.0 - smoothstep(0.35, 1.0, length(at.xz / vec2(7.0, 5.0)));
  if (kind == 1) {
    float s = sunlight(vec3(0.0, 1.0, 0.0));
    result = vec4(pow(paint * mix(vec3(0.42, 0.56, 0.7), vec3(1.0), s), vec3(1.0 / 2.2)), 1.0) * edge * mix(0.62, 0.5, night);
    return;
  }
  float s = kind == 2 ? 1.0 : sunlight(n);
  float facingSun = max(dot(n, sun), 0.0);
  vec3 sky = mix(vec3(0.62, 0.66, 0.80), vec3(0.34, 0.34, 0.56), night);
  vec3 ground = mix(vec3(0.46, 0.34, 0.30), vec3(0.15, 0.17, 0.27), night);
  vec3 warm = mix(vec3(1.0, 0.86, 0.68), vec3(0.95, 0.74, 0.62), night);
  vec3 c = paint * (mix(ground, sky, n.y * 0.5 + 0.5) + warm * facingSun * s * 0.95);
  c += warm * pow(max(dot(n, normalize(sun + v)), 0.0), 48.0) * 0.22 * s;
  c += sky * pow(1.0 - max(dot(n, v), 0.0), 3.0) * 0.16;
  float a = kind == 2 ? 0.42 * exp(at.y * 0.55) * edge : 1.0;
  result = vec4(pow(min(c, vec3(1.0)), vec3(1.0 / 2.2)) * a, a);
}";

// ---------- Shapes ----------

const VIOLET: u32 = 0x8b5cf6;
const AMBER: u32 = 0xffa62b;
const PLANK: u32 = 0xffc266;
const WATER: u32 = 0x8fd3d1;
/// Clothes, skin, hair or headscarf, and whether it falls to the shoulders.
const LOOKS: [(u32, u32, u32, bool); PEOPLE] = [
    (0xe85d75, 0x8d5a3a, 0x2a1a14, true),
    (0x12908e, 0xf1c9a5, 0x1d1a1c, false),
    (0xf4f1ea, 0x5a3825, 0x17110f, false),
    (0x3d6fd6, 0xe0ac7e, 0x2fb3a6, true),
    (0xe8590c, 0xf6d7bd, 0xb5532a, true),
    (0x2f9e5b, 0x6b4229, 0xf2c14e, false),
    (0xc2447f, 0xc68a5b, 0x33211a, false),
    (0x34405c, 0xe9b98f, 0x1d1a1c, true),
];

#[derive(Default)]
struct Mesh(Vec<f32>);
impl Mesh {
    fn corner(&mut self, p: V3, n: V3, color: u32) {
        let linear = [16, 8, 0].map(|s| ((color >> s & 255) as f32 / 255.0).powf(2.2));
        self.0.extend(p.into_iter().chain(n).chain(linear));
    }
    /// A rod with round ends.
    fn rod(&mut self, a: V3, b: V3, r: f32, color: u32) {
        const AROUND: usize = 28;
        const CAP: usize = 7;
        let d: V3 = std::array::from_fn(|k| b[k] - a[k]);
        let len = d.iter().map(|x| x * x).sum::<f32>().sqrt();
        let up = if len > 1e-5 { d.map(|x| x / len) } else { [0., 1., 0.] };
        let side = if up[2].abs() < 0.9 { unit(cross(up, [0., 0., 1.])) } else { [1., 0., 0.] };
        let front = cross(side, up);
        // (outwards, upwards) of each ring, the lower cap first.
        let rings: Vec<(f32, f32, V3)> = (0..=CAP)
            .map(|i| (i as f32 / CAP as f32 - 1.0, a))
            .chain((0..=CAP).map(|i| (i as f32 / CAP as f32, b)))
            .map(|(q, base)| ((q * std::f32::consts::FRAC_PI_2).cos(), (q * std::f32::consts::FRAC_PI_2).sin(), base))
            .collect();
        let point = |(out, high, base): (f32, f32, V3), j: usize| {
            let (s, c) = (j as f32 / AROUND as f32 * std::f32::consts::TAU).sin_cos();
            let n: V3 = std::array::from_fn(|k| (side[k] * c + front[k] * s) * out + up[k] * high);
            (std::array::from_fn(|k| base[k] + n[k] * r), n)
        };
        for pair in rings.windows(2) {
            for j in 0..AROUND {
                let [p, q, u, w] =
                    [(pair[0], j), (pair[0], j + 1), (pair[1], j), (pair[1], j + 1)].map(|(ring, j)| point(ring, j));
                for (p, n) in [p, q, u, u, q, w] {
                    self.corner(p, n, color);
                }
            }
        }
    }
    fn block(&mut self, centre: V3, half: V3, color: u32) {
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for sign in [-1.0, 1.0] {
                let mut n = [0.0; 3];
                n[axis] = sign;
                for (a, b) in [(-1., -1.), (1., -1.), (-1., 1.), (-1., 1.), (1., -1.), (1., 1.)] {
                    let mut p = centre;
                    p[axis] += sign * half[axis];
                    p[u] += a * half[u];
                    p[v] += b * half[v];
                    self.corner(p, n, color);
                }
            }
        }
    }
    /// Records what `build` adds as one separately placed object.
    fn part(&mut self, build: impl FnOnce(&mut Mesh)) -> Range<i32> {
        let start = self.0.len() / 9;
        build(self);
        start as i32..(self.0.len() / 9) as i32
    }
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V3) -> V3 {
    let l = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    a.map(|x| x / l)
}

struct Parts {
    v: Range<i32>,
    k: Range<i32>,
    pieces: Vec<Range<i32>>,
    people: Vec<Range<i32>>,
    water: Range<i32>,
}

fn shapes() -> (Mesh, Parts) {
    let mut m = Mesh::default();
    let stroke = |m: &mut Mesh, a: (f32, f32), b: (f32, f32)| m.rod([a.0, a.1, 0.], [b.0, b.1, 0.], 0.42, VIOLET);
    let v = m.part(|m| {
        stroke(m, (-4.05, 4.4), (-2.7, 0.35));
        stroke(m, (-2.7, 0.35), (-1.35, 4.4));
    });
    let k = m.part(|m| {
        stroke(m, (1.7, 0.35), (1.7, 4.4));
        stroke(m, (1.7, 2.0), (3.8, 4.3));
        stroke(m, (2.2, 2.5), (3.9, 0.35));
    });
    let pieces = (0..PIECES)
        .map(|i| {
            m.part(|m| {
                let h = PIECE / 2.0;
                for x in [-h / 2.0, h / 2.0] {
                    m.block([x, 0., 0.], [h / 2.0 - 0.015, 0.06, 1.06], PLANK);
                }
                for z in [-1.06, 1.06] {
                    m.rod([-h, 0., z], [h, 0., z], 0.1, AMBER);
                    m.rod([-h, 0.78, z], [h, 0.78, z], 0.075, AMBER);
                    if i % 2 == 0 {
                        m.rod([0., 0., z], [0., 0.78, z], 0.06, AMBER);
                    }
                }
            })
        })
        .collect();
    let people = LOOKS
        .iter()
        .map(|&(clothes, skin, hair, long)| {
            m.part(|m| {
                m.rod([0., 0.15, 0.], [0., 0.52, 0.], 0.15, clothes);
                m.rod([0., 0.79, 0.], [0., 0.82, 0.], 0.13, skin);
                m.rod([0., 0.86, -0.035], [0., 0.87, -0.035], 0.137, hair);
                if long {
                    m.rod([0., 0.62, -0.06], [0., 0.85, -0.05], 0.14, hair);
                }
            })
        })
        .collect();
    let water = m.part(|m| {
        for (x, z) in [(-1., -1.), (1., -1.), (-1., 1.), (-1., 1.), (1., -1.), (1., 1.)] {
            m.corner([x * 7.0, 0., z * 5.0], [0., 1., 0.], WATER);
        }
    });
    (m, Parts { v, k, pieces, people, water })
}

// ---------- Drawing ----------

const SHADOW: i32 = 2048;

struct Scene {
    gl: Gl,
    canvas: HtmlCanvasElement,
    parts: Parts,
    shadow_target: WebGlFramebuffer,
    // Kept alive for as long as the scene is.
    _shadow_map: WebGlTexture,
    at: [WebGlUniformLocation; 6],
    light: Mat,
    time: f32,
    last: f64,
    look: (f32, f32),
    aim: (f32, f32),
    replays: u32,
    scheduled: bool,
}

fn program(gl: &Gl) -> Option<WebGlProgram> {
    let program = gl.create_program()?;
    for (kind, text) in [(Gl::VERTEX_SHADER, VERTEX), (Gl::FRAGMENT_SHADER, FRAGMENT)] {
        let shader = gl.create_shader(kind)?;
        gl.shader_source(&shader, text);
        gl.compile_shader(&shader);
        if let Some(problem) = gl.get_shader_info_log(&shader).filter(|p| !p.trim().is_empty()) {
            leptos::logging::warn!("bridge shader: {problem}");
        }
        gl.attach_shader(&program, &shader);
    }
    gl.link_program(&program);
    gl.get_program_parameter(&program, Gl::LINK_STATUS).as_bool().unwrap_or(false).then_some(program)
}

impl Scene {
    fn new(canvas: HtmlCanvasElement) -> Option<Scene> {
        let gl: Gl = canvas.get_context("webgl2").ok()??.dyn_into().ok()?;
        let program = program(&gl)?;
        gl.use_program(Some(&program));

        let (mesh, parts) = shapes();
        let bytes: Vec<u8> = mesh.0.iter().flat_map(|f| f.to_le_bytes()).collect();
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&gl.create_buffer()?));
        gl.buffer_data_with_u8_array(Gl::ARRAY_BUFFER, &bytes, Gl::STATIC_DRAW);
        for i in 0..3 {
            gl.enable_vertex_attrib_array(i);
            gl.vertex_attrib_pointer_with_i32(i, 3, Gl::FLOAT, false, 36, i as i32 * 12);
        }

        let map = gl.create_texture()?;
        gl.bind_texture(Gl::TEXTURE_2D, Some(&map));
        gl.tex_storage_2d(Gl::TEXTURE_2D, 1, Gl::DEPTH_COMPONENT24, SHADOW, SHADOW);
        for (name, value) in [
            (Gl::TEXTURE_MIN_FILTER, Gl::LINEAR),
            (Gl::TEXTURE_MAG_FILTER, Gl::LINEAR),
            (Gl::TEXTURE_WRAP_S, Gl::CLAMP_TO_EDGE),
            (Gl::TEXTURE_WRAP_T, Gl::CLAMP_TO_EDGE),
            (Gl::TEXTURE_COMPARE_MODE, Gl::COMPARE_REF_TO_TEXTURE),
        ] {
            gl.tex_parameteri(Gl::TEXTURE_2D, name, value as i32);
        }
        let shadow_target = gl.create_framebuffer()?;
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&shadow_target));
        gl.framebuffer_texture_2d(Gl::FRAMEBUFFER, Gl::DEPTH_ATTACHMENT, Gl::TEXTURE_2D, Some(&map), 0);

        gl.enable(Gl::DEPTH_TEST);
        gl.enable(Gl::BLEND);
        gl.blend_func(Gl::ONE, Gl::ONE_MINUS_SRC_ALPHA);

        // The sun stands in front, up and to the left.
        let (turn, height) = (0.62f32, 0.95f32);
        let sun = [-turn.sin() * height.cos(), height.sin(), turn.cos() * height.cos()];
        let light = Mat::scale(1.0 / 9.5, 1.0 / 7.0, -1.0 / 14.0)
            * Mat::turn_x(height)
            * Mat::turn_y(turn)
            * Mat::shift([0.0, -1.5, 0.0]);
        let [view, model, light_at, eye, night, kind] =
            ["view", "model", "light", "eye", "night", "kind"].map(|name| gl.get_uniform_location(&program, name));
        let at = [view?, model?, light_at?, eye?, night?, kind?];
        gl.uniform_matrix4fv_with_f32_array(Some(&at[2]), false, &light.0);
        gl.uniform3fv_with_f32_array(gl.get_uniform_location(&program, "sun").as_ref(), &sun);
        Some(Scene {
            gl,
            canvas,
            parts,
            shadow_target,
            _shadow_map: map,
            at,
            light,
            time: 0.0,
            last: 0.0,
            look: (0.0, 0.0),
            aim: (0.0, 0.0),
            replays: 0,
            scheduled: false,
        })
    }

    fn part(&self, model: Mat, part: &Range<i32>) {
        self.gl.uniform_matrix4fv_with_f32_array(Some(&self.at[1]), false, &model.0);
        self.gl.draw_arrays(Gl::TRIANGLES, part.start, part.end - part.start);
    }
    fn objects(&self, base: Mat) {
        let t = self.time;
        self.part(base * motion::letter(-1.0, t), &self.parts.v);
        self.part(base * motion::letter(1.0, t), &self.parts.k);
        for (i, p) in self.parts.pieces.iter().enumerate() {
            self.part(base * motion::piece(i, t), p);
        }
        if t > motion::LOCK {
            for (i, p) in self.parts.people.iter().enumerate() {
                self.part(base * motion::person(i, t), p);
            }
        }
    }

    fn draw(&self) {
        let (gl, [view, _, _, eye, night, kind]) = (&self.gl, &self.at);
        let ratio = window().device_pixel_ratio().min(2.0);
        let size = |css: i32| ((css as f64 * ratio) as u32).max(1);
        let (w, h) = (size(self.canvas.client_width()), size(self.canvas.client_height()));
        if (self.canvas.width(), self.canvas.height()) != (w, h) {
            self.canvas.set_width(w);
            self.canvas.set_height(h);
        }
        let still = Mat::scale(1.0, 1.0, 1.0);

        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&self.shadow_target));
        // A texture may not be read while it is being drawn into.
        gl.bind_texture(Gl::TEXTURE_2D, None);
        gl.viewport(0, 0, SHADOW, SHADOW);
        gl.clear(Gl::DEPTH_BUFFER_BIT);
        gl.uniform_matrix4fv_with_f32_array(Some(view), false, &self.light.0);
        gl.uniform1i(Some(kind), 3);
        self.objects(still);

        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&self._shadow_map));
        gl.viewport(0, 0, w as i32, h as i32);
        gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);
        let (from, camera) = motion::camera(w as f32 / h as f32, self.time, self.look);
        gl.uniform_matrix4fv_with_f32_array(Some(view), false, &camera.0);
        gl.uniform3fv_with_f32_array(Some(eye), &from);
        gl.uniform1f(Some(night), if prefers("(prefers-color-scheme: dark)") { 1.0 } else { 0.0 });
        gl.uniform1i(Some(kind), 2);
        self.objects(Mat::scale(1.0, -1.0, 1.0));
        gl.uniform1i(Some(kind), 1);
        gl.depth_mask(false);
        self.part(still, &self.parts.water);
        gl.depth_mask(true);
        gl.uniform1i(Some(kind), 0);
        self.objects(still);
    }
}

fn prefers(query: &str) -> bool {
    window().match_media(query).ok().flatten().is_some_and(|m| m.matches())
}
fn now() -> f64 {
    window().performance().map_or(0.0, |p| p.now())
}

/// Draws one frame and asks for the next while anything is still moving.
fn frame(scene: Rc<RefCell<Scene>>, state: RwSignal<State>, alive: Arc<AtomicBool>) {
    if !alive.load(Ordering::Relaxed) {
        return;
    }
    let moving = {
        let mut s = scene.borrow_mut();
        let time = now();
        // A hidden tab or a slow frame must not skip part of the story.
        let step = ((time - s.last) / 1000.0).clamp(0.0, 0.05) as f32;
        s.last = time;
        s.time = (s.time + step).min(motion::END);
        let ease = 1.0 - (-step * 7.0).exp();
        let (dx, dy) = (s.aim.0 - s.look.0, s.aim.1 - s.look.1);
        s.look = (s.look.0 + dx * ease, s.look.1 + dy * ease);
        s.draw();
        s.scheduled = s.time < motion::END || dx.abs() + dy.abs() > 0.002;
        let next = match s.time {
            t if t < motion::HOLD => State::Broken,
            t if t < motion::LOCK => State::Joining,
            _ => State::Connected,
        };
        if state.get_untracked() != next {
            state.set(next);
        }
        s.scheduled
    };
    if moving {
        request_animation_frame(move || frame(scene, state, alive));
    }
}

/// Starts the scene once the canvas is on the page, and wakes it for replays, pointer moves and resizing.
pub fn run(
    canvas: NodeRef<html::Canvas>,
    state: RwSignal<State>,
    replays: RwSignal<u32>,
    pointer: RwSignal<(f32, f32)>,
) {
    let alive = Arc::new(AtomicBool::new(true));
    let resized = RwSignal::new(());
    let listener = window_event_listener(leptos::ev::resize, move |_| resized.set(()));
    on_cleanup({
        let alive = alive.clone();
        move || {
            alive.store(false, Ordering::Relaxed);
            listener.remove();
        }
    });
    let kept: RefCell<Option<Rc<RefCell<Scene>>>> = RefCell::new(None);
    Effect::new(move |_| {
        let Some(canvas) = canvas.get() else { return };
        let (replay, aim) = (replays.get(), pointer.get());
        resized.track();
        let calm = prefers("(prefers-reduced-motion: reduce)");
        let mut kept = kept.borrow_mut();
        if kept.is_none() {
            let Some(mut scene) = Scene::new(canvas) else {
                state.set(State::Flat);
                return;
            };
            if calm {
                scene.time = motion::END;
            }
            *kept = Some(Rc::new(RefCell::new(scene)));
        }
        let Some(scene) = kept.clone() else { return };
        let start = {
            let mut s = scene.borrow_mut();
            if s.replays != replay {
                s.replays = replay;
                s.time = 0.0;
            }
            s.aim = if calm { (0.0, 0.0) } else { aim };
            let start = !s.scheduled;
            if start {
                s.scheduled = true;
                s.last = now();
            }
            start
        };
        if start {
            let alive = alive.clone();
            request_animation_frame(move || frame(scene, state, alive));
        }
    });
}
