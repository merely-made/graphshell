struct Globals {
    offset: vec2<f32>,
    viewport: vec2<f32>,
    zoom: f32,
    tilt: f32,
    sin_yaw: f32,
    cos_yaw: f32,
    scale: f32,
    quiet: f32,
    pad0: f32,
    pad1: f32,
    caption: vec4<f32>,
}

struct Attr {
    half_side: f32,
    lift: f32,
    color: u32,
    flagword: u32,
}

struct Link {
    end_a: u32,
    end_b: u32,
    color: u32,
    shape: u32,
}

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<storage, read> positions: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> attrs: array<Attr>;
@group(0) @binding(3) var<storage, read> body_order: array<u32>;
@group(0) @binding(4) var<storage, read> links: array<Link>;
@group(0) @binding(5) var<storage, read> arrows: array<u32>;

const FLAG_VISIBLE: u32 = 1u;
const FLAG_BODY: u32 = 2u;
const FLAG_LINKED: u32 = 4u;
const FLAG_LOUD: u32 = 8u;
const FLAG_HOLLOW: u32 = 16u;
const FLAG_UNDERLINE: u32 = 32u;

const LINK_BEFORE: u32 = 1u;
const LINK_AFTER: u32 = 2u;
const LINK_SELECTED: u32 = 4u;

const PAIR_OFFSET: f32 = 3.0;
const LINE: f32 = 2.0;

fn project(p: vec2<f32>, lift: f32) -> vec2<f32> {
    let rx = p.x * g.cos_yaw - p.y * g.sin_yaw;
    let ry = p.x * g.sin_yaw + p.y * g.cos_yaw;
    return vec2<f32>(
        rx * g.zoom + g.offset.x,
        ry * g.tilt * g.zoom + g.offset.y - lift * g.zoom,
    );
}

fn to_clip(px: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(px.x / g.viewport.x * 2.0 - 1.0, 1.0 - px.y / g.viewport.y * 2.0, 0.0, 1.0);
}

fn unpack(c: u32) -> vec4<f32> {
    return vec4<f32>(
        f32(c & 255u),
        f32((c >> 8u) & 255u),
        f32((c >> 16u) & 255u),
        f32(c >> 24u),
    ) / 255.0;
}

fn flags_of(row: u32) -> u32 {
    return (attrs[row].flagword >> 2u) & 255u;
}

fn cover(sd: f32) -> f32 {
    return clamp(0.5 - sd * g.scale, 0.0, 1.0);
}

fn over(dst: vec4<f32>, rgb: vec3<f32>, a: f32) -> vec4<f32> {
    return vec4<f32>(rgb * a + dst.rgb * (1.0 - a), a + dst.a * (1.0 - a));
}

struct NodeOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    @location(2) @interpolate(flat) half_px: f32,
    @location(3) @interpolate(flat) flagword: u32,
}

@vertex
fn vs_node(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> NodeOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    );
    let row = body_order[ii];
    let a = attrs[row];
    var out: NodeOut;
    out.flagword = a.flagword;
    out.color = unpack(a.color);
    out.half_px = a.half_side * g.zoom;
    out.local = vec2<f32>(0.0);
    let bits = flags_of(row);
    if ((bits & FLAG_VISIBLE) == 0u || (bits & FLAG_BODY) == 0u) {
        out.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        return out;
    }
    let ring = f32((a.flagword >> 10u) & 15u) * 0.25 * g.zoom;
    out.local = corners[vi] * (out.half_px + ring + 1.0 / g.scale);
    out.pos = to_clip(project(positions[row].xy, a.lift) + out.local);
    return out;
}

