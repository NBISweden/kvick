use std::ops::Range;

#[derive(Clone, Debug, Default)]
pub struct Sequence {
    pub name: String,
    pub residues: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct Alignment {
    pub sequences: Vec<Sequence>,
}

impl Alignment {
    pub fn ncols(&self) -> usize {
        self.sequences.iter().map(|s| s.residues.len()).max().unwrap_or(0)
    }
    pub fn nrows(&self) -> usize { self.sequences.len() }

    pub fn pad_to_equal_length(&mut self) {
        let n = self.ncols();
        for s in &mut self.sequences {
            if s.residues.len() < n {
                s.residues.resize(n, b'-');
            }
        }
    }

    /// Returns one byte per column: `*` if every sequence has the same
    /// residue at that column (ignoring gaps/missing → not conserved),
    /// else a space.
    pub fn consensus(&self) -> Vec<u8> {
        let n = self.ncols();
        let mut out = vec![b' '; n];
        if self.sequences.is_empty() { return out; }
        for c in 0..n {
            let mut first: Option<u8> = None;
            let mut conserved = true;
            for s in &self.sequences {
                if c >= s.residues.len() { conserved = false; break; }
                let b = s.residues[c].to_ascii_uppercase();
                if matches!(b, b'-' | b'.' | b'?' | b'N' | b'X') {
                    conserved = false; break;
                }
                match first {
                    None => first = Some(b),
                    Some(f) if f == b => {}
                    _ => { conserved = false; break; }
                }
            }
            if conserved && first.is_some() { out[c] = b'*'; }
        }
        out
    }
}

#[derive(Clone, Debug)]
pub struct Selection {
    pub rows: Range<usize>,
    pub cols: Range<usize>,
}

#[derive(Clone, Debug)]
pub enum EditOp {
    InsertGapColumn { col: usize, rows: Range<usize> },
    DeleteColumns   { cols: Range<usize>, rows: Range<usize>, removed: Vec<Vec<u8>> },
    InsertChars     { col: usize, rows: Range<usize> },
    ReorderRows     { perm_inverse: Vec<usize> },
    RenameSequence { row: usize, old_name: String },
}
