//! Tiny cached beveled glyph geometry. Fonts are AT the checked-in OFL face,
//! not user data. Cap fill uses a nonzero winding slab decomposition so
//! inner counters and overlapping paths remain correct.
use ttf_parser::{Face, OutlineBuilder};
type Pt = [f32; 2];
const RADIUS: f32 = 0.416;
// True relief, sized to read at the fixed 2.5D camera without broadening
// the Han cap. The rounded side remains substantially thinner than a stroke.
const CAP_RISE: f32 = 0.030;
// Rounded shoulder lies chiefly *inside* the original font outline.
const CAP_INSET: f32 = 0.0090;
const FOOT_BEVEL: f32 = 0.0025;
pub const CONTACT_SIDE: usize = 160;
const EPS: f32 = 0.000001;
#[derive(Default)]
struct Outline {
    contours: Vec<Vec<Pt>>,
    current: Vec<Pt>,
}
impl Outline {
    fn finish(&mut self) {
        if self.current.len() > 2 {
            if self.current.first() == self.current.last() {
                self.current.pop();
            }
            self.contours.push(std::mem::take(&mut self.current));
        } else {
            self.current.clear();
        }
    }
    fn push(&mut self, p: Pt) {
        if self.current.last() != Some(&p) {
            self.current.push(p);
        }
    }
    fn pen(&self) -> Pt {
        *self.current.last().expect("outline starts with move")
    }
}
impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.finish();
        self.push([x, -y]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.push([x, -y]);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let p = self.pen();
        let q = [x1, -y1];
        let r = [x, -y];
        for i in 1..=5 {
            let t = i as f32 / 5.;
            let u = 1. - t;
            self.push([
                u * u * p[0] + 2. * u * t * q[0] + t * t * r[0],
                u * u * p[1] + 2. * u * t * q[1] + t * t * r[1],
            ]);
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let p = self.pen();
        let q = [x1, -y1];
        let r = [x2, -y2];
        let s = [x, -y];
        for i in 1..=7 {
            let t = i as f32 / 7.;
            let u = 1. - t;
            self.push([
                u * u * u * p[0] + 3. * u * u * t * q[0] + 3. * u * t * t * r[0] + t * t * t * s[0],
                u * u * u * p[1] + 3. * u * u * t * q[1] + 3. * u * t * t * r[1] + t * t * t * s[1],
            ]);
        }
    }
    fn close(&mut self) {
        self.finish();
    }
}
#[derive(Clone, Copy)]
struct Edge {
    a: Pt,
    b: Pt,
}
fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
fn add(a: Pt, b: Pt) -> Pt {
    [a[0] + b[0], a[1] + b[1]]
}
fn mul(a: Pt, s: f32) -> Pt {
    [a[0] * s, a[1] * s]
}
fn cross(a: Pt, b: Pt) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}
fn dot(a: Pt, b: Pt) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
fn len(a: Pt) -> f32 {
    a[0].hypot(a[1])
}
fn unit(a: Pt) -> Pt {
    let d = len(a);
    if d > EPS { mul(a, 1. / d) } else { [0., 0.] }
}
impl Edge {
    fn x_at(self, z: f32) -> f32 {
        self.a[0] + (self.b[0] - self.a[0]) * (z - self.a[1]) / (self.b[1] - self.a[1])
    }
    fn crosses(self, z: f32) -> bool {
        z > self.a[1].min(self.b[1]) && z < self.a[1].max(self.b[1])
    }
    fn wind(self) -> i32 {
        if self.b[1] > self.a[1] { 1 } else { -1 }
    }
}
fn edges(c: &[Vec<Pt>]) -> Vec<Edge> {
    c.iter()
        .flat_map(|p| {
            p.iter().enumerate().filter_map(|(i, &a)| {
                let b = p[(i + 1) % p.len()];
                (len(sub(a, b)) > EPS).then_some(Edge { a, b })
            })
        })
        .collect()
}
fn winding(p: Pt, es: &[Edge]) -> i32 {
    es.iter()
        .filter(|e| {
            ((e.a[1] <= p[1] && e.b[1] > p[1]) || (e.b[1] <= p[1] && e.a[1] > p[1]))
                && e.x_at(p[1]) > p[0]
        })
        .map(|e| e.wind())
        .sum()
}
/// Simplify flattened outline segments by a subpixel world-space bound.
/// At a 54px board pitch the error is under 0.06px. Retain both contour
/// arcs, including small counters; never substitute a per-pixel mesh.
fn simplify_arc(p: &[Pt], tol: f32, out: &mut Vec<Pt>) {
    if p.len() <= 2 {
        if let Some(&a) = p.first() {
            out.push(a);
        }
        return;
    }
    let a = p[0];
    let b = p[p.len() - 1];
    let d = sub(b, a);
    let dd = dot(d, d).max(EPS * EPS);
    let (mut best, mut split) = (0., 0);
    for (i, &q) in p.iter().enumerate().skip(1).take(p.len() - 2) {
        let t = (dot(sub(q, a), d) / dd).clamp(0., 1.);
        let dist = len(sub(q, add(a, mul(d, t))));
        if dist > best {
            best = dist;
            split = i;
        }
    }
    if best > tol {
        simplify_arc(&p[..=split], tol, out);
        simplify_arc(&p[split..], tol, out);
    } else {
        out.push(a);
    }
}
fn simplify_closed(p: &mut Vec<Pt>) {
    if p.len() < 8 {
        return;
    }
    let split = (1..p.len())
        .max_by(|&i, &j| len(sub(p[i], p[0])).total_cmp(&len(sub(p[j], p[0]))))
        .unwrap();
    let mut tail = p[split..].to_vec();
    tail.push(p[0]);
    let mut q = Vec::new();
    simplify_arc(&p[..=split], 0.00092, &mut q);
    simplify_arc(&tail, 0.00092, &mut q);
    if q.len() >= 3 {
        *p = q;
    }
}
// The physical host face is convex. Limit contour-side lengths, and cap
// trapezoid width/height, so an interpolated planar chord never cuts the
// underlying dome. This is geometric error control, not sampled pixels.
const MAX_SURFACE_SPAN: f32 = 0.12;
fn subdivide_closed(p: &mut Vec<Pt>) {
    let mut q = Vec::new();
    for (i, &a) in p.iter().enumerate() {
        let b = p[(i + 1) % p.len()];
        let d = sub(b, a);
        let steps = (len(d) / MAX_SURFACE_SPAN).ceil().max(1.) as usize;
        for j in 0..steps {
            q.push(add(a, mul(d, j as f32 / steps as f32)));
        }
    }
    *p = q;
}
fn normalize(c: &mut [Vec<Pt>]) {
    let mut lo = [f32::INFINITY; 2];
    let mut hi = [f32::NEG_INFINITY; 2];
    for p in c.iter().flatten() {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let center = mul(add(lo, hi), 0.5);
    let max = c
        .iter()
        .flatten()
        .map(|p| len(sub(*p, center)))
        .fold(0., f32::max);
    assert!(max > 0.);
    let scale = RADIUS * 0.79 / max;
    for p in c.iter_mut().flatten() {
        *p = mul(sub(*p, center), scale);
    }
    for contour in c {
        simplify_closed(contour);
        subdivide_closed(contour);
    }
}
#[derive(Default, Clone)]
pub struct RawMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}
impl RawMesh {
    fn push(&mut self, p: Pt, height: f32, n: [f32; 3]) -> u32 {
        let r = len(p) / RADIUS;
        let y = 0.043 * (1. - r * r) + height;
        let i = self.positions.len() as u32;
        self.positions.push([p[0], y, p[1]]);
        self.normals.push(n);
        self.uv
            .push([0.5 + p[0] / (2. * RADIUS), 0.5 + p[1] / (2. * RADIUS)]);
        i
    }
    fn tri_up(&mut self, a: u32, b: u32, c: u32) {
        let p = self.positions[a as usize];
        let q = self.positions[b as usize];
        let r = self.positions[c as usize];
        let area = cross([q[0] - p[0], q[2] - p[2]], [r[0] - p[0], r[2] - p[2]]);
        if area.abs() > EPS * EPS {
            if area < 0. {
                self.indices.extend([a, b, c]);
            } else {
                self.indices.extend([a, c, b]);
            }
        }
    }
    fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
}
// Fixed piecewise linear x² approximation. The maximum cap height error
// is below .0009 board units, substantially smaller than relief clearance.
fn cap_rise(x: f32) -> f32 {
    let x0 = (x / MAX_SURFACE_SPAN).floor() * MAX_SURFACE_SPAN;
    let x1 = x0 + MAX_SURFACE_SPAN;
    CAP_RISE - 0.043 * (x - x0) * (x1 - x) / (RADIUS * RADIUS)
}
fn clip_x(poly: &[Pt], x: f32, keep_right: bool) -> Vec<Pt> {
    let mut out = Vec::new();
    if poly.is_empty() {
        return out;
    }
    let inside = |p: Pt| if keep_right { p[0] >= x } else { p[0] <= x };
    let mut a = poly[poly.len() - 1];
    for &b in poly {
        if inside(a) != inside(b) {
            let t = (x - a[0]) / (b[0] - a[0]);
            out.push([x, a[1] + (b[1] - a[1]) * t]);
        }
        if inside(b) {
            out.push(b);
        }
        a = b;
    }
    out
}
fn cap(c: &[Vec<Pt>]) -> RawMesh {
    let es = edges(c);
    let mut ys: Vec<f32> = c.iter().flatten().map(|p| p[1]).collect();
    // Crossing segment intersections are additional slab boundaries. This
    // preserves sorting over each open slab, even for overlapping contours.
    for (i, e) in es.iter().enumerate() {
        for f in &es[i + 1..] {
            let r = sub(e.b, e.a);
            let s = sub(f.b, f.a);
            let k = cross(r, s);
            if k.abs() < EPS * EPS {
                continue;
            }
            let q = sub(f.a, e.a);
            let t = cross(q, s) / k;
            let u = cross(q, r) / k;
            if t > EPS && t < 1. - EPS && u > EPS && u < 1. - EPS {
                ys.push(e.a[1] + r[1] * t);
            }
        }
    }
    ys.sort_by(f32::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < EPS);
    let mut mesh = RawMesh::default();
    for y in ys.windows(2) {
        let (a, b) = (y[0], y[1]);
        if b - a < EPS {
            continue;
        }
        let mid = (a + b) * 0.5;
        let mut xs: Vec<(f32, Edge)> = es
            .iter()
            .copied()
            .filter(|e| e.crosses(mid))
            .map(|e| (e.x_at(mid), e))
            .collect();
        xs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut wind = 0;
        let mut left = None;
        let mut i = 0;
        while i < xs.len() {
            let mut j = i + 1;
            while j < xs.len() && (xs[j].0 - xs[i].0).abs() < EPS {
                j += 1;
            }
            let before = wind;
            wind += xs[i..j].iter().map(|(_, e)| e.wind()).sum::<i32>();
            if before == 0 && wind != 0 {
                left = Some(xs[i].1);
            }
            if before != 0 && wind == 0 {
                if let Some(l) = left.take() {
                    let r = xs[i].1;
                    let z_steps = ((b - a) / MAX_SURFACE_SPAN).ceil().max(1.) as usize;
                    for zi in 0..z_steps {
                        let za = a + (b - a) * zi as f32 / z_steps as f32;
                        let zb = a + (b - a) * (zi + 1) as f32 / z_steps as f32;
                        let la = l.x_at(za);
                        let ra = r.x_at(za);
                        let lb = l.x_at(zb);
                        let rb = r.x_at(zb);
                        // Use one world-space X grid on all slabs. The old
                        // independent trapezoid subdivisions left T junctions
                        // on the curved cap (light pinholes in long Han strokes).
                        // All shared horizontal edges now use the same piecewise
                        // linear x² surface; even extra vertices are collinear.
                        let poly = [[la, za], [ra, za], [rb, zb], [lb, zb]];
                        let lo = la.min(lb).min(ra).min(rb);
                        let hi = la.max(lb).max(ra).max(rb);
                        let first = (lo / MAX_SURFACE_SPAN).floor() as i32;
                        let last = (hi / MAX_SURFACE_SPAN).floor() as i32;
                        for cell in first..=last {
                            let x0 = cell as f32 * MAX_SURFACE_SPAN;
                            let x1 = x0 + MAX_SURFACE_SPAN;
                            let part = clip_x(&clip_x(&poly, x0, true), x1, false);
                            if part.len() < 3 {
                                continue;
                            }
                            let ids: Vec<u32> = part
                                .iter()
                                .map(|&p| mesh.push(p, cap_rise(p[0]), [0., 1., 0.]))
                                .collect();
                            for j in 1..ids.len() - 1 {
                                mesh.tri_up(ids[0], ids[j], ids[j + 1]);
                            }
                        }
                    }
                }
            }
            i = j;
        }
        assert_eq!(wind, 0, "closed glyph winding");
    }
    mesh
}
fn exposed_outward(contour: &[Pt], es: &[Edge]) -> Vec<Option<Pt>> {
    let n = contour.len();
    (0..n)
        .map(|i| {
            let a = contour[i];
            let b = contour[(i + 1) % n];
            let d = unit(sub(b, a));
            if len(d) < EPS {
                return None;
            }
            let q = [d[1], -d[0]];
            let m = mul(add(a, b), 0.5);
            let right = winding(add(m, mul(q, 0.0014)), es) == 0;
            let left = winding(add(m, mul(q, -0.0014)), es) == 0;
            match (right, left) {
                (true, false) => Some(q),
                (false, true) => Some(mul(q, -1.)),
                _ => None,
            }
        })
        .collect()
}
/// Conservative clearance along an inward corner ray, including other
/// strokes/counters. This keeps very thin strokes or acute turns from
/// collapsing when the physical top is inset.
fn ray_clearance(p: Pt, inward: Pt, es: &[Edge]) -> f32 {
    let mut nearest = f32::INFINITY;
    for e in es {
        let d = sub(e.b, e.a);
        let k = cross(inward, d);
        if k.abs() < EPS * EPS {
            continue;
        }
        let v = sub(e.a, p);
        let t = cross(v, d) / k;
        let u = cross(v, inward) / k;
        if t > 0.00020 && u >= -EPS && u <= 1. + EPS {
            nearest = nearest.min(t);
        }
    }
    nearest
}
fn inset_contours(c: &[Vec<Pt>], amount: f32) -> Vec<Vec<Pt>> {
    let es = edges(c);
    c.iter()
        .map(|contour| {
            let n = contour.len();
            let out = exposed_outward(contour, &es);
            (0..n)
                .map(|i| {
                    let p = contour[i];
                    // Overlap joins remain exact; only exposed closed edges acquire
                    // a shoulder. No inset at the end of an obscured contour edge.
                    let (Some(before), Some(after)) = (out[(i + n - 1) % n], out[i]) else {
                        return p;
                    };
                    let normal = unit(add(before, after));
                    if len(normal) < EPS {
                        return p;
                    }
                    let inward = mul(normal, -1.);
                    let clearance = ray_clearance(p, inward, &es);
                    let mut push =
                        (amount / dot(normal, after).abs().clamp(0.60, 1.)).min(clearance * 0.23);
                    // Acute short corners get a bounded taper rather than a spike;
                    // smooth flattened font arcs keep their ordinary parallel offset.
                    if dot(before, after) < 0.35 {
                        let short = len(sub(p, contour[(i + n - 1) % n]))
                            .min(len(sub(contour[(i + 1) % n], p)));
                        push = push.min(short * 0.45);
                    }
                    for _ in 0..5 {
                        if push < EPS {
                            return p;
                        }
                        let q = add(p, mul(inward, push));
                        if winding(q, &es) != 0 {
                            return q;
                        }
                        push *= 0.5;
                    }
                    p
                })
                .collect()
        })
        .collect()
}
fn mesh_area(m: &RawMesh) -> f32 {
    m.indices
        .chunks_exact(3)
        .map(|t| {
            let a = m.positions[t[0] as usize];
            let b = m.positions[t[1] as usize];
            let c = m.positions[t[2] as usize];
            cross([b[0] - a[0], b[2] - a[2]], [c[0] - a[0], c[2] - a[2]]).abs() * 0.5
        })
        .sum()
}
fn side(c: &[Vec<Pt>], inset: &[Vec<Pt>]) -> RawMesh {
    let es = edges(c);
    let mut mesh = RawMesh::default();
    for (contour, top) in c.iter().zip(inset) {
        let n = contour.len();
        let out = exposed_outward(contour, &es);
        let corner = |i: usize, edge: Pt| {
            let v = match (out[(i + n - 1) % n], out[i]) {
                (Some(a), Some(b)) => unit(add(a, b)),
                (Some(a), None) | (None, Some(a)) => a,
                _ => edge,
            };
            if len(v) < EPS {
                return mul(edge, FOOT_BEVEL);
            }
            mul(v, FOOT_BEVEL / dot(v, edge).abs().clamp(0.66, 1.))
        };
        for i in 0..n {
            let Some(o) = out[i] else { continue };
            let j = (i + 1) % n;
            let a = contour[i];
            let b = contour[j];
            let a0 = add(a, corner(i, o));
            let b0 = add(b, corner(j, o));
            // Soft physical bevel normal, lit independently of the opaque cap.
            // Interpolate bevel normals at shared contour vertices. The
            // geometry is still raised, but a flattened font curve no longer
            // changes sheen abruptly at every small line segment.
            let smooth_corner = |i, radial, up| {
                let d = unit(corner(i, o));
                [d[0] * radial, up, d[1] * radial]
            };
            let norm = [o[0] * 0.88, 0.475, o[1] * 0.88];
            let ta = top[i];
            let tb = top[j];
            let top_a = mesh.push(ta, cap_rise(ta[0]), smooth_corner(i, 0.55, 0.835));
            let top_b = mesh.push(tb, cap_rise(tb[0]), smooth_corner(j, 0.55, 0.835));
            // Two real fillet segments: the small lit shoulder rolls gently
            // into the steeper side. The cap contour and pigment stay exact.
            let mid_a = mesh.push(a, 0.023, smooth_corner(i, 0.85, 0.527));
            let mid_b = mesh.push(b, 0.023, smooth_corner(j, 0.85, 0.527));
            let foot_a = mesh.push(a0, 0.0008, smooth_corner(i, 0.97, 0.243));
            let foot_b = mesh.push(b0, 0.0008, smooth_corner(j, 0.97, 0.243));
            for [aa, bb, cc, dd] in [[top_a, top_b, mid_b, mid_a], [mid_a, mid_b, foot_b, foot_a]] {
                let p = mesh.positions[aa as usize];
                let q = mesh.positions[bb as usize];
                let r = mesh.positions[cc as usize];
                let u = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
                let v = [r[0] - p[0], r[1] - p[1], r[2] - p[2]];
                let normal = [
                    u[1] * v[2] - u[2] * v[1],
                    u[2] * v[0] - u[0] * v[2],
                    u[0] * v[1] - u[1] * v[0],
                ];
                let facing = normal[0] * norm[0] + normal[1] * norm[1] + normal[2] * norm[2];
                if facing > 0. {
                    mesh.indices.extend([aa, bb, cc, aa, cc, dd]);
                } else {
                    mesh.indices.extend([aa, cc, bb, aa, dd, cc]);
                }
            }
        }
    }
    mesh
}
/// Close the opaque porcelain glyph volume at its middle cross-section.
/// The raised inset cap and lit shoulder still supply the visible relief.
/// The original nonzero-winding footprint keeps counters open; placing the
/// solid interior just below the shoulder's .023 plane prevents pale host
/// porcelain leaking through subpixel cap/shoulder joins. Same cap mesh,
/// texture and draw, without an enlarged silhouette or brighter pigment.
#[cfg(test)]
pub fn ceramic_closed_cap(top: &RawMesh, footprint: &RawMesh) -> RawMesh {
    const INTERIOR_RISE: f32 = 0.0215;
    let mut m = top.clone();
    let offset = m.positions.len() as u32;
    m.positions.extend(footprint.positions.iter().map(|p| {
        let [x, y, z] = *p;
        [x, y - cap_rise(x) + INTERIOR_RISE, z]
    }));
    m.normals.extend_from_slice(&footprint.normals);
    m.uv.extend_from_slice(&footprint.uv);
    m.indices
        .extend(footprint.indices.iter().map(|i| i + offset));
    m
}
/// Soft, registered local contact footprint of the *actual public glyph
/// cap*, not a second text renderer or a hidden piece label. Coverage comes
/// from cap triangles (including counters), spreads by a bounded two-pass
/// binomial kernel, and is offset away from the upper-left studio key.
/// Cached once per glyph, never recomputed per frame or from game data.
fn raster_cap(cap: &RawMesh) -> Vec<f32> {
    let n = CONTACT_SIDE;
    let mut coverage = vec![0_f32; n * n];
    for tri in cap.indices.chunks_exact(3) {
        let [a, b, c] = [
            cap.uv[tri[0] as usize],
            cap.uv[tri[1] as usize],
            cap.uv[tri[2] as usize],
        ]
        .map(|p| mul(p, n as f32));
        let min_x = a[0].min(b[0]).min(c[0]).floor().clamp(0., n as f32 - 1.) as usize;
        let max_x = a[0].max(b[0]).max(c[0]).ceil().clamp(0., n as f32 - 1.) as usize;
        let min_y = a[1].min(b[1]).min(c[1]).floor().clamp(0., n as f32 - 1.) as usize;
        let max_y = a[1].max(b[1]).max(c[1]).ceil().clamp(0., n as f32 - 1.) as usize;
        let ab = sub(b, a);
        let bc = sub(c, b);
        let ca = sub(a, c);
        let area = cross(ab, sub(c, a));
        if area.abs() < EPS {
            continue;
        }
        let sign = area.signum();
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let p = [x as f32 + 0.5, y as f32 + 0.5];
                if cross(ab, sub(p, a)) * sign >= -EPS
                    && cross(bc, sub(p, b)) * sign >= -EPS
                    && cross(ca, sub(p, c)) * sign >= -EPS
                {
                    coverage[y * n + x] = 1.;
                }
            }
        }
    }
    coverage
}
pub fn contact_mask(cap: &RawMesh) -> Vec<u8> {
    let n = CONTACT_SIDE;
    let coverage = raster_cap(cap);
    // Match the heritage painter's narrow penumbra, rather than masking
    // relief with a symmetrical five-tap blur. The real cap height also
    // displaces the projected surface shadow downward.
    let kernel = [1., 2., 1.];
    let mut tmp = vec![0.; n * n];
    let mut soft = vec![0.; n * n];
    for y in 1..n - 1 {
        for x in 1..n - 1 {
            tmp[y * n + x] = kernel
                .iter()
                .enumerate()
                .map(|(k, w)| coverage[y * n + x + k - 1] * w / 4.)
                .sum();
        }
    }
    for y in 1..n - 1 {
        for x in 1..n - 1 {
            soft[y * n + x] = kernel
                .iter()
                .enumerate()
                .map(|(k, w)| tmp[(y + k - 1) * n + x] * w / 4.)
                .sum();
        }
    }
    let mut rgba = vec![255_u8; n * n * 4];
    for p in rgba.chunks_exact_mut(4) {
        p[3] = 0;
    }
    // The original sprite offsets by 1.8% of its nominal diameter,
    // i.e. 3.13 texels across this 160-wide face in both axes. Keep the
    // full registered southeast offset on the receiving surface: the
    // visible outer shoulder, not only the elevated cap, occludes part of
    // the cast footprint. The old +2 texel shift and weak alpha hid it.
    const SHIFT_X: f32 = 3.13;
    const SHIFT_Z: f32 = 3.13;
    // GPU alpha is blended in linear light. A 0.64 warm occlusion is
    // approximately the heritage display-space 120/255 shadow strength
    // on an ivory glaze, not a brighter or darker whole-disc exposure.
    const STRENGTH: f32 = 0.64;
    for y in 5..n - 5 {
        for x in 5..n - 5 {
            let sx = x as f32 - SHIFT_X;
            let sz = y as f32 - SHIFT_Z;
            let ix = sx.floor() as usize;
            let iz = sz.floor() as usize;
            let fx = sx - ix as f32;
            let fz = sz - iz as f32;
            let a = soft[iz * n + ix] * (1. - fx) + soft[iz * n + ix + 1] * fx;
            let b = soft[(iz + 1) * n + ix] * (1. - fx) + soft[(iz + 1) * n + ix + 1] * fx;
            let v = a * (1. - fz) + b * fz;
            let radial = (x as f32 + 0.5 - n as f32 * 0.5).hypot(y as f32 + 0.5 - n as f32 * 0.5)
                / (n as f32 * 0.5);
            // The shadow remains on the face; no pigment ring/body tint.
            let fade = ((0.85 - radial) / 0.025).clamp(0., 1.);
            rgba[(y * n + x) * 4 + 3] = (v * fade * STRENGTH * 255.).round() as u8;
        }
    }
    rgba
}
/// A narrow optical fillet on the *real raised cap*. This reproduces the
/// studio glaze's broad key-facing glint on the top lip without changing the
/// geometry, lighting rig, stroke width, or flat interior pigment. Gradient
/// comes from the same closed contour coverage used by the physical mesh.
pub fn cap_glaze(cap: &RawMesh, red: bool) -> Vec<u8> {
    let n = CONTACT_SIDE;
    let cov = raster_cap(cap);
    let mut soft = vec![0.; n * n];
    for y in 1..n - 1 {
        for x in 1..n - 1 {
            let i = y * n + x;
            soft[i] = (4. * cov[i]
                + 2. * (cov[i - 1] + cov[i + 1] + cov[i - n] + cov[i + n])
                + cov[i - n - 1]
                + cov[i - n + 1]
                + cov[i + n - 1]
                + cov[i + n + 1])
                / 16.;
        }
    }
    let pigment: [u8; 3] = if red { [132, 20, 12] } else { [14, 29, 49] };
    let lit: [u8; 3] = if red { [192, 68, 42] } else { [65, 108, 153] };
    let dark: [u8; 3] = if red { [94, 11, 7] } else { [9, 19, 32] };
    let mut rgba = vec![255_u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            let mut c = pigment;
            if x > 0 && x + 1 < n && y > 0 && y + 1 < n {
                let dx = (soft[i + 1] - soft[i - 1]) * 0.5;
                let dz = (soft[i + n] - soft[i - n]) * 0.5;
                // Outward side faces the negative X/Z studio key where
                // coverage rises inward. Broad reflection, no bright-white
                // outline and no variation in the fully covered interior.
                let d = dx * 0.62 + dz * 0.78;
                let (target, t) = if d >= 0. {
                    (lit, (d * 2.25).clamp(0., 0.72))
                } else {
                    (dark, (-d * 1.25).clamp(0., 0.52))
                };
                for k in 0..3 {
                    c[k] = (pigment[k] as f32 + (target[k] as f32 - pigment[k] as f32) * t).round()
                        as u8;
                }
            }
            rgba[i * 4..i * 4 + 3].copy_from_slice(&c);
        }
    }
    rgba
}
/// A deterministic local studio response on real rounded bevel normals.
/// Porcelain's authored glaze is already display-referred, so use the
/// fixed broad key in mesh space instead of illuminating these artist
/// colors twice. Vertex interpolation keeps the physical shoulder smooth;
/// top key-facing edge is warm/pale, dark side stays in pigment family.
pub fn glazed_bevel_colors(edge: &RawMesh, red: bool) -> Vec<[f32; 4]> {
    let base: [f32; 3] = if red {
        [132., 20., 12.]
    } else {
        [14., 29., 49.]
    };
    let pale: [f32; 3] = if red {
        [231., 148., 99.]
    } else {
        [132., 176., 205.]
    };
    // Fine warm/cool glaze shoulder, lit by the same broad upper-left
    // source as the heritage painter. Only the actual upper bevel gets
    // this second reflection; the cap and lower pigment remain opaque.
    let ivory: [f32; 3] = if red {
        [255., 249., 220.]
    } else {
        [224., 240., 248.]
    };
    let shaded: [f32; 3] = if red { [65., 13., 9.] } else { [8., 17., 30.] };
    let linear = |v: f32| {
        let v = (v / 255.).clamp(0., 1.);
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    edge.positions
        .iter()
        .zip(&edge.normals)
        .map(|(p, n)| {
            let r = p[0].hypot(p[2]) / RADIUS;
            let height = (p[1] - 0.043 * (1. - r * r)) / CAP_RISE;
            let h = height.clamp(0., 1.);
            let directional = -(n[0] * 0.62 + n[2] * 0.78);
            // Soft falloff, concentrated on actual upper fillet. Do not turn
            // the bottom of the stroke into a luminous outline.
            let t = (directional.max(0.) * 1.45).clamp(0., 1.)
                * (0.28 + 0.72 * n[1])
                * (0.18 + 0.82 * h);
            let shade = ((-directional).max(0.) * 0.67 + (1. - h) * 0.18).clamp(0., 0.67);
            let smooth = |x: f32| {
                let x = x.clamp(0., 1.);
                x * x * (3. - 2. * x)
            };
            // Continuous normal/height weighting, no disconnected white
            // pixels or artificial rim. The physical cap geometry and its
            // opaque pigment (including the closed interior) are untouched.
            let upper = smooth((h - 0.72) / 0.24) * smooth((n[1] - 0.50) / 0.335);
            let reflection = upper * 0.82;
            let rgb: [f32; 3] = std::array::from_fn(|k| {
                let c = base[k] + (shaded[k] - base[k]) * shade;
                let shoulder = pale[k] + (ivory[k] - pale[k]) * reflection;
                linear(c + (shoulder - c) * t)
            });
            [rgb[0], rgb[1], rgb[2], 1.]
        })
        .collect()
}
/// A low-poly convex surface just above the porcelain, conforming precisely
/// to the cap's shared dome. Unlit alpha decal depth-tests behind the true
/// raised cap; the shadow is a stable local contact term, not a shadow map.
pub fn contact_surface() -> RawMesh {
    const SEG: usize = 32;
    const RINGS: usize = 8;
    let mut m = RawMesh::default();
    m.push([0., 0.], 0.002, [0., 1., 0.]);
    for k in 1..=RINGS {
        let r = RADIUS * 0.86 * k as f32 / RINGS as f32;
        for j in 0..SEG {
            let a = j as f32 / SEG as f32 * std::f32::consts::TAU;
            m.push([r * a.cos(), r * a.sin()], 0.002, [0., 1., 0.]);
        }
    }
    for j in 0..SEG {
        m.tri_up(0, 1 + j as u32, 1 + ((j + 1) % SEG) as u32);
    }
    for k in 1..RINGS {
        for j in 0..SEG {
            let a = (1 + (k - 1) * SEG + j) as u32;
            let b = (1 + k * SEG + j) as u32;
            let c = (1 + (k - 1) * SEG + (j + 1) % SEG) as u32;
            let d = (1 + k * SEG + (j + 1) % SEG) as u32;
            m.tri_up(a, b, c);
            m.tri_up(c, b, d);
        }
    }
    m
}
fn glyph_parts(
    font: &Face<'_>,
    ch: char,
) -> (RawMesh, RawMesh, RawMesh, Vec<Vec<Pt>>, Vec<Vec<Pt>>) {
    let mut o = Outline::default();
    font.outline_glyph(font.glyph_index(ch).expect("required Han glyph"), &mut o)
        .expect("glyf contour");
    o.finish();
    normalize(&mut o.contours);
    let footprint = cap(&o.contours);
    let area = mesh_area(&footprint);
    let mut amount = CAP_INSET;
    let mut inner = inset_contours(&o.contours, amount);
    let mut a = cap(&inner);
    // All contours are tested at the same original scale. Reduce the
    // inset uniformly if a complex glyph would lose too much top coverage.
    for _ in 0..4 {
        if mesh_area(&a) >= area * 0.73 && mesh_area(&a) <= area * 1.0001 {
            break;
        }
        amount *= 0.5;
        inner = inset_contours(&o.contours, amount);
        a = cap(&inner);
    }
    let b = side(&o.contours, &inner);
    assert!(a.triangle_count() > 0 && b.triangle_count() > 0);
    assert!(mesh_area(&a) >= area * 0.73 && mesh_area(&a) <= area * 1.0001);
    assert!(
        a.triangle_count() + b.triangle_count() < 6500,
        "glyph geometry bounded"
    );
    (a, b, footprint, o.contours, inner)
}
#[cfg(test)]
pub fn glyph(font: &Face<'_>, ch: char) -> (RawMesh, RawMesh, RawMesh) {
    let (a, b, f, _, _) = glyph_parts(font, ch);
    (a, b, f)
}
// Closed contour coverage is independent of the slab tessellation. Integrate
// horizontal intervals exactly, with eight vertical quadrature samples per
// texel. Nonzero winding preserves overlapping strokes and real counters.
pub const COVERAGE_SIDE: usize = 256;
fn contour_coverage(contours: &[Vec<Pt>]) -> Vec<u8> {
    let es = edges(contours);
    let n = COVERAGE_SIDE;
    let mut alpha = vec![0_f32; n * n];
    let scale = n as f32 / (2. * RADIUS);
    for y in 0..n {
        for sub in 0..8 {
            let z = (y as f32 + (sub as f32 + 0.5) / 8.) / scale - RADIUS;
            let mut xs: Vec<_> = es
                .iter()
                .filter(|e| e.crosses(z))
                .map(|e| ((e.x_at(z) + RADIUS) * scale, e.wind()))
                .collect();
            xs.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let (mut w, mut start) = (0, 0.);
            for (x, sign) in xs {
                let old = w;
                w += sign;
                if old == 0 && w != 0 {
                    start = x;
                }
                if old != 0 && w == 0 {
                    let a = start.clamp(0., n as f32);
                    let b = x.clamp(0., n as f32);
                    for ix in a.floor() as usize..(b.ceil() as usize).min(n) {
                        alpha[y * n + ix] +=
                            (b.min(ix as f32 + 1.) - a.max(ix as f32)).max(0.) / 8.;
                    }
                }
            }
            debug_assert_eq!(w, 0);
        }
    }
    alpha
        .into_iter()
        .map(|a| (a.clamp(0., 1.) * 255.).round() as u8)
        .collect()
}
// Two continuous convex grids at genuine physical relief heights. The
// lower receiver and upper cap are analytically clipped by their own closed
// contour masks; the existing physical bevel is still the opaque side.
pub fn coverage_surface() -> RawMesh {
    const SEG: usize = 24;
    let mut m = RawMesh::default();
    for layer in 0..2 {
        let offset = m.positions.len() as u32;
        for y in 0..=SEG {
            for x in 0..=SEG {
                let p = [
                    RADIUS * (2. * x as f32 / SEG as f32 - 1.),
                    RADIUS * (2. * y as f32 / SEG as f32 - 1.),
                ];
                let h = if layer == 0 { 0.0215 } else { cap_rise(p[0]) };
                let i = m.push(p, h, [0., 1., 0.]);
                m.uv[i as usize][1] = (m.uv[i as usize][1] + layer as f32) * 0.5;
            }
        }
        for y in 0..SEG {
            for x in 0..SEG {
                let a = offset + (y * (SEG + 1) + x) as u32;
                let b = a + 1;
                let c = a + (SEG + 1) as u32;
                let d = c + 1;
                m.tri_up(a, b, c);
                m.tri_up(b, d, c);
            }
        }
    }
    m
}
pub fn glyph_with_coverage(
    font: &Face<'_>,
    ch: char,
    red: bool,
) -> (RawMesh, RawMesh, RawMesh, Vec<u8>) {
    let (cap, edge, footprint, original, inner) = glyph_parts(font, ch);
    let mut rgba = Vec::with_capacity(COVERAGE_SIDE * COVERAGE_SIDE * 8);
    let glaze = cap_glaze(&cap, red);
    let n = COVERAGE_SIDE;
    let c = CONTACT_SIDE;
    for contour in [&original, &inner] {
        let mask = contour_coverage(contour);
        for y in 0..n {
            for x in 0..n {
                let gx = ((x as f32 + 0.5) * c as f32 / n as f32 - 0.5).clamp(0., (c - 1) as f32);
                let gy = ((y as f32 + 0.5) * c as f32 / n as f32 - 0.5).clamp(0., (c - 1) as f32);
                let (ix, iy) = (gx.floor() as usize, gy.floor() as usize);
                let (jx, jy) = ((ix + 1).min(c - 1), (iy + 1).min(c - 1));
                let (fx, fy) = (gx - ix as f32, gy - iy as f32);
                for k in 0..3 {
                    let a = glaze[(iy * c + ix) * 4 + k] as f32 * (1. - fx)
                        + glaze[(iy * c + jx) * 4 + k] as f32 * fx;
                    let b = glaze[(jy * c + ix) * 4 + k] as f32 * (1. - fx)
                        + glaze[(jy * c + jx) * 4 + k] as f32 * fx;
                    rgba.push((a * (1. - fy) + b * fy).round() as u8);
                }
                rgba.push(mask[y * n + x]);
            }
        }
    }
    (cap, edge, footprint, rgba)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuous_coverage_matches_all_public_font_footprints() {
        let n = COVERAGE_SIDE;
        let f = Face::parse(include_bytes!("../assets/DichTranHanKai-Bold.ttf"), 0).unwrap();
        for ch in "帥仕相俥傌炮兵將士象車馬砲卒".chars() {
            let (cap, _edge, foot, outer, inner) = glyph_parts(&f, ch);
            for (m, c) in [(&foot, &outer), (&cap, &inner)] {
                let mask = contour_coverage(c);
                let area = mask.iter().map(|&v| v as f64 / 255.).sum::<f64>()
                    * (2. * RADIUS as f64 / n as f64).powi(2);
                assert!((area - mesh_area(m) as f64).abs() < 0.0001, "{ch}");
                assert!(mask.iter().any(|&v| v > 0 && v < 255));
                assert_eq!(mask[n / 2], 0);
            }
        }
        let m = coverage_surface();
        assert_eq!(m.indices.len() / 3, 2304);
        assert!(m.positions.iter().all(|p| p.iter().all(|v| v.is_finite())));
    }
    #[test]
    fn contour_hole_nonzero_fill() {
        let contours = vec![
            vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
            vec![[0.25, 0.25], [0.25, 0.75], [0.75, 0.75], [0.75, 0.25]],
        ];
        let m = cap(&contours);
        let area: f32 = m
            .indices
            .chunks_exact(3)
            .map(|t| {
                let a = m.positions[t[0] as usize];
                let b = m.positions[t[1] as usize];
                let c = m.positions[t[2] as usize];
                cross([b[0] - a[0], b[2] - a[2]], [c[0] - a[0], c[2] - a[2]]).abs() * 0.5
            })
            .sum();
        assert!((area - 0.75).abs() < 0.0001);
        assert_eq!(winding([0.5, 0.5], &edges(&contours)), 0);
    }
    #[test]
    fn narrow_short_contours_and_holes_keep_valid_cap() {
        let narrow = vec![vec![[0., 0.], [0.005, 0.], [0.005, 0.06], [0., 0.06]]];
        let inner = inset_contours(&narrow, CAP_INSET);
        let area = mesh_area(&cap(&narrow));
        let inset = mesh_area(&cap(&inner));
        assert!(inset > area * 0.40 && inset <= area);
        let hole = vec![
            vec![[0., 0.], [0.10, 0.], [0.10, 0.10], [0., 0.10]],
            vec![[0.04, 0.04], [0.04, 0.06], [0.06, 0.06], [0.06, 0.04]],
        ];
        let inset = inset_contours(&hole, CAP_INSET);
        assert_eq!(winding([0.05, 0.05], &edges(&inset)), 0);
        assert!(mesh_area(&cap(&inset)) > 0.);
        assert!(mesh_area(&cap(&inset)) < mesh_area(&cap(&hole)));
        assert!(
            side(&hole, &inset)
                .positions
                .iter()
                .flatten()
                .all(|v| v.is_finite())
        );
    }
    #[test]
    fn cap_shared_edge_is_linear_within_world_grid() {
        // A contour start/end may introduce an extra vertex on a neighbour
        // slab. All vertices sharing this Y and X cell must lie on the same
        // segment, regardless of the number of triangulation subdivisions.
        for cell in -3..3 {
            let a = cell as f32 * MAX_SURFACE_SPAN;
            let b = a + MAX_SURFACE_SPAN;
            let surface =
                |x: f32| 0.043 * (1. - (x * x + 0.05 * 0.05) / (RADIUS * RADIUS)) + cap_rise(x);
            for n in 0..=16 {
                let t = n as f32 / 16.;
                let x = a + (b - a) * t;
                assert!((surface(x) - (surface(a) * (1. - t) + surface(b) * t)).abs() < 0.000001);
            }
        }
    }
    #[test]
    fn contact_is_soft_local_and_registered() {
        let f = Face::parse(include_bytes!("../assets/DichTranHanKai-Bold.ttf"), 0).unwrap();
        for ch in [
            '帥', '仕', '相', '傌', '俥', '炮', '兵', '將', '士', '象', '馬', '車', '砲', '卒',
        ] {
            let (cap, edge, footprint) = glyph(&f, ch);
            let mask = contact_mask(&footprint);
            let colors = glazed_bevel_colors(&edge, true);
            assert_eq!(colors.len(), edge.positions.len());
            assert!(
                colors
                    .iter()
                    .all(|c| c.iter().all(|v| v.is_finite() && *v >= 0. && *v <= 1.))
            );
            assert!(colors.iter().any(|c| c[0] > 0.35));
            assert!(colors.iter().any(|c| c[0] < 0.2));
            let red = ['帥', '仕', '相', '傌', '俥', '炮', '兵'].contains(&ch);
            let glaze = cap_glaze(&cap, red);
            assert_eq!(glaze.len(), CONTACT_SIDE * CONTACT_SIDE * 4);
            assert!(glaze.chunks_exact(4).all(|p| p[3] == 255));
            let pigment = if red { [132, 20, 12] } else { [14, 29, 49] };
            let cov = raster_cap(&cap);
            let n = CONTACT_SIDE;
            let mut interior = 0;
            for y in 2..n - 2 {
                for x in 2..n - 2 {
                    if (y - 2..=y + 2).all(|j| (x - 2..=x + 2).all(|i| cov[j * n + i] == 1.)) {
                        assert_eq!(&glaze[(y * n + x) * 4..(y * n + x) * 4 + 3], &pigment);
                        interior += 1;
                    }
                }
            }
            assert!(interior > 0);
            assert!(glaze.chunks_exact(4).any(|p| p[0] > pigment[0] + 10));
            let alpha: Vec<u8> = mask.chunks_exact(4).map(|p| p[3]).collect();
            assert_eq!(alpha.len(), CONTACT_SIDE * CONTACT_SIDE);
            assert!(alpha.iter().any(|a| *a > 40));
            assert!(alpha.iter().any(|a| *a > 0 && *a < 20));
            assert!(alpha.iter().all(|a| *a <= 164));
            let original = raster_cap(&footprint);
            let centroid = |values: &[f32]| {
                let total = values.iter().sum::<f32>();
                let x = values
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (i % CONTACT_SIDE) as f32 * v)
                    .sum::<f32>()
                    / total;
                let z = values
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (i / CONTACT_SIDE) as f32 * v)
                    .sum::<f32>()
                    / total;
                [x, z]
            };
            let before = centroid(&original);
            let after = centroid(&alpha.iter().map(|&a| a as f32).collect::<Vec<_>>());
            // Finite, positive directional shift in both axes, even with
            // bounded radial falloff; no symmetric glow around the font.
            assert!(after[0] - before[0] > 1.8 && after[0] - before[0] < 3.5);
            assert!(after[1] - before[1] > 1.8 && after[1] - before[1] < 3.5);
            for (i, &a) in alpha.iter().enumerate() {
                let n = CONTACT_SIDE as f32;
                let r = (i as f32 % n + 0.5 - n / 2.)
                    .hypot((i / CONTACT_SIDE) as f32 + 0.5 - n / 2.)
                    / (n / 2.);
                if r >= 0.85 {
                    assert_eq!(a, 0);
                }
            }
        }
        let m = contact_surface();
        assert!(m.triangle_count() <= 500);
        assert!(
            m.positions
                .iter()
                .all(|p| p[0].hypot(p[2]) <= 0.861 * RADIUS)
        );
    }
    #[test]
    fn actual_all_han_bounded_positive_bevel() {
        let f = Face::parse(include_bytes!("../assets/DichTranHanKai-Bold.ttf"), 0).unwrap();
        for ch in [
            '帥', '仕', '相', '傌', '俥', '炮', '兵', '將', '士', '象', '馬', '車', '砲', '卒',
        ] {
            let (a, b, footprint) = glyph(&f, ch);
            let closed = ceramic_closed_cap(&a, &footprint);
            // The upper relief is byte-for-byte unchanged. The middle
            // closure has exactly the footprint's topology/UV, including
            // its true counters, and lies above the dome and below cap.
            assert_eq!(&closed.positions[..a.positions.len()], &a.positions);
            assert_eq!(&closed.indices[..a.indices.len()], &a.indices);
            assert_eq!(&closed.uv[a.uv.len()..], &footprint.uv);
            assert_eq!(
                closed.indices[a.indices.len()..]
                    .iter()
                    .map(|i| i - a.positions.len() as u32)
                    .collect::<Vec<_>>(),
                footprint.indices
            );
            assert!(closed.triangle_count() + b.triangle_count() < 6500);
            for p in &closed.positions[a.positions.len()..] {
                let dome = 0.043 * (1. - (p[0].hypot(p[2]) / RADIUS).powi(2));
                assert!((p[1] - dome - 0.0215).abs() < 0.000001);
            }
            let mut min_interior_clearance = f32::INFINITY;
            for t in closed.indices[a.indices.len()..].chunks_exact(3) {
                let [u, v, w] = [
                    closed.positions[t[0] as usize],
                    closed.positions[t[1] as usize],
                    closed.positions[t[2] as usize],
                ];
                for weights in [
                    [0.5, 0.5, 0.],
                    [0.5, 0., 0.5],
                    [0., 0.5, 0.5],
                    [1. / 3., 1. / 3., 1. / 3.],
                ] {
                    let p: [f32; 3] = std::array::from_fn(|i| {
                        u[i] * weights[0] + v[i] * weights[1] + w[i] * weights[2]
                    });
                    let dome = 0.043 * (1. - (p[0].hypot(p[2]) / RADIUS).powi(2));
                    min_interior_clearance = min_interior_clearance.min(p[1] - dome);
                }
            }
            assert!(min_interior_clearance > 0.019);
            println!(
                "{ch} closed cap + edge={} triangles, minimum interior clearance={min_interior_clearance:.5}",
                closed.triangle_count() + b.triangle_count()
            );
            let ratio = mesh_area(&a) / mesh_area(&footprint);
            assert!((0.73..=1.0001).contains(&ratio));
            let top_coverage = raster_cap(&a);
            let original_coverage = raster_cap(&footprint);
            let leaked = top_coverage
                .iter()
                .zip(&original_coverage)
                .filter(|(a, b)| **a > 0. && **b == 0.)
                .count();
            assert!(
                leaked <= 2,
                "{ch} cap escaped original contour at {leaked} texels"
            );
            println!("{ch} cap area retained={ratio:.3}, outside sample pixels={leaked}");
            assert!(
                a.positions
                    .iter()
                    .all(|p| p[0].hypot(p[2]) <= RADIUS * 0.80)
            );
            assert!(
                b.positions
                    .iter()
                    .all(|p| p[0].hypot(p[2]) <= RADIUS * 0.83)
            );
            let lift = a
                .positions
                .iter()
                .map(|p| p[1] - 0.043 * (1. - (p[0].hypot(p[2]) / RADIUS).powi(2)))
                .fold(0., f32::max);
            assert!(lift > 0.028 && lift < 0.032);
            let mut minimum = f32::INFINITY;
            for t in a.indices.chunks_exact(3) {
                let [u, v, w] = [
                    a.positions[t[0] as usize],
                    a.positions[t[1] as usize],
                    a.positions[t[2] as usize],
                ];
                for weights in [
                    [0.5, 0.5, 0.],
                    [0.5, 0., 0.5],
                    [0., 0.5, 0.5],
                    [1. / 3., 1. / 3., 1. / 3.],
                ] {
                    let p: [f32; 3] = std::array::from_fn(|i| {
                        u[i] * weights[0] + v[i] * weights[1] + w[i] * weights[2]
                    });
                    let dome = 0.043 * (1. - (p[0].hypot(p[2]) / RADIUS).powi(2));
                    minimum = minimum.min(p[1] - dome);
                }
            }
            assert!(
                minimum > 0.025,
                "{ch}: cap chord intersects dome: {minimum}"
            );
            println!("{ch} minimum sampled physical cap clearance={minimum:.5}");

            println!(
                "{ch}: cap={} edge={}",
                a.triangle_count(),
                b.triangle_count()
            );
        }
    }
}
