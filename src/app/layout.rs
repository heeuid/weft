//! Where the panels and the panes are: the trees of splits, moved, resized, laid out.

use super::*;

/// Window edge a panel (side panel, editor) is docked to.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dock {
    Left,
    Right,
    Top,
    Bottom,
}

impl Dock {
    pub const ALL: [Dock; 4] = [Dock::Left, Dock::Right, Dock::Top, Dock::Bottom];

    pub fn label(self) -> &'static str {
        match self {
            Dock::Left => "left",
            Dock::Right => "right",
            Dock::Top => "top",
            Dock::Bottom => "bottom",
        }
    }
}

/// A kind of panel that can be dragged to another window edge.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Region {
    Side,
    Editor,
    Terms,
}

impl Region {
    pub fn name(self) -> &'static str {
        match self {
            Region::Side => "Side panel",
            Region::Editor => "Editor",
            Region::Terms => "Terminal",
        }
    }
}

/// One panel of the window. Side panels and editors can be split into
/// several (each its own panel in the layout, number `n`; 0 is the first);
/// there is one terminal panel, its panes split inside each tab.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PanelId {
    pub region: Region,
    pub n: u32,
}

impl PanelId {
    pub const TERMS: PanelId = PanelId { region: Region::Terms, n: 0 };

    pub fn first(region: Region) -> PanelId {
        PanelId { region, n: 0 }
    }

    pub fn name(self) -> String {
        if self.n == 0 || self.region == Region::Terms {
            self.region.name().to_string()
        } else {
            format!("{} {}", self.region.name(), self.n + 1)
        }
    }
}

/// The window's panels (side panels, editors, terminals) as a split tree;
/// every panel can be dragged to any side of another one or of the window.
/// Hidden panels stay in the tree (they come back where they were) and are
/// pruned when laid out. Split ids keep a divider's ratio addressable in the
/// pruned tree.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t")]
pub enum Layout {
    /// `n`: which side panel or editor (settings from before there could be
    /// several have none: the first).
    Panel {
        region: Region,
        #[serde(default)]
        n: u32,
    },
    Split { id: u32, vertical: bool, ratio: f32, a: Box<Layout>, b: Box<Layout> },
}

impl Default for Layout {
    /// Files | terminals | editor.
    fn default() -> Layout {
        let panel = |region| Box::new(Layout::panel(PanelId::first(region)));
        Layout::Split {
            id: 1,
            vertical: true,
            ratio: 0.2,
            a: panel(Region::Side),
            b: Box::new(Layout::Split { id: 2, vertical: true, ratio: 0.58, a: panel(Region::Terms), b: panel(Region::Editor) }),
        }
    }
}

impl Layout {
    pub fn panel(p: PanelId) -> Layout {
        Layout::Panel { region: p.region, n: p.n }
    }

    pub fn contains(&self, p: PanelId) -> bool {
        match self {
            Layout::Panel { region, n } => *region == p.region && *n == p.n,
            Layout::Split { a, b, .. } => a.contains(p) || b.contains(p),
        }
    }

    /// Every panel in the tree, in order.
    pub fn panels(&self, out: &mut Vec<PanelId>) {
        match self {
            Layout::Panel { region, n } => out.push(PanelId { region: *region, n: *n }),
            Layout::Split { a, b, .. } => {
                a.panels(out);
                b.panels(out);
            }
        }
    }

    /// A number no panel of `region` has yet.
    pub fn free_n(&self, region: Region) -> u32 {
        let mut all = Vec::new();
        self.panels(&mut all);
        (0..).find(|n| !all.contains(&PanelId { region, n: *n })).unwrap_or(0)
    }

    pub(super) fn max_id(&self) -> u32 {
        match self {
            Layout::Panel { .. } => 0,
            Layout::Split { id, a, b, .. } => (*id).max(a.max_id()).max(b.max_id()),
        }
    }

