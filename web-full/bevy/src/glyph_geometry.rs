//! Tiny cached beveled glyph geometry. Fonts are AT the checked-in OFL face,
//! not user data. Cap fill uses a nonzero winding slab decomposition so
//! inner counters and overlapping paths remain correct.
use ttf_parser::{Face, OutlineBuilder};
type Pt = [f32; 2];
const RADIUS: f32 = 0.416;
const CAP_RISE: f32 = 0.0175;
const BEVEL: f32 = 0.0065;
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
#[derive(Default)]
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
fn side(c: &[Vec<Pt>]) -> RawMesh {
    let es = edges(c);
    let mut mesh = RawMesh::default();
    for contour in c {
        let n = contour.len();
        let out: Vec<Option<Pt>> = (0..n)
            .map(|i| {
                let a = contour[i];
                let b = contour[(i + 1) % n];
                let d = unit(sub(b, a));
                if len(d) < EPS {
                    return None;
                }
                let q = [d[1], -d[0]];
                let m = mul(add(a, b), 0.5);
                let right = winding(add(m, mul(q, 0.0014)), &es) == 0;
                let left = winding(add(m, mul(q, -0.0014)), &es) == 0;
                match (right, left) {
                    (true, false) => Some(q),
                    (false, true) => Some(mul(q, -1.)),
                    _ => None,
                }
            })
            .collect();
        let corner = |i: usize, edge: Pt| {
            let v = match (out[(i + n - 1) % n], out[i]) {
                (Some(a), Some(b)) => unit(add(a, b)),
                (Some(a), None) | (None, Some(a)) => a,
                _ => edge,
            };
            if len(v) < EPS {
                return mul(edge, BEVEL);
            }
            mul(v, BEVEL / dot(v, edge).abs().clamp(0.66, 1.))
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
            let smooth_corner = |i| {
                let d = unit(corner(i, o));
                [d[0] * 0.88, 0.475, d[1] * 0.88]
            };
            let na = smooth_corner(i);
            let nb = smooth_corner(j);
            let norm = [o[0] * 0.88, 0.475, o[1] * 0.88];
            let aa = mesh.push(a, cap_rise(a[0]), na);
            let bb = mesh.push(b, cap_rise(b[0]), nb);
            let cc = mesh.push(b0, 0.0008, nb);
            let dd = mesh.push(a0, 0.0008, na);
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
    mesh
}
pub fn glyph(font: &Face<'_>, ch: char) -> (RawMesh, RawMesh) {
    let mut o = Outline::default();
    font.outline_glyph(font.glyph_index(ch).expect("required Han glyph"), &mut o)
        .expect("glyf contour");
    o.finish();
    normalize(&mut o.contours);
    let a = cap(&o.contours);
    let b = side(&o.contours);
    assert!(a.triangle_count() > 0 && b.triangle_count() > 0);
    assert!(
        a.triangle_count() + b.triangle_count() < 6500,
        "glyph geometry bounded"
    );
    (a, b)
}
#[cfg(test)]
mod tests {
    use super::*;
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
    fn actual_all_han_bounded_positive_bevel() {
        let f = Face::parse(include_bytes!("../assets/DichTranHanKai-Bold.ttf"), 0).unwrap();
        for ch in [
            '帥', '仕', '相', '傌', '俥', '炮', '兵', '將', '士', '象', '馬', '車', '砲', '卒',
        ] {
            let (a, b) = glyph(&f, ch);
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
            assert!(lift > 0.015 && lift < 0.020);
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
                minimum > 0.012,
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
