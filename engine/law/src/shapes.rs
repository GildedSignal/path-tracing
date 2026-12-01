

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64
}
impl Vec3 {
    // Vec3.<init>
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self {
            x,
            y,
            z
        }
    }

    pub(crate) fn block_corner([x, y, z]: crate::BlockPos) -> Self {
        Self::new(x as f64, y as f64, z as f64)
    }

    pub(crate) fn block_bottom_center([x, y, z]: crate::BlockPos) -> Self {
        Self::new(x as f64 + 0.5, y as f64, z as f64 + 0.5)
    }

    // Vec3.lengthSqr
    pub fn length_sqr(self) -> f64 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    // Vec3.horizontalDistanceSqr
    pub fn horizontal_sqr(self) -> f64 {
        self.x * self.x + self.z * self.z
    }

    // Vec3.add
    pub fn plus(self, b: Self) -> Self {
        Self::new(self.x + b.x, self.y + b.y, self.z + b.z)
    }

    // Vec3.subtract
    pub fn minus(self, b: Self) -> Self {
        Self::new(self.x - b.x, self.y - b.y, self.z - b.z)
    }

    // Vec3.multiply
    pub fn multiply(self, b: Self) -> Self {
        Self::new(self.x * b.x, self.y * b.y, self.z * b.z)
    }

    // Vec3.scale
    pub fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    // Vec3.normalize
    pub fn normalize(self) -> Self {
        let len = self.length_sqr().sqrt();
        if len < 1.0e-5f32 as f64 {
            Self::default()
        } else {
            Self::new(self.x / len, self.y / len, self.z / len)
        }
    }

    // Vec3.get
    pub fn get(self, axis: Axis) -> f64 {
        match axis {
            Axis::X => self.x,
            Axis::Y => self.y,
            Axis::Z => self.z
        }
    }

    // Vec3.with
    pub const fn with(mut self, axis: Axis, value: f64) -> Self {
        match axis {
            Axis::X => self.x = value,
            Axis::Y => self.y = value,
            Axis::Z => self.z = value
        }
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X = 0,
    Y = 1,
    Z = 2
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3
}
pub(crate) const ENTITY_PUSH_PADDING: f64 = 0.01;

impl Aabb {
    pub const UNIT: Self = Self::ordered(0.0, 0.0, 0.0, 1.0, 1.0, 1.0);

