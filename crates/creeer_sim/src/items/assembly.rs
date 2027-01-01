//! Things made of pieces (G1.6d, ADR-0030): a tool is parts placed in its own frame (its grip at
//! the origin, its haft along +x, the head's edge towards +y), held together by bindings. What
//! it is to swing (mass, inertia about the grip, balance, reach) follows from the parts alone,
//! so a knapped stone on a stick and a forged steel axe are one kind of thing, and a single
//! piece held in the hand is swung by the same rule.

use super::{Form, Item, Piece, WorkingEnd};
use creeer_math::det;
use creeer_math::glam::{DMat3, DQuat, DVec3, Vec3Swizzles};

/// A part of an assembly: a piece where it sits and how it is turned (the assembly's frame).
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub piece: Piece,
    pub at: DVec3,
    pub turn: DQuat,
}

/// Pieces made into one thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Assembly {
    pub parts: Vec<Part>,
    /// What binds them (bark strips wound about the joint), by their own pieces.
    pub bindings: Vec<Piece>,
    /// The most force the joint holds before the head works loose (N).
    pub hold: f64,
}

/// A thing as it is swung about its grip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swinging {
    /// Its mass (kg), its radius of gyration about the grip (m), how far out its centre of mass
    /// is (m), and how far out it strikes (m).
    pub mass: f64,
    pub gyration: f64,
    pub carry: f64,
    pub strike: f64,
    /// Which part strikes (the farthest out).
    pub head: usize,
}

/// A form's moments of inertia about its centre along its own axes (kg·m², for `mass`).
fn moments(form: Form, mass: f64) -> DVec3 {
    let box_ = |s: DVec3, k: f64| {
        DVec3::new(
            s.y * s.y + s.z * s.z,
            s.x * s.x + s.z * s.z,
            s.x * s.x + s.y * s.y,
        ) * (mass / k)
    };
    match form {
        Form::Block { size } => box_(size, 12.0),
        // An ellipsoid of semi-axes size/2: m(b² + c²)/5, so (size)²/20.
        Form::Lump { size } => box_(size, 20.0),
        Form::Ball { radius } => DVec3::splat(0.4 * mass * radius * radius),
        Form::Rod { radius, length } => {
            let across = mass * (3.0 * radius * radius + length * length) / 12.0;
            DVec3::new(0.5 * mass * radius * radius, across, across)
        }
    }
}

impl Part {
    /// Its box's half extents along the assembly's axes.
    pub(crate) fn half(&self) -> DVec3 {
        let e = match self.piece.form {
            Form::Block { size } | Form::Lump { size } => size * 0.5,
            Form::Ball { radius } => DVec3::splat(radius),
            Form::Rod { radius, length } => DVec3::new(length * 0.5, radius, radius),
        };
        let m = DMat3::from_quat(self.turn);
        DVec3::new(
            m.row(0).abs().dot(e),
            m.row(1).abs().dot(e),
            m.row(2).abs().dot(e),
        )
    }
}

impl Assembly {
    /// Its mass, bindings included (kg).
    pub fn mass(&self) -> f64 {
        let parts: f64 = self.parts.iter().map(|p| p.piece.mass()).sum();
        parts + self.bindings.iter().map(Piece::mass).sum::<f64>()
    }

