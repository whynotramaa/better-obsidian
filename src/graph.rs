use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::note::{Hit, Index};

#[derive(Default)]
pub struct Graph {
    pub nodes: Vec<Arc<str>>,
    pub at: Vec<[f32; 2]>,
    pub vel: Vec<[f32; 2]>,
    pub edges: Vec<(u32, u32)>,
    pub deg: Vec<u32>,
    pub heat: f32,
    pub pan: [f32; 2],
    pub zoom: f32,
    pub over: Option<u32>,
    pub hold: Option<u32>,
    pub note: Option<Arc<str>>,
    pub around: bool,
    pub size: [f32; 2],
    pub last: [f32; 2],
}

const MAX: usize = 4000;

impl Graph {
    pub fn build(&mut self, x: &Index) {
        let old: HashMap<Arc<str>, [f32; 2]> = self.nodes.iter().cloned().zip(self.at.iter().copied()).collect();
        let mut pick: Vec<u32> = (0..x.notes.len() as u32).collect();
        if let Some(p) = self.note.as_deref().filter(|_| self.around).and_then(|p| x.ids.get(p)) {
            let mut set: HashSet<u32> = HashSet::from([*p]);
            let n = &x.notes[*p as usize];
            set.extend(n.links.iter().filter_map(|l| if let Some(Hit::Note(i)) = x.resolve(&n.path, l) { Some(i) } else { None }));
            set.extend(x.back[*p as usize].iter().map(|b| b.0));
            pick = set.into_iter().collect();
            pick.sort();
        }
        if pick.len() > MAX {
            pick.sort_by_key(|i| std::cmp::Reverse(x.back[*i as usize].len() + x.notes[*i as usize].links.len()));
            pick.truncate(MAX);
        }
        let map: HashMap<u32, u32> = pick.iter().enumerate().map(|(i, n)| (*n, i as u32)).collect();
        let mut e: HashSet<(u32, u32)> = HashSet::new();
        for (t, bs) in x.back.iter().enumerate() {
            let Some(b) = map.get(&(t as u32)) else { continue };
            for (f, _) in bs {
                if let Some(a) = map.get(f) {
                    e.insert((*a.min(b), *a.max(b)));
                }
            }
        }
        self.edges = e.into_iter().collect();
        self.edges.sort();
        self.deg = vec![0; pick.len()];
        for (a, b) in &self.edges {
            self.deg[*a as usize] += 1;
            self.deg[*b as usize] += 1;
        }
        self.nodes = pick.iter().map(|i| x.notes[*i as usize].path.clone()).collect();
        self.at = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| {
                old.get(n).copied().unwrap_or_else(|| {
                    let (a, r) = (i as f32 * 2.399_963, 26.0 * (i as f32).sqrt());
                    [a.cos() * r, a.sin() * r]
                })
            })
            .collect();
        self.vel = vec![[0.0; 2]; self.nodes.len()];
        self.heat = 1.0;
        self.zoom = if self.zoom == 0.0 { 1.0 } else { self.zoom };
        (0..60).for_each(|_| self.step());
    }

    pub fn step(&mut self) {
        let n = self.at.len();
        if self.heat < 0.02 || n == 0 {
            self.heat = 0.0;
            return;
        }
        const C: f32 = 90.0;
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, p) in self.at.iter().enumerate() {
            cells.entry(((p[0] / C).floor() as i32, (p[1] / C).floor() as i32)).or_default().push(i as u32);
        }
        for i in 0..n {
            let p = self.at[i];
            let c = ((p[0] / C).floor() as i32, (p[1] / C).floor() as i32);
            let mut f = [-p[0] * 0.012, -p[1] * 0.012];
            for x in -1..=1 {
                for y in -1..=1 {
                    for j in cells.get(&(c.0 + x, c.1 + y)).into_iter().flatten().take(48) {
                        if *j as usize == i {
                            continue;
                        }
                        let q = self.at[*j as usize];
                        let d = [p[0] - q[0], p[1] - q[1]];
                        let l = (d[0] * d[0] + d[1] * d[1]).max(16.0);
                        f[0] += d[0] / l * 60.0;
                        f[1] += d[1] / l * 60.0;
                    }
                }
            }
            self.vel[i][0] += f[0];
            self.vel[i][1] += f[1];
        }
        for (a, b) in &self.edges {
            let (a, b) = (*a as usize, *b as usize);
            let d = [self.at[b][0] - self.at[a][0], self.at[b][1] - self.at[a][1]];
            let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1.0);
            let k = (l - 74.0) / l * 0.09;
            let (wa, wb) = (1.0 / (self.deg[a] as f32).sqrt(), 1.0 / (self.deg[b] as f32).sqrt());
            self.vel[a][0] += d[0] * k * wa;
            self.vel[a][1] += d[1] * k * wa;
            self.vel[b][0] -= d[0] * k * wb;
            self.vel[b][1] -= d[1] * k * wb;
        }
        for i in 0..n {
            if self.hold == Some(i as u32) {
                continue;
            }
            self.vel[i][0] *= 0.62;
            self.vel[i][1] *= 0.62;
            self.at[i][0] += self.vel[i][0].clamp(-30.0, 30.0) * self.heat;
            self.at[i][1] += self.vel[i][1].clamp(-30.0, 30.0) * self.heat;
        }
        self.heat *= 0.985;
    }

    pub fn screen(&self, p: [f32; 2]) -> [f32; 2] {
        [p[0] * self.zoom + self.pan[0] + self.size[0] / 2.0, p[1] * self.zoom + self.pan[1] + self.size[1] / 2.0]
    }

    pub fn radius(&self, i: usize) -> f32 {
        (4.0 + (self.deg[i] as f32).sqrt() * 1.7) * self.zoom.clamp(0.6, 1.6)
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<u32> {
        (0..self.at.len()).filter_map(|i| {
            let p = self.screen(self.at[i]);
            let d = (p[0] - x).hypot(p[1] - y);
            (d < self.radius(i) + 5.0).then_some((d, i as u32))
        }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }

    pub fn wheel(&mut self, x: f32, y: f32, by: f32) {
        let z = (self.zoom * by).clamp(0.15, 4.0);
        let k = z / self.zoom;
        let (cx, cy) = (x - self.size[0] / 2.0, y - self.size[1] / 2.0);
        self.pan = [cx - (cx - self.pan[0]) * k, cy - (cy - self.pan[1]) * k];
        self.zoom = z;
    }
}

pub fn claim(taken: &mut Vec<[f32; 4]>, b: [f32; 4]) -> bool {
    let free = !taken.iter().any(|t| b[0] < t[0] + t[2] && t[0] < b[0] + b[2] && b[1] < t[1] + t[3] && t[1] < b[1] + b[3]);
    if free {
        taken.push(b);
    }
    free
}

#[cfg(test)]
mod claim_tests {
    #[test]
    fn a_label_gives_way_to_one_already_placed() {
        let mut taken = Vec::new();
        assert!(super::claim(&mut taken, [0.0, 0.0, 50.0, 15.0]));
        assert!(!super::claim(&mut taken, [40.0, 10.0, 50.0, 15.0]));
        assert!(super::claim(&mut taken, [50.0, 0.0, 50.0, 15.0]));
    }
}