    /// Bounds already ordered, as in the constant voxel dimensions from the jar.
    pub const fn ordered(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> Self {
        Self { min: Vec3::new(x0, y0, z0), max: Vec3::new(x1, y1, z1) }
    }

    pub const fn unit_face(face: crate::neighbor::Direction, thickness: f64) -> Self {
        Self::UNIT.on_unit_face(face, thickness)
    }

    pub(crate) const fn on_unit_face(self, face: crate::neighbor::Direction, thickness: f64) -> Self {
        let (lo, hi) = if face.axis_step() > 0 { (1.0 - thickness, 1.0) } else { (0.0, thickness) };
        Self { min: self.min.with(face.axis(), lo), max: self.max.with(face.axis(), hi) }
    }

    pub(crate) const fn block_column(width: f64, bottom: f64, top: f64) -> Self {
        let half = width / 2.0;
        let lo = (8.0 - half) / 16.0;
        let hi = (8.0 + half) / 16.0;
        Self::ordered(lo, bottom / 16.0, lo, hi, top / 16.0, hi)
    }

    pub(crate) fn expand_axis(self, axis: Axis, distance: f64) -> Self {
        Self {
            min: self.min.with(axis, self.min.get(axis) + distance.min(0.0)),
            max: self.max.with(axis, self.max.get(axis) + distance.max(0.0)),
        }
    }

    /// Shrinks one side per axis. As in the Java constructor, crossed ends are sorted.
    pub fn contract(self, delta: Vec3) -> Self {
        let (mut min, mut max) = (self.min, self.max);
        for axis in [Axis::X, Axis::Y, Axis::Z] {
            let d = delta.get(axis);
            if d < 0.0 {
                min = min.with(axis, min.get(axis) - d);
            } else if d > 0.0 {
                max = max.with(axis, max.get(axis) - d);
            }
        }
        Self::new(min.x, min.y, min.z, max.x, max.y, max.z)
    }

    pub(crate) fn hull(self, other: Self) -> Self {
        Self::new(
            self.min.x.min(other.min.x), self.min.y.min(other.min.y), self.min.z.min(other.min.z),
            self.max.x.max(other.max.x), self.max.y.max(other.max.y), self.max.z.max(other.max.z),
        )
    }

    pub(crate) fn overlap(self, other: Self) -> Self {
        Self {
            min: Vec3::new(self.min.x.max(other.min.x), self.min.y.max(other.min.y), self.min.z.max(other.min.z)),
            max: Vec3::new(self.max.x.min(other.max.x), self.max.y.min(other.max.y), self.max.z.min(other.max.z)),
        }
    }

    // AABB.<init>
    pub fn new(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> Self {
        Self {
            min: Vec3::new(x0.min(x1), y0.min(y1), z0.min(z1)),
            max: Vec3::new(x0.max(x1), y0.max(y1), z0.max(z1))
        }
    }

    // EntityDimensions.makeBoundingBox
    pub fn player(p: Vec3, height: f32) -> Self {
        let r = (0.6f32 / 2.0f32) as f64;
        Self::new(p.x - r, p.y, p.z - r, p.x + r, p.y + height as f64, p.z + r)
    }

    pub(crate) fn from_bottom(p: Vec3, width: f32, height: f32) -> Self {
        let r = (width / 2.0f32) as f64;
        Self::new(p.x - r, p.y, p.z - r, p.x + r, p.y + height as f64, p.z + r)
    }

    // AABB.move
    pub fn moved(self, v: Vec3) -> Self {
        Self {
            min: self.min.plus(v),
            max: self.max.plus(v)
        }
    }

    // AABB.expandTowards
    pub fn expand(self, v: Vec3) -> Self {
        Self {
            min: self.min.plus(Vec3::new(v.x.min(0.0), v.y.min(0.0), v.z.min(0.0))),
            max: self.max.plus(Vec3::new(v.x.max(0.0), v.y.max(0.0), v.z.max(0.0)))
        }
    }

    // AABB.deflate
    pub fn deflate(self, d: f64) -> Self {
        Self::new(self.min.x+d, self.min.y+d, self.min.z+d, self.max.x-d, self.max.y-d, self.max.z-d)
    }

    // AABB.contains
    pub fn contains(self, p: Vec3) -> bool {
        p.x >= self.min.x && p.x < self.max.x && p.y >= self.min.y && p.y < self.max.y && p.z >= self.min.z && p.z < self.max.z
    }

    // AABB.clip
    pub fn clip(self, from: Vec3, to: Vec3) -> Option<Vec3> {
        let mut t = 1.0;
        crate::basis::ray::clip_face(self, from, to, &mut t, None).map(|_| from.plus(to.minus(from).scale(t)))
    }

    pub(crate) fn clip_or_inside(self, from: Vec3, to: Vec3) -> Option<Vec3> {
        if self.contains(from) { Some(from) } else { self.clip(from, to) }
    }

    // AABB.collidedAlongVector
    pub fn collided_along(self, movement: Vec3, shape: &VoxelShape) -> bool {
        self.collided_along_view(movement, shape.view())
    }

    pub(crate) fn collided_along_view(self, movement: Vec3, shape: ShapeView<'_>) -> bool {
        let center = self.min.plus(self.max).scale(0.5);
        let end = center.plus(movement);
        let inflation = self.max.minus(self.min).scale(0.5).minus(Vec3::new(1.0e-7, 1.0e-7, 1.0e-7));
        shape.grid_cells().filter(|&(_, full)| full).any(|(cell, _)| {
            let bounds = Aabb { min: cell.min.minus(inflation), max: cell.max.plus(inflation) };
            bounds.contains(center) || bounds.contains(end) || bounds.clip(center, end).is_some()
        })
    }

    /// A box a broad phase can bin and test: ordered on every axis, and finite. A degenerate or
    /// non-finite box is in no cell, so no bucket holds it and no query can reach it.
    #[inline]
    pub(crate) fn is_nonempty_finite(self) -> bool {
        let (a, b) = (self.min, self.max);
        a.x < b.x && a.y < b.y && a.z < b.z
            && [a.x, a.y, a.z, b.x, b.y, b.z].into_iter().all(f64::is_finite)
    }

    // AABB.intersects
    #[inline(always)]
    pub fn intersects(self, b: Self) -> bool {
        self.min.x < b.max.x && self.max.x > b.min.x && self.min.y < b.max.y && self.max.y > b.min.y && self.min.z < b.max.z && self.max.z > b.min.z
    }
}

#[derive(Clone, Debug)]
pub struct VoxelShape(std::sync::Arc<ShapeData>);

#[derive(Debug, Default)]
pub struct ShapeData {
    pub coords: [Vec<f64>; 3],
    full: Vec<bool>,
    empty: bool,
    block: bool,
    within_cell: bool,
    single: bool,
}
impl std::ops::Deref for VoxelShape {
    type Target=ShapeData;
    fn deref(&self)->&ShapeData { &self.0 }
}
impl VoxelShape {pub(crate) fn same_owner(&self,other:&Self)->bool {std::sync::Arc::ptr_eq(&self.0,&other.0)}}
impl Default for VoxelShape {
    fn default()->Self {
        static EMPTY: std::sync::OnceLock<VoxelShape> = std::sync::OnceLock::new();
        EMPTY.get_or_init(|| VoxelShape(std::sync::Arc::new(ShapeData { empty:true,within_cell:true,..ShapeData::default() }))).clone()
    }
}
impl ShapeData {
    /// The four flags both constructors recompute from the planes and the cells: `empty`,
    /// `Shapes.block`, `collisionWithinCell`, and the single-cell fast path. `Shapes.create` and
    /// `VoxelShape.move` asked the same four questions of the same data.
    fn of(coords: [Vec<f64>; 3], full: Vec<bool>) -> Self {
        let empty = !full.iter().any(|v| *v);
        let block = coords.iter().all(|c| c.as_slice() == [0.0, 1.0]) && full.as_slice() == [true];
        let within_cell = empty
            || coords.iter().all(|c| c.first().is_some_and(|v| *v >= 0.0) && c.last().is_some_and(|v| *v <= 1.0));
        let single = coords.iter().all(|c| c.len() == 2) && full.as_slice() == [true];
        Self { coords, full, empty, block, within_cell, single }
    }
}

impl VoxelShape {
    // Shapes.create; Shapes.or; BitSetDiscreteVoxelShape
    pub fn boxes(boxes: &[Aabb]) -> Self {
        let mut coords: [Vec<f64>; 3] = std::array::from_fn(|_| Vec::new());
        for b in boxes {
            for axis in [Axis::X, Axis::Y, Axis::Z] {
                coords[axis as usize].extend([b.min.get(axis), b.max.get(axis)]);
            }
        }
        for c in &mut coords {
            c.sort_by(f64::total_cmp);
            c.dedup();
        }
        let [nx, ny, nz] = std::array::from_fn(|a| coords[a].len().saturating_sub(1));
        let mut full = Vec::with_capacity(nx * ny * nz);
        for x in 0..nx {
            for y in 0..ny {
                for z in 0..nz {
                    full.push(boxes.iter().any(|b|
                    coords[0][x] >= b.min.x && coords[0][x+1] <= b.max.x &&
                    coords[1][y] >= b.min.y && coords[1][y+1] <= b.max.y &&
                    coords[2][z] >= b.min.z && coords[2][z+1] <= b.max.z));
                }
            }
        }
        Self(std::sync::Arc::new(ShapeData::of(coords, full)))
    }

    // DiscreteVoxelShape.getSize
    fn sizes(&self) -> [usize; 3] {
        std::array::from_fn(|a| self.coords[a].len().saturating_sub(1))
    }

    // VoxelShape.isEmpty
    pub fn is_empty(&self) -> bool {
        self.empty
    }

    // VoxelShape.move
    pub fn moved(&self, v: Vec3) -> Self {
        let coords: [Vec<f64>;3] = std::array::from_fn(|a| self.coords[a].iter().map(|c| c + [v.x,v.y,v.z][a]).collect());
        Self(std::sync::Arc::new(ShapeData::of(coords, self.full.clone())))
    }

    pub fn view(&self) -> ShapeView<'_> {
        ShapeView { shape: self, offset: None }
    }

    pub fn at(&self, offset: Vec3) -> ShapeView<'_> {
        ShapeView { shape: self, offset: Some(offset) }
    }