    /// Its box in its own frame: least and most corners.
    pub fn bounds(&self) -> (DVec3, DVec3) {
        (self.parts.iter()).fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| {
            (lo.min(p.at - p.half()), hi.max(p.at + p.half()))
        })
    }

    /// Its box's edges, longest first (m).
    pub fn extents(&self) -> [f64; 3] {
        let (lo, hi) = self.bounds();
        let mut e = (hi - lo).to_array();
        e.sort_by(|a, b| b.total_cmp(a));
        e
    }

    /// Where the hand grips this assembly (m, assembly frame): the origin for
    /// multi-part framed or hinged assemblies built around the grip (more than
    /// two parts, e.g. a bow frame or dividers), or the balance point along `+x`
    /// for a single piece or two-part hafted tool.
    pub fn grip_offset(&self) -> DVec3 {
        if self.parts.len() > 2 {
            DVec3::ZERO
        } else if let Some((haft, _)) = self.in_line() {
            haft.at
        } else {
            DVec3::X * self.swinging().carry
        }
    }

    /// Its haft and its blade, edged or toothed, if that is set in the haft's end and lies wholly beyond it,
    /// as a knife's or a chisel's (ADR-0130): held by the haft and pushed, not swung.
    fn in_line(&self) -> Option<(&Part, &Part)> {
        let [haft, blade] = self.parts.as_slice() else {
            return None;
        };
        let beyond = blade.at.x - blade.half().x >= haft.at.x + haft.half().x - 1e-3;
        let toothed = matches!(blade.piece.working, Some(WorkingEnd::Toothed { .. }));
        let works = blade.piece.edge.is_some() || toothed;
        (haft.piece.edge.is_none() && works && beyond).then_some((haft, blade))
    }

    /// Whether it works by being swung: nothing on it is drawn, pushed or turned along its work.
    pub fn is_swung(&self) -> bool {
        self.drawn_edge().is_none()
            && self.pushed_edge().is_none()
            && self.bit().is_none()
            && self.line_point().is_none()
    }

    /// Its edge, if it is one pushed across itself: as [`Self::drawn_edge`] tells a saw's.
    pub fn pushed_edge(&self) -> Option<(DVec3, DVec3, DVec3, f64)> {
        let (_, blade) = self.in_line()?;
        let (Form::Block { size }, Some(edge)) = (blade.piece.form, blade.piece.edge) else {
            return None;
        };
        // (Along the haft, as every wedge's edge is: `edge_axis_of`.)
        let out = blade.turn * DVec3::Y;
        Some((
            blade.at + out * (0.5 * size.y),
            blade.turn * DVec3::X,
            out,
            edge.length.min(size.x),
        ))
    }

    /// The point it draws lines with, if it has one, in line with its haft and beyond it (a
    /// scribe's; an awl's only pricks): its tip and the way it points, in the assembly's frame.
    pub fn line_point(&self) -> Option<(DVec3, DVec3)> {
        let [haft, head] = self.parts.as_slice() else {
            return None;
        };
        let Some(WorkingEnd::Point { mark: Some(m), .. }) = head.piece.working else {
            return None;
        };
        let (tip, way) = (tip_of(head)?, head.turn * DVec3::X);
        let beyond = tip.x > haft.at.x + haft.half().x;
        let in_line = way.x > 1.0 - 1e-9 && (tip - haft.at).yz().length() < 1e-3;
        (m != crate::solid::MARK_PRICK && beyond && in_line).then_some((tip, way))
    }

    /// How wide its toothed blade files, if it does (m; `ContactProfile::files`).
    pub fn files(&self) -> Option<f64> {
        self.parts.iter().find_map(|p| p.piece.contact().files())
    }

    /// How thick that is, and so how wide it files turned onto its edge (m).
    pub fn files_on_edge(&self) -> Option<f64> {
        let blade = (self.parts.iter()).find(|p| p.piece.contact().files().is_some())?;
        Some(2.0 * blade.half().min_element())
    }

    /// Its blade, if it has a toothed one, drawn along what it cuts: the middle of the teeth's
    /// edge, the way it runs forward from the grip, the way the teeth face (from the middle of
    /// the whole, across the blade) and its length (m), in the assembly's frame.
    pub fn drawn_edge(&self) -> Option<(DVec3, DVec3, DVec3, f64)> {
        let blade = self.parts.iter().find(|p| {
            matches!(
                p.piece.contact(),
                crate::items::ContactProfile::Toothed { .. }
            )
        })?;
        let Form::Block { size } = blade.piece.form else {
            return None;
        };
        let mut axes = [(size.x, DVec3::X), (size.y, DVec3::Y), (size.z, DVec3::Z)];
        axes.sort_by(|a, b| b.0.total_cmp(&a.0));
        // (A file's teeth are on its broad sides.)
        let faces = if blade.piece.contact().files().is_some() {
            2
        } else {
            1
        };
        let ((length, along), (deep, out)) = (axes[0], axes[faces]);
        let towards = |way: DVec3, from: DVec3| {
            let way = blade.turn * way;
            way * if way.dot(blade.at - from) < 0.0 {
                -1.0
            } else {
                1.0
            }
        };
        let middle = (self.parts.iter())
            .map(|p| p.at * p.piece.mass())
            .sum::<DVec3>()
            / self.mass();
        let (along, out) = (towards(along, self.grip_offset()), towards(out, middle));
        Some((blade.at + out * (0.5 * deep), along, out, length))
    }

    /// As swung about its grip (the origin), about the axis across the haft and the head (z).
    pub fn swinging(&self) -> Swinging {
        let mass = self.mass();
        let (mut inertia, mut moment) = (0.0, DVec3::ZERO);
        // What strikes: the farthest out of the parts with an edge, if any has one (a small
        // flake in a split haft's end reaches a little less far than the haft: the haft's blunt
        // end struck, and every blow broke the tool, G2.8, the user's play); else the farthest.
        let (mut strike, mut head, mut edged) = (0.0, 0, false);
        for (k, p) in self.parts.iter().enumerate() {
            let m = p.piece.mass();
            let own = DMat3::from_quat(p.turn)
                * DMat3::from_diagonal(moments(p.piece.form, m))
                * DMat3::from_quat(p.turn).transpose();
            inertia += own.z_axis.z + m * (p.at.x * p.at.x + p.at.y * p.at.y);
            moment += p.at * m;
            let reach = (p.at.truncate() + p.half().truncate()).length();
            let sharp = p.piece.edge.is_some() || p.piece.working.is_some();
            if (sharp && !edged) || (sharp == edged && reach > strike) {
                (strike, head, edged) = (reach, k, sharp);
            }
        }
        Swinging {
            mass,
            gyration: (inertia / mass).sqrt(),
            carry: (moment / mass).truncate().length(),
            strike,
            head,
        }
    }
}

