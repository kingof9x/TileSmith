//! Undo and redo (UN in today's app): after every edit the design is compared with the copy taken before it, and a
//! change becomes one undo step with a short label. Edits to the same setting within 1.5 s (typing a number digit by
//! digit) count as one step that keeps the newest label. Up to 20 steps.
use crate::project::Project;
use std::time::{Duration, Instant};

pub const MAX: usize = 20;

pub struct Undo {
    /// undo steps, oldest first: what the design was before each change, and the change's label
    st: Vec<(String, Project)>,
    rd: Vec<(String, Project)>,
    last: Project,
    group: String,
    t: Instant,
}

impl Undo {
    pub fn new(p: &Project) -> Undo {
        Undo {
            st: vec![],
            rd: vec![],
            last: p.clone(),
            group: String::new(),
            t: Instant::now(),
        }
    }

    /// unBase(): takes the design as it is now as the base the next edit is compared with (after opening a file)
    pub fn base(&mut self, p: &Project) {
        self.last = p.clone();
        self.group.clear();
    }

    /// unCheck(): call after an edit; records it as an undo step when the design changed
    pub fn check(&mut self, p: &Project, label: &str) {
        if *p == self.last {
            return;
        }
        let g = label.split(" → ").next().unwrap_or("").to_string();
        if g == self.group && self.t.elapsed() < Duration::from_millis(1500) && !self.st.is_empty()
        {
            self.st.last_mut().unwrap().0 = label.to_string();
        } else {
            self.st.push((
                label.to_string(),
                std::mem::replace(&mut self.last, p.clone()),
            ));
            if self.st.len() > MAX {
                self.st.remove(0);
            }
        }
        self.rd.clear();
        self.last = p.clone();
        self.group = g;
        self.t = Instant::now();
    }

    /// unUndo(n): goes back n steps; returns the label of the last step undone
    pub fn undo(&mut self, p: &mut Project, n: usize) -> Option<String> {
        let mut lbl = None;
        for _ in 0..n {
            let Some((l, snap)) = self.st.pop() else {
                break;
            };
            self.rd.push((l.clone(), std::mem::replace(p, snap)));
            lbl = Some(l);
        }
        self.base(p);
        lbl
    }

    /// unRedo(): redoes the last undone step
    pub fn redo(&mut self, p: &mut Project) -> Option<String> {
        let (l, snap) = self.rd.pop()?;
        self.st.push((l.clone(), std::mem::replace(p, snap)));
        self.base(p);
        Some(l)
    }

    /// labels of the undo steps, newest first
    pub fn labels(&self) -> Vec<String> {
        self.st.iter().rev().map(|s| s.0.clone()).collect()
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.rd.last().map(|s| s.0.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps() {
        let mut p = Project::default();
        let mut u = Undo::new(&p);
        p.set("cols", "8");
        u.check(&p, "Columns → 8");
        // a second edit to the same box right away joins the step
        p.set("cols", "9");
        u.check(&p, "Columns → 9");
        p.add_wall(false);
        u.check(&p, "Add wall");
        assert_eq!(u.labels(), vec!["Add wall", "Columns → 9"]);
        // nothing changed: no step
        u.check(&p, "Columns → 9");
        assert_eq!(u.labels().len(), 2);
        assert_eq!(u.undo(&mut p, 2).as_deref(), Some("Columns → 9"));
        assert_eq!(p.canvas().walls.len(), 1);
        assert_eq!(p.get_f("cols"), 6.0);
        assert_eq!(u.redo(&mut p).as_deref(), Some("Columns → 9"));
        assert_eq!(p.get_f("cols"), 9.0);
        assert_eq!(u.redo_label(), Some("Add wall"));
    }
}