    // DiscreteVoxelShape.isFullWide
    pub fn is_full(&self, p: [usize; 3]) -> bool {
        let [nx, ny, nz] = self.sizes();
        p[0] < nx && p[1] < ny && p[2] < nz && self.full[(p[0]*ny + p[1])*nz + p[2]]
    }

    // VoxelShape.collideX
    pub fn collide(&self, axis: Axis, b: Aabb, distance: f64) -> f64 {
        self.view().collide(axis, b, distance)
    }

    // Shapes.block
    pub fn is_block(&self) -> bool {
        self.block
    }

    /// `SupportType.CENTER`'s question on one face: `getFaceShape(face)` is the shape's last
    /// sixteenth along the face's axis (`VoxelShape.calculateFace`), and the jar asks whether it
    /// covers the square `lo..hi` of that face (`CENTER_SUPPORT_SHAPE` is `Block.column(2, 0, 10)`,
    /// the two sixteenths at the middle). `None` when the shape does not reach the face's plane at
    /// all -- a slab's top is not at the cell's top, so its face is empty and the square is not
    /// covered by anything.
    pub fn face_covers(&self, face: crate::neighbor::Direction, lo: f64, hi: f64) -> Option<bool> {
        self.face_covers_rect(face, (lo, hi), (lo, hi))
    }

