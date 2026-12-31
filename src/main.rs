#![windows_subsystem = "windows"]
mod mesh;
use eframe::{egui, egui_glow, glow, glow::HasContext};
use std::{path::PathBuf, sync::{mpsc, Arc}, time::Instant};

const VS: &str = "#version 330
layout(location=0) in vec3 pos;
uniform vec3 center; uniform vec4 rot; uniform vec4 view; uniform vec2 opt;
out vec3 v;
void main(){
  vec3 p = pos - center;
  float x = p.x*rot.x - p.y*rot.y, y = p.x*rot.y + p.y*rot.x;
  float up = p.z*rot.z - y*rot.w, depth = y*rot.z + p.z*rot.w;
  float w = 1.0 + opt.y*depth/(opt.x*4.0);
  v = vec3(x, up, depth);
  gl_Position = vec4(x*view.x + view.z*w, up*view.y + view.w*w, depth/opt.x*0.5, w);
}";
const FS: &str = "#version 330
in vec3 v; out vec4 color;
void main(){
  vec3 n = normalize(cross(dFdx(v), dFdy(v)));
  color = vec4(vec3(0.72, 0.72, 0.76)*(0.25 + 0.75*abs(n.z)), 1.0);
}";

#[derive(Clone)]
struct Gpu { program: glow::Program, vao: glow::VertexArray, vbo: glow::Buffer, count: i32, center: [f32; 3], radius: f32 }

fn upload(gl: &glow::Context, tris: &[[mesh::V; 3]]) -> Result<Gpu, String> {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for t in tris { for v in t { for k in 0..3 { lo[k] = lo[k].min(v[k]); hi[k] = hi[k].max(v[k]); } } }
    let center: [f32; 3] = std::array::from_fn(|k| (lo[k] + hi[k]) / 2.0);
    let radius = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f32>().sqrt().max(1e-6) / 2.0;
    // [[f32; 3]; 3] is plain data with no padding, so it can go to the GPU without another copy
    let bytes = unsafe { std::slice::from_raw_parts(tris.as_ptr() as *const u8, std::mem::size_of_val(tris)) };
    unsafe {
        let program = gl.create_program()?;
        for (kind, src) in [(glow::VERTEX_SHADER, VS), (glow::FRAGMENT_SHADER, FS)] {
            let s = gl.create_shader(kind)?;
            gl.shader_source(s, src);
            gl.compile_shader(s);
            if !gl.get_shader_compile_status(s) { return Err(gl.get_shader_info_log(s)); }
            gl.attach_shader(program, s);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) { return Err(gl.get_program_info_log(program)); }
        let vao = gl.create_vertex_array()?;
        gl.bind_vertex_array(Some(vao));
        let vbo = gl.create_buffer()?;
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
        let failed = gl.get_error() != glow::NO_ERROR;
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 12, 0);
        gl.bind_vertex_array(None);
        if failed { return Err("Memori GPU tidak cukup untuk model ini".into()); }
        Ok(Gpu { program, vao, vbo, count: (tris.len() * 3) as i32, center, radius })
    }
}

type Loaded = Result<(String, Vec<[mesh::V; 3]>), String>;

#[derive(Default)]
struct App { job: Option<mpsc::Receiver<Loaded>>, gpu: Option<Gpu>, info: String, error: String, started: Option<Instant>, yaw: f32, pitch: f32, zoom: f32, pan: egui::Vec2, ortho: bool }