    /// The tree without the panels `shown` rejects.
    pub fn pruned(&self, shown: &dyn Fn(PanelId) -> bool) -> Option<Layout> {
        match self {
            Layout::Panel { region, n } => shown(PanelId { region: *region, n: *n }).then(|| self.clone()),
            Layout::Split { id, vertical, ratio, a, b } => match (a.pruned(shown), b.pruned(shown)) {
                (Some(a), Some(b)) => Some(Layout::Split { id: *id, vertical: *vertical, ratio: *ratio, a: Box::new(a), b: Box::new(b) }),
                (x, None) | (None, x) => x,
            },
        }
    }

    pub fn remove(self, p: PanelId) -> Option<Layout> {
        match self {
            Layout::Panel { region, n } if region == p.region && n == p.n => None,
            Layout::Panel { .. } => Some(self),
            Layout::Split { id, vertical, ratio, a, b } => match (a.remove(p), b.remove(p)) {
                (Some(a), Some(b)) => Some(Layout::Split { id, vertical, ratio, a: Box::new(a), b: Box::new(b) }),
                (x, None) | (None, x) => x,
            },
        }
    }

    /// `new` beside `target` on its `side`, taking `share` of the space.
    pub(super) fn insert_beside(&mut self, target: PanelId, new: PanelId, side: Dock, share: f32, id: u32) -> bool {
        match self {
            Layout::Panel { region, n } if *region == target.region && *n == target.n => {
                let old = std::mem::replace(self, Layout::panel(new));
                *self = Layout::wrap(old, new, side, share, id);
                true
            }
            Layout::Panel { .. } => false,
            Layout::Split { a, b, .. } => a.insert_beside(target, new, side, share, id) || b.insert_beside(target, new, side, share, id),
        }
    }

    /// `inner` with `new` on its `side`, taking `share` of the space.
    pub(super) fn wrap(inner: Layout, new: PanelId, side: Dock, share: f32, id: u32) -> Layout {
        let panel = Box::new(Layout::panel(new));
        let inner = Box::new(inner);
        let vertical = matches!(side, Dock::Left | Dock::Right);
        match side {
            Dock::Left | Dock::Top => Layout::Split { id, vertical, ratio: share, a: panel, b: inner },
            Dock::Right | Dock::Bottom => Layout::Split { id, vertical, ratio: 1.0 - share, a: inner, b: panel },
        }
    }

    /// A panel's share of the window along one of its edges.
    pub(super) fn edge_share(region: Region) -> f32 {
        match region {
            Region::Side => 0.2,
            Region::Editor => 0.42,
            Region::Terms => 0.6,
        }
    }

    /// Move panel `p` to `side` of panel `target`, or of the whole window (None).
    pub fn moved(self, p: PanelId, target: Option<PanelId>, side: Dock) -> Layout {
        if target == Some(p) || !self.contains(p) {
            return self;
        }
        let id = self.max_id() + 1;
        let Some(mut rest) = self.clone().remove(p) else { return self };
        match target {
            Some(t) if rest.insert_beside(t, p, side, 0.5, id) => rest,
            _ => Layout::wrap(rest, p, side, Layout::edge_share(p.region), id),
        }
    }

    /// A new panel `new` beside `target` (half of its space), or along the
    /// window's `side` (None).
    pub fn added(self, new: PanelId, target: Option<PanelId>, side: Dock) -> Layout {
        match target {
            Some(t) => self.split(t, new, side),
            None if !self.contains(new) => {
                let id = self.max_id() + 1;
                Layout::wrap(self, new, side, Layout::edge_share(new.region), id)
            }
            None => self,
        }
    }

    /// A new panel `new` beside `target`, half of its space.
    pub fn split(mut self, target: PanelId, new: PanelId, side: Dock) -> Layout {
        let id = self.max_id() + 1;
        if self.contains(new) || !self.insert_beside(target, new, side, 0.5, id) {
            return self;
        }
        self
    }

    pub fn ratio_mut(&mut self, split: u32) -> Option<&mut f32> {
        match self {
            Layout::Panel { .. } => None,
            Layout::Split { id, ratio, a, b, .. } => {
                if *id == split {
                    Some(ratio)
                } else {
                    a.ratio_mut(split).or_else(|| b.ratio_mut(split))
                }
            }
        }
    }