impl Item {
    /// As swung in the hand: a made thing about its grip; a single piece about its end (held by
    /// it along its longest axis, as a stick is, or a hammerstone in the fist). None for a bulk.
    pub fn swinging(&self) -> Option<Swinging> {
        match self {
            Self::Made(a) => Some(a.swinging()),
            Self::Piece(p, _) => Some(Assembly::held(p.clone()).swinging()),
            Self::Bulk(_) => None,
        }
    }

    /// The piece that strikes when it is swung.
    pub fn head(&self) -> Option<&Piece> {
        match self {
            Self::Made(a) => a.parts.get(a.swinging().head).map(|p| &p.piece),
            Self::Piece(p, _) => Some(p),
            Self::Bulk(_) => None,
        }
    }
}

impl Assembly {
    /// One piece as held by the end of its longest axis.
    pub fn held(piece: Piece) -> Self {
        let long = piece.form.extents()[0];
        let turn = match piece.form {
            // A block's or lump's longest axis is its x (its sizes in order) once sorted; turned so.
            Form::Block { size } | Form::Lump { size } if size.y > size.x => {
                DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2)
            }
            _ => DQuat::IDENTITY,
        };
        Self {
            parts: vec![Part {
                piece,
                at: DVec3::X * (0.5 * long),
                turn,
            }],
            bindings: Vec::new(),
            hold: f64::INFINITY,
        }
    }

    /// The two marking-point parts (a two-legged tool's legs), if this
    /// assembly has exactly two parts whose working end is a marking
    /// point — geometry, never a tool identity (LAWS 7).
    fn marking_pair(&self) -> Option<[usize; 2]> {
        let idx: Vec<usize> = self
            .parts
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                matches!(
                    p.piece.working,
                    Some(WorkingEnd::Point { mark: Some(_), .. })
                )
            })
            .map(|(i, _)| i)
            .collect();
        (idx.len() == 2).then(|| [idx[0], idx[1]])
    }

    /// The working tips (m, assembly frame) of the two marking legs: the
    /// far end of each leg piece along its own +x. `None` unless there
    /// are exactly two marking parts on rod/block forms.
    pub fn marking_tips(&self) -> Option<[DVec3; 2]> {
        let [i, j] = self.marking_pair()?;
        Some([tip_of(&self.parts[i])?, tip_of(&self.parts[j])?])
    }

    /// Whether it is one bar bent to a shape: lengths of round bar of one material, unbound.
    pub fn is_bent_bar(&self) -> bool {
        let first = self.parts.first();
        self.parts.len() > 1
            && self.bindings.is_empty()
            && (self.parts.iter()).all(|p| {
                matches!(p.piece.form, Form::Rod { .. })
                    && first.is_some_and(|f| f.piece.material == p.piece.material)
            })
    }

    /// Sets the two marking legs' tip opening (m) by turning them
    /// symmetrically about the hinge axis through the grip (the origin,
    /// where the builder seats the hinge): each leg turns by
    /// `asin(opening / 2L)` about z, `L` its length, so the tips stand
    /// exactly `opening` apart. Refuses (leaving the legs untouched) a
    /// negative or non-finite opening, an opening past twice the shorter
    /// leg, or an assembly with no marking pair. Returns whether the
    /// opening now measures as asked (within 1e-9 m).
    pub fn set_marking_opening(&mut self, opening: f64) -> bool {
        if !(opening >= 0.0 && opening.is_finite()) {
            return false;
        }
        let Some([i, j]) = self.marking_pair() else {
            return false;
        };
        let mut lens = [0.0f64; 2];
        for (k, idx) in [i, j].iter().enumerate() {
            lens[k] = match self.parts[*idx].piece.form {
                Form::Rod { length, .. } => length,
                Form::Block { size } => size.x,
                Form::Ball { .. } | Form::Lump { .. } => return false,
            };
            if !lens[k].is_finite() || lens[k] <= 0.0 {
                return false;
            }
        }
        if opening > 2.0 * lens[0].min(lens[1]) {
            return false;
        }
        // Verify before mutating: the candidate tips (each leg turned by
        // asin(opening/2L) about the hinge) must stand exactly `opening`
        // apart — unequal legs cannot, and a refused setting must leave
        // the legs exactly as they were.
        let mut turns = [DQuat::IDENTITY; 2];
        let mut tips = [DVec3::ZERO; 2];
        for (k, len) in lens.iter().enumerate() {
            let sign = if k == 0 { 1.0 } else { -1.0 };
            let ang = sign * det::asin((opening / (2.0 * len)).clamp(0.0, 1.0));
            turns[k] = DQuat::from_rotation_z(ang);
            tips[k] = turns[k] * (DVec3::X * len);
        }
        if !tips[0].is_finite()
            || !tips[1].is_finite()
            || ((tips[0] - tips[1]).length() - opening).abs() > 1e-9
        {
            return false;
        }
        for (k, idx) in [i, j].iter().enumerate() {
            let part = &mut self.parts[*idx];
            part.turn = turns[k];
            part.at = turns[k] * (DVec3::X * (0.5 * lens[k]));
        }
        true
    }
}

/// A leg part's working tip (m, assembly frame): the far end along its
/// +x (a rod's end, a block's +x face centre). `None` for ball/lump forms.
fn tip_of(part: &Part) -> Option<DVec3> {
    let along = match part.piece.form {
        Form::Rod { length, .. } => length * 0.5,
        Form::Block { size } => size.x * 0.5,
        Form::Ball { .. } | Form::Lump { .. } => return None,
    };
    Some(part.at + part.turn * (DVec3::X * along))
}