    /// The same read for a rectangle of the face: `u` and `v` are the two axes the face spans, in
    /// `(axis + 1) % 3`, `(axis + 2) % 3` order. `WallBlock` asks it of the arm it would raise
    /// (`TEST_SHAPES_WALL`), which is a strip at the face's edge, not the middle.
    pub fn face_covers_rect(&self, face: crate::neighbor::Direction, u_r: (f64, f64), v_r: (f64, f64)) -> Option<bool> {
        let view = self.view();
        let a = face.axis() as usize;
        let sizes = view.sizes();
        if sizes[a] == 0 {
            return None;
        }
        let up = face.axis_step() > 0;
        let plane = if up { view.coord(a, sizes[a]) } else { view.coord(a, 0) };
        if if up { plane < 1.0 - 1.0e-9 } else { plane > 1.0e-9 } {
            return None;
        }
        let (u, v) = ((a + 1) % 3, (a + 2) % 3);
        for (ax, (lo, hi)) in [(u, u_r), (v, v_r)] {
            if view.coord(ax, 0) > lo + 1.0e-9 || view.coord(ax, sizes[ax]) < hi - 1.0e-9 {
                return Some(false);
            }
        }
        let mut p = [0usize; 3];
        p[a] = if up { sizes[a] - 1 } else { 0 };
        let (u_lo, u_hi) = u_r;
        let (v_lo, v_hi) = v_r;
        for i in 0..sizes[u] {
            let (u0, u1) = (view.coord(u, i), view.coord(u, i + 1));
            if u1 <= u_lo + 1.0e-9 || u0 >= u_hi - 1.0e-9 {
                continue;
            }
            for j in 0..sizes[v] {
                let (v0, v1) = (view.coord(v, j), view.coord(v, j + 1));
                if v1 <= v_lo + 1.0e-9 || v0 >= v_hi - 1.0e-9 {
                    continue;
                }
                p[u] = i;
                p[v] = j;
                if !view.is_full(p) {
                    return Some(false);
                }
            }
        }
        Some(true)
    }

    pub(crate) fn within_cell(&self)->bool { self.within_cell }

    // Shapes.joinIsNotEmpty; BooleanOp.AND
    pub fn intersects(&self, bounds: Aabb) -> bool {
        self.view().intersects(bounds)
    }
}

/// A borrowed shape with lazy world coordinates. Add the offset to each plane,
/// just as VoxelShape.move does; subtracting it from the body changes rounding.
///
/// A view *is* the shape plus an offset, so everything the offset cannot touch — the cell grid,
/// the emptiness, the flags — is reached through `Deref`; only `coord` is its own.
#[derive(Clone, Copy, Debug)]
pub struct ShapeView<'a> {
    pub shape: &'a VoxelShape,
    offset: Option<Vec3>,
}
impl std::ops::Deref for ShapeView<'_> {
    type Target = VoxelShape;
    fn deref(&self) -> &VoxelShape { self.shape }
}