    /// Panel rects and dividers (split id, divider rect, vertical, parent rect).
    pub fn rects(&self, rect: Rect, panels: &mut Vec<(PanelId, Rect)>, dividers: &mut Vec<(u32, Rect, bool, Rect)>) {
        match self {
            Layout::Panel { region, n } => panels.push((PanelId { region: *region, n: *n }, rect)),
            Layout::Split { id, vertical, ratio, a, b } => {
                let (ra, rb, handle) = halves(rect, *vertical, *ratio);
                dividers.push((*id, handle, *vertical, rect));
                a.rects(ra, panels, dividers);
                b.rects(rb, panels, dividers);
            }
        }
    }

    /// Each border at the place given for it (along its own axis, in the
    /// window), the others left as they are. Moving one border this way,
    /// with every other one given where it is now, changes only the two
    /// panels beside it (as VS Code's): its ratio alone stretched every
    /// panel on either side of it (side panel | terminal dragged, the
    /// editor left of the terminal grew too).
    pub fn refit(&mut self, rect: Rect, at: &HashMap<u32, f32>) {
        let Layout::Split { id, vertical, ratio, a, b } = self else { return };
        let (start, len) = if *vertical { (rect.left(), rect.width()) } else { (rect.top(), rect.height()) };
        if let Some(&x) = at.get(id).filter(|_| len > 0.0) {
            *ratio = ((x - start) / len).clamp(0.08, 0.92);
        }
        let (ra, rb, _) = halves(rect, *vertical, *ratio);
        a.refit(ra, at);
        b.refit(rb, at);
    }

    /// Each split's ratio.
    pub fn ratios(&self, out: &mut Vec<(u32, f32)>) {
        if let Layout::Split { id, ratio, a, b, .. } = self {
            out.push((*id, *ratio));
            a.ratios(out);
            b.ratios(out);
        }
    }
}

/// A split's two sides and the border between them.
pub(super) fn halves(rect: Rect, vertical: bool, ratio: f32) -> (Rect, Rect, Rect) {
    let gap = 4.0;
    if vertical {
        let x = rect.left() + rect.width() * ratio;
        (
            Rect::from_min_max(rect.min, egui::pos2(x - gap / 2.0, rect.bottom())),
            Rect::from_min_max(egui::pos2(x + gap / 2.0, rect.top()), rect.max),
            Rect::from_min_max(egui::pos2(x - gap / 2.0, rect.top()), egui::pos2(x + gap / 2.0, rect.bottom())),
        )
    } else {
        let y = rect.top() + rect.height() * ratio;
        (
            Rect::from_min_max(rect.min, egui::pos2(rect.right(), y - gap / 2.0)),
            Rect::from_min_max(egui::pos2(rect.left(), y + gap / 2.0), rect.max),
            Rect::from_min_max(egui::pos2(rect.left(), y - gap / 2.0), egui::pos2(rect.right(), y + gap / 2.0)),
        )
    }
}

pub enum Node {
    Leaf(usize),
    /// `vertical`: children side by side (a | b).
    Split { vertical: bool, ratio: f32, a: Box<Node>, b: Box<Node> },
}

impl Node {
    pub fn leaves(&self, out: &mut Vec<usize>) {
        match self {
            Node::Leaf(id) => out.push(*id),
            Node::Split { a, b, .. } => {
                a.leaves(out);
                b.leaves(out);
            }
        }
    }

    pub(super) fn split_leaf(&mut self, target: usize, new_id: usize, vertical: bool) -> bool {
        match self {
            Node::Leaf(id) if *id == target => {
                *self = Node::Split {
                    vertical,
                    ratio: 0.5,
                    a: Box::new(Node::Leaf(target)),
                    b: Box::new(Node::Leaf(new_id)),
                };
                true
            }
            Node::Leaf(_) => false,
            Node::Split { a, b, .. } => a.split_leaf(target, new_id, vertical) || b.split_leaf(target, new_id, vertical),
        }
    }