fn body_distance(p: vec2<f32>, half_px: f32, shape: u32, radius_fraction: f32) -> f32 {
    if (shape == 1u) {
        return (abs(p.x) + abs(p.y) - half_px) * 0.70710678;
    }
    if (shape == 2u) {
        return max(abs(p.x) - half_px, (abs(p.y) + 0.5 * abs(p.x) - half_px) * 0.89442719);
    }
    let r = radius_fraction * half_px;
    let q = abs(p) - vec2<f32>(half_px - r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fs_node(in: NodeOut) -> @location(0) vec4<f32> {
    let shape = in.flagword & 3u;
    let bits = (in.flagword >> 2u) & 255u;
    let ring = f32((in.flagword >> 10u) & 15u) * 0.25 * g.zoom;
    let radius_fraction = f32((in.flagword >> 16u) & 255u) / 255.0;
    let sd = body_distance(in.local, in.half_px, shape, radius_fraction);
    let inside = cover(sd);
    let line = LINE * g.zoom;
    var out = vec4<f32>(0.0);
    if (ring > 0.0) {
        out = over(out, g.caption.rgb, in.color.a * cover(sd - ring));
    }
    if ((bits & FLAG_HOLLOW) != 0u) {
        out = over(out, g.caption.rgb, in.color.a * inside * (1.0 - cover(sd + line)));
    } else {
        out = over(out, in.color.rgb, in.color.a * inside);
    }
    if ((bits & FLAG_UNDERLINE) != 0u) {
        let foot = cover(in.half_px - line - in.local.y);
        out = over(out, g.caption.rgb, in.color.a * inside * foot);
    }
    return out;
}

struct LineOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    @location(2) @interpolate(flat) half_width: f32,
    @location(3) @interpolate(flat) span: f32,
}

fn no_line() -> LineOut {
    var out: LineOut;
    out.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    return out;
}

fn line(vi: u32, from_world: vec2<f32>, to_world: vec2<f32>, color: vec4<f32>, width: f32) -> LineOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    );
    let a = project(from_world, 0.0);
    let b = project(to_world, 0.0);
    let span = length(b - a);
    let along = (b - a) / max(span, 0.0001);
    let across = vec2<f32>(-along.y, along.x);
    let pixel = 1.0 / g.scale;
    let width_px = width * g.zoom;
    var out: LineOut;
    out.color = vec4<f32>(color.rgb, color.a * min(width_px / pixel, 1.0));
    out.half_width = max(width_px, pixel) * 0.5;
    out.span = span;
    let reach = out.half_width + pixel;
    let c = corners[vi];
    out.at = vec2<f32>(mix(-reach, span + reach, c.x), c.y * reach);
    out.pos = to_clip(a + along * out.at.x + across * out.at.y);
    return out;
}

struct Drawn {
    a: vec2<f32>,
    b: vec2<f32>,
    share: f32,
    seen: bool,
}

fn drawn_link(l: Link) -> Drawn {
    let fa = flags_of(l.end_a);
    let fb = flags_of(l.end_b);
    let bits = l.shape >> 16u;
    let a = positions[l.end_a].xy;
    let b = positions[l.end_b].xy;
    let along = b - a;
    var side = 0.0;
    if ((bits & LINK_BEFORE) != 0u) {
        side = -PAIR_OFFSET;
    } else if ((bits & LINK_AFTER) != 0u) {
        side = PAIR_OFFSET;
    }
    let shift = vec2<f32>(-along.y, along.x) * (side / max(length(along), 0.0001));
    let loud = ((fa | fb) & FLAG_LOUD) != 0u || (bits & LINK_SELECTED) != 0u;
    var out: Drawn;
    out.a = a + shift;
    out.b = b + shift;
    out.share = select(g.quiet, 1.0, loud);
    out.seen = (fa & fb & FLAG_LINKED) != 0u;
    return out;
}

@vertex
fn vs_link(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> LineOut {
    let l = links[ii];
    let d = drawn_link(l);
    if (!d.seen) {
        return no_line();
    }
    var color = unpack(l.color);
    var width = f32(l.shape & 65535u) / 4096.0;
    if (d.share < 1.0) {
        color.a *= d.share;
        width = 1.0;
    }
    return line(vi, d.a, d.b, color, width);
}

@vertex
fn vs_arrow(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> LineOut {
    let code = arrows[ii];
    let l = links[code >> 2u];
    let kind = code & 3u;
    let d = drawn_link(l);
    let span = length(d.b - d.a);
    if (!d.seen || d.share < 1.0 || span <= 0.0001) {
        return no_line();
    }
    let color = unpack(l.color);
    let along = (d.b - d.a) / span;
    let across = vec2<f32>(-along.y, along.x);
    let second = vi >= 6u;
    if (kind == 2u) {
        if (second) {
            return no_line();
        }
        let middle = (d.a + d.b) * 0.5;
        return line(vi, middle - across * 3.0, middle + across * 3.0, color, 2.0);
    }
    let forward = kind == 0u;
    let tip = mix(d.a, d.b, select(0.28, 0.72, forward));
    let back = tip - along * select(-7.0, 7.0, forward);
    let wing = back + across * select(-3.5, 3.5, second);
    return line(vi % 6u, tip, wing, color, 1.8);
}

@fragment
fn fs_line(in: LineOut) -> @location(0) vec4<f32> {
    let past = max(max(-in.at.x, in.at.x - in.span), 0.0);
    let a = in.color.a * cover(length(vec2<f32>(past, in.at.y)) - in.half_width);
    return vec4<f32>(in.color.rgb * a, a);
}