pub(crate) struct SharedCollider {
    shape: VoxelShape,
    offset: Option<Vec3>,
}
impl SharedCollider {
    pub fn view(&self)->ShapeView<'_> { ShapeView {shape:&self.shape,offset:self.offset} }
}

impl<'a> ShapeView<'a> {
    pub(crate) fn owned(self) -> VoxelShape {
        match self.offset {
            Some(offset) => self.shape.moved(offset),
            None => self.shape.clone(),
        }
    }

    pub(crate) fn grid_cells(self) -> impl Iterator<Item = (Aabb, bool)> + 'a {
        self.indices().map(move |([x, y, z], full)| {
            let bounds = Aabb::new(self.coord(0, x), self.coord(1, y), self.coord(2, z),
                self.coord(0, x + 1), self.coord(1, y + 1), self.coord(2, z + 1));
            (bounds, full)
        })
    }

    fn indices(self) -> impl Iterator<Item = ([usize; 3], bool)> + 'a {
        let [_, ny, nz] = self.sizes();
        self.shape.full.iter().copied().enumerate().map(move |(i, full)| {
            ([i / nz / ny, i / nz % ny, i % nz], full)
        })
    }

    pub(crate) fn max_y(self) -> f64 {
        self.indices().filter(|&(_, full)| full)
            .map(|(p, _)| self.coord(1, p[1] + 1)).fold(f64::NEG_INFINITY, f64::max)
    }

    pub(crate) fn shared(self)->SharedCollider { SharedCollider { shape:self.shape.clone(),offset:self.offset } }
    pub fn coord(self, axis: usize, index: usize) -> f64 {
        let c = self.shape.coords[axis][index];
        match self.offset { Some(v) => c + [v.x,v.y,v.z][axis], None => c }
    }

    pub(crate) fn find_index(self, axis: usize, value: f64) -> i32 {
        // Same binary partition and comparisons as the materialized planes.
        let mut lo = 0;
        let mut hi = self.shape.coords[axis].len();
        while lo < hi {
            let mid = lo + (hi-lo)/2;
            if value >= self.coord(axis,mid) { lo=mid+1; } else { hi=mid; }
        }
        lo as i32 - 1
    }

    pub fn collide(self, axis: Axis, b: Aabb, distance: f64) -> f64 {
        self.collide_report(axis,b,distance,&mut crate::basis::sweep::Outcome::Free)
    }
    pub(crate) fn collide_report(self, axis:Axis,b:Aabb,mut distance:f64,outcome:&mut crate::basis::sweep::Outcome)->f64 {
        if self.is_empty() {
            return distance;
        }
        if distance.abs() < 1.0e-7 {
            *outcome=crate::basis::sweep::Outcome::Hold {plane:outcome.plane(),remainder:distance};
            return 0.0;
        }
        let a = axis as usize;
        let u = (a + 1) % 3;
        let v = (a + 2) % 3;
        let axes = [Axis::X, Axis::Y, Axis::Z];
        if self.shape.single {
            for side in [u,v] {
                if b.min.get(axes[side])+1.0e-7 >= self.coord(side,1)
                    || !(b.max.get(axes[side])-1.0e-7 >= self.coord(side,0)) {
                    return distance;
                }
            }
            let delta=if distance>0.0 {
                if b.max.get(axis)-1.0e-7 >= self.coord(a,0) {return distance;}
                self.coord(a,0)-b.max.get(axis)
            } else {
                if !(b.min.get(axis)+1.0e-7 >= self.coord(a,1)) {return distance;}
                self.coord(a,1)-b.min.get(axis)
            };
            if distance>0.0 {
                if delta>=-1.0e-7 {if delta<distance {*outcome=crate::basis::sweep::Outcome::Clamp {plane:self.coord(a,0)};}distance=distance.min(delta);}
            } else if delta<=1.0e-7 {if delta>distance {*outcome=crate::basis::sweep::Outcome::Clamp {plane:self.coord(a,1)};}distance=distance.max(delta);}
            return distance;
        }
        let sizes = self.sizes();
        let lo_u = self.find_index(u, b.min.get(axes[u])+1.0e-7).max(0) as usize;
        let hi_u = (self.find_index(u, b.max.get(axes[u])-1.0e-7)+1).min(sizes[u] as i32).max(0) as usize;
        let lo_v = self.find_index(v, b.min.get(axes[v])+1.0e-7).max(0) as usize;
        let hi_v = (self.find_index(v, b.max.get(axes[v])-1.0e-7)+1).min(sizes[v] as i32).max(0) as usize;
        let start = if distance > 0.0 {
            self.find_index(a, b.max.get(axis)-1.0e-7)+1
        } else {
            self.find_index(a, b.min.get(axis)+1.0e-7)-1
        };
        let mut i = start;
        while i >= 0 && i < sizes[a] as i32 {
            for j in lo_u..hi_u {
                for k in lo_v..hi_v {
                    let mut p = [0; 3];
                    p[a] = i as usize;
                    p[u] = j;
                    p[v] = k;
                    if self.is_full(p) {
                        let delta = if distance > 0.0 {
                            self.coord(a, i as usize) - b.max.get(axis)
                        } else {
                            self.coord(a, i as usize+1) - b.min.get(axis)
                        };
                        if distance > 0.0 {
                            if delta >= -1.0e-7 {
                                if delta<distance {*outcome=crate::basis::sweep::Outcome::Clamp {plane:self.coord(a,i as usize)};}
                                distance = distance.min(delta);
                            }
                        } else if delta <= 1.0e-7 {
                            if delta>distance {*outcome=crate::basis::sweep::Outcome::Clamp {plane:self.coord(a,i as usize+1)};}
                                distance = distance.max(delta);
                        }
                        return distance;
                    }
                }
            }
            i += if distance > 0.0 {
                1
            } else {
                -1
            };
        }
        distance
    }

    // Shapes.joinIsNotEmpty; BooleanOp.AND
    pub fn intersects(self, bounds: Aabb) -> bool {
        if self.is_empty() {
            return false;
        }
        let axes=[Axis::X, Axis::Y, Axis::Z];
        let indices: [std::ops::Range<usize>; 3]=std::array::from_fn(|a| overlap_range(self, a, bounds.min.get(axes[a]), bounds.max.get(axes[a])));
        for x in indices[0].clone() {
            for y in indices[1].clone() {
                for z in indices[2].clone() {
                    if self.is_full([x, y, z]) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

// IndirectMerger.<init>; IndirectMerger.forMergedIndexes
fn overlap_range(shape: ShapeView<'_>, axis: usize, lower: f64, upper: f64) -> std::ops::Range<usize> {
    if upper-lower < 1.0e-7 {
        return 0..0;
    }
    let second=[lower, upper];
    let mut i=0;
    let mut j=0;
    let mut previous=f64::NAN;
    let mut pending: Option<(i32,i32)> = None;
    let mut range = 0..0;
    let len = shape.shape.coords[axis].len();
    while i<len || j<second.len() {
        let first_done=i>=len;
        let second_done=j>=second.len();
        let take_first=!first_done && (second_done || shape.coord(axis,i)<second[j]+1.0e-7);
        let coordinate;
        if take_first {
            i+=1;
            if j==0 || second_done {
                continue;
            }
            coordinate=shape.coord(axis,i-1);
        } else {
            j+=1;
            if i==0 || first_done {
                continue;
            }
            coordinate=second[j-1];
        }
        let pair=(i as i32-1, j as i32-1);
        if previous>=coordinate-1.0e-7 {
            pending=Some(pair);
        } else {
            if let Some((a,0)) = pending {
                if a >= 0 {
                    if range.is_empty() { range.start=a as usize; }
                    range.end=a as usize+1;
                }
            }
            pending=Some(pair);
            previous=coordinate;
        }
    }
    range
}


#[cfg(test)]
mod fast_path_tests {
    use super::*;

    #[test]
    fn single_box_collide_equals_general_path() {
        let shape = VoxelShape::boxes(&[Aabb::new(0.0, 0.0, 0.0, 1.0, 0.5, 1.0)]);
        let general = VoxelShape(std::sync::Arc::new(ShapeData {
            coords: shape.coords.clone(), full: shape.full.clone(), empty: shape.empty,
            block: shape.block, within_cell: shape.within_cell, single: false,
        }));
        let mut random = 0x12345678u64;
        for trial in 0..96 {
            random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
            let origin = [0.0, 1.0e4, 1.0e6, 3.0e7][trial%4];
            let offset = Vec3::new(origin, -origin, origin);
            let p = Vec3::new(origin+((random>>16)%33) as f64/8.0-2.0,
                -origin+((random>>24)%33) as f64/8.0-2.0, origin+((random>>32)%33) as f64/8.0-2.0);
            let bodies = [Aabb::player(p, 1.8),
                Aabb::new(origin-0.6, -origin, origin+0.1, origin-1.0e-7, -origin+0.5, origin+0.7),
                Aabb::new(origin+1.0-1.0e-7, -origin, origin+0.1, origin+1.6, -origin+0.5, origin+0.7),
                Aabb::new(origin-0.6, -origin+0.5-1.0e-7, origin, origin-0.1, -origin+1.8, origin+0.6)];
            for body in bodies { for axis in [Axis::X, Axis::Y, Axis::Z] {
                for distance in [-4.0, -0.1, -1.0e-7, -1.0e-8, -0.0, 0.0, 1.0e-8, 1.0e-7, 0.1, 4.0] {
                    assert_eq!(shape.at(offset).collide(axis, body, distance).to_bits(),
                        general.at(offset).collide(axis, body, distance).to_bits(), "trial {trial} {axis:?} {body:?} {distance}");
                }
            } }
        }
    }
}


/// A disagreement inherited as evidence, not as a fold.
///
/// `ShapeView::intersects` finds its overlap cells with `overlap_range` (the
/// `IndirectMerger.forMergedIndexes` port); `ShapeView::collide_report` finds the same cells with
/// `find_index` ± 1. Two index searches over one set of planes, and they **do not agree**: the
/// `find_index` form is strictly the more permissive at the epsilon.
///
/// Measured on every `shapes.tsv` shape against 83,470 bodies — the row's own body, plus a body
/// landing on every plane of the shape at offsets `0, ±1e-7, ±1e-8, ±0.5`: **exactly 10 disagree,
/// every one at a ±1e-7 plane offset, and always `overlap_range` = false, `find_index` = true.**
/// The 1,024 `shapes.tsv` bodies do not decide this on their own; these ten are the whole margin.
/// `world.rs` and `core.rs` call `intersects` with body corners that land on exact planes, so the
/// epsilon is reachable, and folding `overlap_range` onto `find_index` would move those calls.
///
/// The ten are pinned below by `shapes.tsv` row and by the body's six `f64` bit patterns
/// (`min.x, min.y, min.z, max.x, max.y, max.z`), so the next lane inherits the evidence instead of
/// rediscovering it. This is the same epsilon question `rays.tsv` decides for `basis::ray`.
#[cfg(test)]
mod known_disagreements {
    use super::*;

    /// `(shapes.tsv row, body bits)`. Every one: `overlap_range` says no overlap, `find_index` yes.
    const DISAGREEMENTS: [(usize, [u64; 6]); 10] = [
        (11, [0xbfe3ffffca501aca, 0x3ff3000000000000, 0x3fe6000000000000, 0x3fd800006b5fca6b, 0x4007e66660000000, 0x3ff49999a0000000]),
        (42, [0xbfd4000000000000, 0x3fe2000000000000, 0xbfe7ffffca501aca, 0x3fd2666680000000, 0x4002e66660000000, 0x3fd000006b5fca6b]),
        (104, [0xbfe7ffffca501aca, 0x3fd4000000000000, 0xbfe4000000000000, 0x3fd000006b5fca6b, 0x4000e66660000000, 0xbf99999800000000]),
        (290, [0x3fec000035afe536, 0x3fe8000000000000, 0x3fd4000000000000, 0x3ffe00001ad7f29b, 0x4004666660000000, 0x3fed333340000000]),
        (371, [0x3fec000035afe536, 0x3ff0000000000000, 0xbfe2000000000000, 0x3ffe00001ad7f29b, 0x4006666660000000, 0x3fa3333400000000]),
        (416, [0x3e7ad7f29ac00000, 0x3fd0000000000000, 0x3fd0000000000000, 0x3ff000001ad7f29b, 0x4000666660000000, 0x3feb333340000000]),
        (444, [0x3fc0000000000000, 0x3fe6000000000000, 0xbfe3ffffca501aca, 0x3fe7333340000000, 0x4003e66660000000, 0x3fd800006b5fca6b]),
        (461, [0x3fe8000035afe536, 0x3fd8000000000000, 0xbff2000000000000, 0x3ffc00001ad7f29b, 0x4001666660000000, 0xbfe0ccccc0000000]),
        (464, [0xbfc0000000000000, 0x3fe0000000000000, 0xc001fffff29406b2, 0x3fde666680000000, 0x4002666660000000, 0xbff3ffffe5280d65]),
        (466, [0x3fb0000000000000, 0xc000fffff29406b2, 0xbfe2000000000000, 0x3fe5333340000000, 0xbff1ffffe5280d65, 0x3fa3333400000000]),
    ];

    fn corpus() -> Vec<Vec<f64>> {
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/shapes.tsv"))
            .lines()
            .filter(|row| !row.starts_with('#'))
            .map(|row| {
                row.split_whitespace()
                    .map(|s| f64::from_bits(u64::from_str_radix(s, 16).unwrap()))
                    .collect()
            })
            .collect()
    }

    fn shape_of(v: &[f64]) -> VoxelShape {
        let boxes: Vec<_> = v[9..27].chunks(6).map(|a| Aabb::new(a[0], a[1], a[2], a[3], a[4], a[5])).collect();
        VoxelShape::boxes(&boxes)
    }

    fn bits(body: &[u64; 6]) -> Aabb {
        let f = |b: u64| f64::from_bits(b);
        Aabb::ordered(f(body[0]), f(body[1]), f(body[2]), f(body[3]), f(body[4]), f(body[5]))
    }

    /// The `find_index` ranges `collide_report` uses, written as the predicate the fold would need.
    fn via_find_index(shape: ShapeView<'_>, bounds: Aabb) -> bool {
        let axes = [Axis::X, Axis::Y, Axis::Z];
        let sizes = shape.shape.sizes();
        let ranges: [std::ops::Range<usize>; 3] = std::array::from_fn(|a| {
            let lo = shape.find_index(a, bounds.min.get(axes[a]) + 1.0e-7).max(0) as usize;
            let hi = (shape.find_index(a, bounds.max.get(axes[a]) - 1.0e-7) + 1)
                .clamp(0, sizes[a] as i32) as usize;
            lo..hi
        });
        for x in ranges[0].clone() {
            for y in ranges[1].clone() {
                for z in ranges[2].clone() {
                    if shape.is_full([x, y, z]) {
                        return true;
                    }
                }
            }
        }
        false
    }

    #[test]
    fn ten_bodies_where_the_two_overlap_searches_disagree() {
        let corpus = corpus();
        for (row, body) in DISAGREEMENTS {
            let shape = shape_of(&corpus[row]);
            let body = bits(&body);
            assert!(!shape.intersects(body), "row {row}: `overlap_range` used to say no overlap");
            assert!(via_find_index(shape.view(), body), "row {row}: `find_index` used to say overlap");
        }
    }

    /// The whole corpus, so a fourth case cannot appear unnoticed, and so the 10 is a measurement
    /// rather than a remembered number. Same 83,470 bodies and the same generator that found them.
    #[test]
    fn the_corpus_holds_exactly_ten() {
        let corpus = corpus();
        let mut differ = Vec::new();
        for (row, v) in corpus.iter().enumerate() {
            let shape = shape_of(v);
            let mut bodies = vec![Aabb::new(v[0], v[1], v[2], v[3], v[4], v[5])];
            for c in 0..3 {
                for i in 0..shape.coords[c].len() {
                    let plane = shape.coords[c][i];
                    for d in [0.0, 1.0e-7, -1.0e-7, 1.0e-8, -1.0e-8, 0.5, -0.5] {
                        let axis = [Axis::X, Axis::Y, Axis::Z][c];
                        let mut b = Aabb::ordered(v[0], v[1], v[2], v[3], v[4], v[5]);
                        b.min = b.min.with(axis, plane + d - 0.25);
                        b.max = b.max.with(axis, plane + d + 0.75);
                        bodies.push(b);
                    }
                }
            }
            for body in bodies {
                if shape.intersects(body) != via_find_index(shape.view(), body) {
                    differ.push((row, [
                        body.min.x.to_bits(), body.min.y.to_bits(), body.min.z.to_bits(),
                        body.max.x.to_bits(), body.max.y.to_bits(), body.max.z.to_bits(),
                    ]));
                }
            }
        }
        assert_eq!(differ, DISAGREEMENTS, "a new disagreement appeared, or one is gone");
    }
}