    pub(super) fn remove(self, target: usize) -> Option<Node> {
        match self {
            Node::Leaf(id) if id == target => None,
            Node::Leaf(id) => Some(Node::Leaf(id)),
            Node::Split { vertical, ratio, a, b } => match (a.remove(target), b.remove(target)) {
                (Some(a), Some(b)) => Some(Node::Split { vertical, ratio, a: Box::new(a), b: Box::new(b) }),
                (Some(x), None) | (None, Some(x)) => Some(x),
                (None, None) => None,
            },
        }
    }

    /// Pane rects plus splitter handles (path to the split node, handle rect, vertical, parent rect).
    pub fn layout(&self, rect: Rect, path: &mut Vec<bool>, panes: &mut Vec<(usize, Rect)>, splits: &mut Vec<(Vec<bool>, Rect, bool, Rect)>) {
        match self {
            Node::Leaf(id) => panes.push((*id, rect)),
            Node::Split { vertical, ratio, a, b } => {
                let gap = 4.0;
                let (ra, rb, handle) = if *vertical {
                    let x = rect.left() + rect.width() * ratio;
                    (
                        Rect::from_min_max(rect.min, egui::pos2(x - gap / 2.0, rect.bottom())),
                        Rect::from_min_max(egui::pos2(x + gap / 2.0, rect.top()), rect.max),
                        Rect::from_min_max(egui::pos2(x - gap / 2.0, rect.top()), egui::pos2(x + gap / 2.0, rect.bottom())),
                    )
                } else {
                    let y = rect.top() + rect.height() * ratio;
                    (
                        Rect::from_min_max(rect.min, egui::pos2(rect.right(), y - gap / 2.0)),
                        Rect::from_min_max(egui::pos2(rect.left(), y + gap / 2.0), rect.max),
                        Rect::from_min_max(egui::pos2(rect.left(), y - gap / 2.0), egui::pos2(rect.right(), y + gap / 2.0)),
                    )
                };
                splits.push((path.clone(), handle, *vertical, rect));
                path.push(false);
                a.layout(ra, path, panes, splits);
                path.pop();
                path.push(true);
                b.layout(rb, path, panes, splits);
                path.pop();
            }
        }
    }

    /// Put pane `src` on `side` of pane `target` (it leaves its own place),
    /// or with no side swap the two.
    pub fn moved(self, src: usize, target: usize, side: Option<Dock>) -> Node {
        if src == target {
            return self;
        }
        let Some(side) = side else {
            let mut n = self;
            n.swap(src, target);
            return n;
        };
        let Some(mut rest) = self.remove(src) else { return Node::Leaf(src) };
        rest.insert_beside(target, src, side);
        rest
    }

    pub(super) fn swap(&mut self, x: usize, y: usize) {
        match self {
            Node::Leaf(id) if *id == x => *id = y,
            Node::Leaf(id) if *id == y => *id = x,
            Node::Leaf(_) => {}
            Node::Split { a, b, .. } => {
                a.swap(x, y);
                b.swap(x, y);
            }
        }
    }

    pub(super) fn insert_beside(&mut self, target: usize, new: usize, side: Dock) -> bool {
        match self {
            Node::Leaf(id) if *id == target => {
                let (old, new) = (Box::new(Node::Leaf(target)), Box::new(Node::Leaf(new)));
                let vertical = matches!(side, Dock::Left | Dock::Right);
                let (a, b) = if matches!(side, Dock::Left | Dock::Top) { (new, old) } else { (old, new) };
                *self = Node::Split { vertical, ratio: 0.5, a, b };
                true
            }
            Node::Leaf(_) => false,
            Node::Split { a, b, .. } => a.insert_beside(target, new, side) || b.insert_beside(target, new, side),
        }
    }