impl App {
    fn open(&mut self, path: PathBuf, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.job = Some(rx);
        self.error.clear();
        self.started = Some(Instant::now());
        std::thread::spawn(move || {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let _ = tx.send(mesh::load(&path).map(|t| (name, t)));
            ctx.request_repaint();
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone())) { self.open(p, ctx); }
        if ctx.input(|i| i.key_pressed(egui::Key::P)) { self.ortho = !self.ortho; }
        if let Some(Ok(res)) = self.job.as_ref().map(|j| j.try_recv()) {
            self.job = None;
            if let Some(gl) = frame.gl() {
                if let Some(old) = self.gpu.take() { unsafe { gl.delete_buffer(old.vbo); gl.delete_vertex_array(old.vao); gl.delete_program(old.program); } }
                match res.and_then(|(name, t)| upload(gl, &t).map(|g| (name, t.len(), g))) {
                    Ok((name, n, g)) => {
                        let secs = self.started.map_or(0.0, |s| s.elapsed().as_secs_f32());
                        self.info = format!("{name}   |   {n} triangle   |   dimuat {secs:.1} dtk");
                        self.gpu = Some(g);
                        self.zoom = 1.0;
                        self.pan = egui::Vec2::ZERO;
                    }
                    Err(e) => { self.info.clear(); self.error = e; }
                }
            }
        }
        egui::TopBottomPanel::top("bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Buka STL / OBJ").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Model", &["stl", "obj"]).pick_file() { self.open(p, ctx); }
                }
                if ui.button(if self.ortho { "Orthographic" } else { "Perspective" }).clicked() { self.ortho = !self.ortho; }
                if self.job.is_some() { ui.spinner(); ui.label("Memuat..."); }
                ui.label(&self.info);
                ui.colored_label(egui::Color32::RED, &self.error);
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            let (resp, painter) = ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
            let d = resp.drag_delta();
            let size = resp.rect.size().max(egui::vec2(1.0, 1.0));
            if resp.dragged_by(egui::PointerButton::Primary) && !ctx.input(|i| i.modifiers.shift) {
                self.yaw += d.x * 0.01;
                self.pitch = (self.pitch + d.y * 0.01).clamp(-1.57, 1.57);
            } else if resp.dragged() {
                self.pan += egui::vec2(d.x * 2.0 / size.x, -d.y * 2.0 / size.y);
            }
            if resp.hovered() { self.zoom = (self.zoom * (ctx.input(|i| i.smooth_scroll_delta.y) * 0.002).exp()).clamp(0.05, 200.0); }
            let Some(g) = self.gpu.clone() else {
                painter.text(resp.rect.center(), egui::Align2::CENTER_CENTER, "Drop file STL / OBJ ke sini", egui::FontId::proportional(18.0), egui::Color32::GRAY);
                return;
            };
            let fit = self.zoom * 0.9 * size.min_elem() / g.radius;
            let view = [fit / size.x, fit / size.y, self.pan.x, self.pan.y];
            let (sy, cy) = self.yaw.sin_cos();
            let (sp, cp) = self.pitch.sin_cos();
            let persp = if self.ortho { 0.0 } else { 1.0 };
            let callback = egui_glow::CallbackFn::new(move |_, p| unsafe {
                let gl = p.gl();
                gl.enable(glow::DEPTH_TEST);
                gl.depth_func(glow::LESS);
                gl.depth_mask(true);
                gl.clear(glow::DEPTH_BUFFER_BIT);
                gl.use_program(Some(g.program));
                let loc = |n: &str| gl.get_uniform_location(g.program, n);
                gl.uniform_3_f32(loc("center").as_ref(), g.center[0], g.center[1], g.center[2]);
                gl.uniform_4_f32(loc("rot").as_ref(), cy, sy, cp, sp);
                gl.uniform_4_f32(loc("view").as_ref(), view[0], view[1], view[2], view[3]);
                gl.uniform_2_f32(loc("opt").as_ref(), g.radius, persp);
                gl.bind_vertex_array(Some(g.vao));
                gl.draw_arrays(glow::TRIANGLES, 0, g.count);
                gl.bind_vertex_array(None);
                gl.disable(glow::DEPTH_TEST);
            });
            painter.add(egui::PaintCallback { rect: resp.rect, callback: Arc::new(callback) });
        });
    }
}

fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions { depth_buffer: 24, viewport: egui::ViewportBuilder::default().with_maximized(true), ..Default::default() };
    eframe::run_native("ATHENA Viewer", opts, Box::new(|cc| {
        let mut app = App { yaw: 0.6, pitch: -0.4, zoom: 1.0, ..Default::default() };
        if let Some(p) = std::env::args_os().nth(1) { app.open(p.into(), &cc.egui_ctx); }
        Ok(Box::new(app))
    }))
}
