//! Control-flow graph and natural loop helpers used by loop passes.

mod stops;

use super::{Module, successors};

const NONE: usize = usize::MAX;

/// The blocks reached from the entry, their edges and dominators.
struct Graph {
    /// Per block: its successors, each once.
    succ: Vec<Vec<usize>>,
    /// Per reached block: the reached blocks that branch to it, each once.
    preds: Vec<Vec<usize>>,
    /// Reached blocks in reverse postorder.
    order: Vec<usize>,
    /// Per block: its place in `order` ([`NONE`]: not reached).
    number: Vec<usize>,
    /// Per reached block: its immediate dominator (the entry's is itself).
    idom: Vec<usize>,
}

impl Graph {
    fn of(m: &Module) -> Graph {
        let n = m.blocks.len();
        let succ: Vec<Vec<usize>> = (0..n)
            .map(|b| {
                let mut s: Vec<usize> = Vec::new();
                for &t in successors(m.blocks[b].term).iter() {
                    if !s.contains(&t) {
                        s.push(t);
                    }
                }
                s
            })
            .collect();
        let mut seen = vec![false; n];
        let mut post = Vec::new();
        let mut stack = vec![(0usize, 0usize)];
        seen[0] = true;
        while let Some(top) = stack.last_mut() {
            let (b, k) = *top;
            top.1 += 1;
            match succ[b].get(k) {
                Some(&s) if !seen[s] => {
                    seen[s] = true;
                    stack.push((s, 0));
                }
                Some(_) => {}
                None => {
                    post.push(b);
                    stack.pop();
                }
            }
        }
        post.reverse();
        let order = post;
        let mut number = vec![NONE; n];
        for (k, &b) in order.iter().enumerate() {
            number[b] = k;
        }
        let mut preds = vec![Vec::new(); n];
        for &b in &order {
            for &s in &succ[b] {
                preds[s].push(b);
            }
        }
        // Cooper, Harvey and Kennedy's iteration.
        let mut idom = vec![NONE; n];
        idom[0] = 0;
        let mut changed = true;
        while changed {
            changed = false;
            for &b in &order[1..] {
                let mut new = NONE;
                for &p in &preds[b] {
                    if idom[p] == NONE {
                        continue;
                    }
                    if new == NONE {
                        new = p;
                        continue;
                    }
                    let (mut x, mut y) = (p, new);
                    while x != y {
                        while number[x] > number[y] {
                            x = idom[x];
                        }
                        while number[y] > number[x] {
                            y = idom[y];
                        }
                    }
                    new = x;
                }
                if idom[b] != new {
                    idom[b] = new;
                    changed = true;
                }
            }
        }
        Graph {
            succ,
            preds,
            order,
            number,
            idom,
        }
    }

    fn reached(&self, b: usize) -> bool {
        self.number[b] != NONE
    }

    /// Whether every path from the entry to `b` passes `a`.
    fn dominates(&self, a: usize, mut b: usize) -> bool {
        if !self.reached(a) || !self.reached(b) {
            return false;
        }
        loop {
            if a == b {
                return true;
            }
            if b == 0 {
                return false;
            }
            b = self.idom[b];
        }
    }
}

/// A natural loop.
struct Loop {
    header: usize,
    /// Per block: whether it is in the loop.
    body: Vec<bool>,
    size: usize,
}

/// Every loop of the graph (one per header, its back edges together),
/// innermost first.
fn loops(g: &Graph) -> Vec<Loop> {
    let n = g.succ.len();
    let mut latches: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &b in &g.order {
        for &s in &g.succ[b] {
            if g.dominates(s, b) {
                latches[s].push(b);
            }
        }
    }
    let mut out = Vec::new();
    for &h in &g.order {
        if latches[h].is_empty() {
            continue;
        }
        let mut body = vec![false; n];
        body[h] = true;
        let mut size = 1;
        let mut stack: Vec<usize> = latches[h].clone();
        while let Some(b) = stack.pop() {
            if body[b] {
                continue;
            }
            body[b] = true;
            size += 1;
            stack.extend(g.preds[b].iter().copied());
        }
        out.push(Loop {
            header: h,
            body,
            size,
        });
    }
    out.sort_by_key(|l| (l.size, g.number[l.header]));
    out
}