    /// Move the border of the innermost split of this kind (`side_by_side`,
    /// or one above the other) that holds pane `target` by `delta` of that
    /// split, within the limits a drag has (0.1 to 0.9). (Whether the pane
    /// is in this tree, whether a border was moved.)
    pub fn nudge(&mut self, target: usize, side_by_side: bool, delta: f32) -> (bool, bool) {
        match self {
            Node::Leaf(id) => (*id == target, false),
            Node::Split { vertical, ratio, a, b } => {
                let inner = match a.nudge(target, side_by_side, delta) {
                    (true, done) => (true, done),
                    _ => b.nudge(target, side_by_side, delta),
                };
                if inner == (true, false) && *vertical == side_by_side {
                    *ratio = (*ratio + delta).clamp(0.1, 0.9);
                    return (true, true);
                }
                inner
            }
        }
    }

    pub fn ratio_at(&mut self, path: &[bool]) -> Option<&mut f32> {
        match self {
            Node::Leaf(_) => None,
            Node::Split { ratio, a, b, .. } => match path.split_first() {
                None => Some(ratio),
                Some((false, rest)) => a.ratio_at(rest),
                Some((true, rest)) => b.ratio_at(rest),
            },
        }
    }
}

/// A point where borders meet: the vertical ones and the horizontal ones
/// there (indices), so one grip moves them all. Three areas around it: one
/// of each; four (a +): two of one kind.
pub type Junction = (Vec<usize>, Vec<usize>, egui::Pos2);

/// Gather touching (vertical, horizontal, point) pairs into junctions: pairs
/// at the same point belong to one.
pub fn group_junctions(pairs: Vec<(usize, usize, egui::Pos2)>) -> Vec<Junction> {
    let mut out: Vec<Junction> = Vec::new();
    for (v, h, at) in pairs {
        match out.iter_mut().find(|j| (j.2.x - at.x).abs() <= 6.0 && (j.2.y - at.y).abs() <= 6.0) {
            Some(j) => {
                if !j.0.contains(&v) {
                    j.0.push(v);
                }
                if !j.1.contains(&h) {
                    j.1.push(h);
                }
            }
            None => out.push((vec![v], vec![h], at)),
        }
    }
    out
}

/// Where panel borders meet (indices into `dividers`).
pub fn panel_junctions(dividers: &[(u32, Rect, bool, Rect)]) -> Vec<Junction> {
    let mut pairs = Vec::new();
    for (vi, v) in dividers.iter().enumerate().filter(|d| d.1 .2) {
        for (hi, h) in dividers.iter().enumerate().filter(|d| !d.1 .2) {
            if v.1.expand(3.0).intersects(h.1.expand(3.0)) {
                pairs.push((vi, hi, egui::pos2(v.1.center().x, h.1.center().y)));
            }
        }
    }
    group_junctions(pairs)
}

#[cfg(test)]
mod node_tests {
    use super::*;

    fn order(n: &Node) -> Vec<(usize, [i32; 4])> {
        let mut panes = Vec::new();
        n.layout(Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 1000.0)), &mut Vec::new(), &mut panes, &mut Vec::new());
        panes.into_iter().map(|(id, r)| (id, [r.left() as i32, r.top() as i32, r.right() as i32, r.bottom() as i32])).collect()
    }

    fn three() -> Node {
        // 1 | (2 over 3)
        Node::Split { vertical: true, ratio: 0.5, a: Box::new(Node::Leaf(1)), b: Box::new(Node::Split { vertical: false, ratio: 0.5, a: Box::new(Node::Leaf(2)), b: Box::new(Node::Leaf(3)) }) }
    }

    #[test]
    fn a_pane_dropped_on_a_side_of_another() {
        // 3 onto the left of 1: the right column is only 2 now.
        let o = order(&three().moved(3, 1, Some(Dock::Left)));
        let at = |id| o.iter().find(|p| p.0 == id).unwrap().1;
        assert!(at(3)[0] < at(1)[0] && at(3)[1] == at(1)[1], "3 left of 1: {o:?}");
        assert_eq!((at(2)[1], at(2)[3]), (0, 1000), "2 has the whole right column: {o:?}");
    }

    #[test]
    fn dropped_in_the_middle_they_swap() {
        let o = order(&three().moved(1, 3, None));
        assert_eq!(o.iter().map(|p| p.0).collect::<Vec<_>>(), [3, 2, 1]);
        // On itself: nothing.
        assert_eq!(order(&three().moved(2, 2, Some(Dock::Top))), order(&three()));
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use Dock::*;

    const SIDE: PanelId = PanelId { region: Region::Side, n: 0 };
    const EDITOR: PanelId = PanelId { region: Region::Editor, n: 0 };
    const TERMS: PanelId = PanelId::TERMS;

    fn order(l: &Layout) -> Vec<(PanelId, [i32; 4])> {
        let mut panels = Vec::new();
        l.rects(Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 1000.0)), &mut panels, &mut Vec::new());
        panels.into_iter().map(|(r, x)| (r, [x.left() as i32, x.top() as i32, x.right() as i32, x.bottom() as i32])).collect()
    }

    #[test]
    fn terminal_moves_like_any_panel() {
        // Default: side | terms | editor. Terminal to the right window edge.
        let l = Layout::default().moved(TERMS, None, Right);
        let o = order(&l);
        assert_eq!(o.last().unwrap().0, TERMS, "{o:?}");
        assert!(o.last().unwrap().1[0] > 300, "terminal on the right: {o:?}");
    }

    #[test]
    fn junction_where_three_panels_meet() {
        // EDITOR under the side panel: the column's horizontal border meets
        // the vertical one beside the terminal.
        let l = Layout::default().moved(EDITOR, Some(SIDE), Bottom);
        let mut dividers = Vec::new();
        l.rects(Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 1000.0)), &mut Vec::new(), &mut dividers);
        let j = super::panel_junctions(&dividers);
        assert_eq!(j.len(), 1, "{dividers:?}");
        let (vs, hs, at) = &j[0];
        assert_eq!((vs.len(), hs.len()), (1, 1));
        assert_eq!((at.x, at.y), (dividers[vs[0]].1.center().x, dividers[hs[0]].1.center().y));
        // Four panels in a +: both columns split at the same height. One
        // junction holding the vertical border and both horizontal ones.
        let plus = Layout::Split {
            id: 1,
            vertical: true,
            ratio: 0.5,
            a: Box::new(Layout::Split { id: 2, vertical: false, ratio: 0.5, a: Box::new(Layout::panel(SIDE)), b: Box::new(Layout::panel(EDITOR)) }),
            b: Box::new(Layout::Split { id: 3, vertical: false, ratio: 0.5, a: Box::new(Layout::panel(TERMS)), b: Box::new(Layout::panel(SIDE)) }),
        };
        let mut dividers = Vec::new();
        plus.rects(Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 1000.0)), &mut Vec::new(), &mut dividers);
        let j = super::panel_junctions(&dividers);
        assert_eq!(j.len(), 1, "{j:?}");
        assert_eq!((j[0].0.len(), j[0].1.len()), (1, 2), "one vertical, two horizontal");
        // SIDE by side only (the default): borders never meet.
        let mut dividers = Vec::new();
        Layout::default().rects(Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 1000.0)), &mut Vec::new(), &mut dividers);
        assert!(super::panel_junctions(&dividers).is_empty());
    }

    /// A border dragged moves the two panels beside it only: editor |
    /// terminal | side panel, the terminal | side border dragged, the
    /// editor keeps its width (it grew with the terminal before).
    #[test]
    fn a_border_moves_its_two_panels_only() {
        // (editor | terminal) | side panel: border 1 is terminal | side.
        let l = Layout::Split {
            id: 1,
            vertical: true,
            ratio: 0.8,
            a: Box::new(Layout::Split { id: 2, vertical: true, ratio: 0.3, a: Box::new(Layout::panel(EDITOR)), b: Box::new(Layout::panel(TERMS)) }),
            b: Box::new(Layout::panel(SIDE)),
        };
        let area = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 1000.0));
        let at_of = |p: PanelId, l: &Layout| order(l).into_iter().find(|x| x.0 == p).unwrap().1;
        let mut dividers = Vec::new();
        l.rects(area, &mut Vec::new(), &mut dividers);
        let now: HashMap<u32, f32> = dividers.iter().map(|d| (d.0, d.1.center().x)).collect();
        let (ed, side) = (at_of(EDITOR, &l), at_of(SIDE, &l));
        // Terminal | side dragged 150 to the left: the editor stays.
        let mut at = now.clone();
        at.insert(1, now[&1] - 150.0);
        let mut moved = l.clone();
        moved.refit(area, &at);
        assert_eq!(at_of(EDITOR, &moved), ed, "the editor stays as it was");
        assert!((at_of(SIDE, &moved)[0] - (side[0] - 150)).abs() <= 1, "the side panel grew to the left");
        // Editor | terminal dragged: the side panel stays.
        let mut at = now.clone();
        at.insert(2, now[&2] + 100.0);
        let mut moved = l.clone();
        moved.refit(area, &at);
        assert_eq!(at_of(SIDE, &moved), side, "the side panel stays as it was");
        assert!((at_of(EDITOR, &moved)[2] - (ed[2] + 100)).abs() <= 1);
    }

    #[test]
    fn stacking_inside_a_column() {
        // EDITOR dropped on the bottom half of the side panel: they share the left column.
        let l = Layout::default().moved(EDITOR, Some(SIDE), Bottom);
        let o = order(&l);
        let side = o.iter().find(|p| p.0 == SIDE).unwrap().1;
        let ed = o.iter().find(|p| p.0 == EDITOR).unwrap().1;
        assert_eq!(side[0], ed[0], "same column");
        assert!(ed[1] > side[1], "editor below");
        // And the terminal can go into that column too, top.
        let l = l.moved(TERMS, Some(SIDE), Top);
        assert!(order(&l).iter().all(|p| p.1[0] == 0), "all three stacked: {:?}", order(&l));
    }

    #[test]
    fn hidden_panels_keep_their_place() {
        let l = Layout::default();
        let shown = l.pruned(&|r| r != EDITOR).unwrap();
        assert!(!shown.contains(EDITOR) && shown.contains(TERMS));
        // The stored tree still has the editor where it was.
        assert_eq!(order(&l).last().unwrap().0, EDITOR);
        // A divider of the pruned tree is the stored one.
        let Layout::Split { id, .. } = shown else { panic!() };
        let mut l = l;
        *l.ratio_mut(id).unwrap() = 0.3;
        assert_eq!(l.pruned(&|_| true).map(|x| matches!(x, Layout::Split { ratio, .. } if ratio == 0.3)), Some(true));
    }

    #[test]
    fn settings_from_before_split_panels_still_load() {
        // A layout saved before panels had numbers: each is the first of its kind.
        let old = r#"{"t":"Split","id":1,"vertical":true,"ratio":0.2,"a":{"t":"Panel","region":"Side"},"b":{"t":"Panel","region":"Terms"}}"#;
        let l: Layout = serde_json::from_str(old).unwrap();
        assert!(l.contains(SIDE) && l.contains(TERMS));
    }

    #[test]
    fn a_second_editor_beside_the_first() {
        let l = Layout::default();
        let n = l.free_n(Region::Editor);
        assert_eq!(n, 1);
        let second = PanelId { region: Region::Editor, n };
        let l = l.split(EDITOR, second, Bottom);
        let o = order(&l);
        let (a, b) = (o.iter().find(|p| p.0 == EDITOR).unwrap().1, o.iter().find(|p| p.0 == second).unwrap().1);
        assert_eq!((a[0], a[2]), (b[0], b[2]), "same column");
        assert!(b[1] > a[1], "below");
        assert_eq!(l.free_n(Region::Editor), 2);
        // It moves like any panel, and goes away on its own.
        let l = l.moved(second, Some(SIDE), Top);
        assert!(l.contains(second));
        let l = l.remove(second).unwrap();
        assert!(!l.contains(second) && l.contains(EDITOR));
        // Splitting off a panel already there does nothing.
        assert_eq!(Layout::default().split(EDITOR, SIDE, Left), Layout::default());
    }

    #[test]
    fn dropping_on_itself_changes_nothing() {
        assert_eq!(Layout::default().moved(SIDE, Some(SIDE), Left), Layout::default());
    }
}
