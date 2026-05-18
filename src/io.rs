use crate::model::{Alignment, Sequence};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileFormat { Fasta, Phylip, Nexus, Clustal, Msf, Mase }

pub fn detect_format(path: &Path) -> FileFormat {
    if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
        match ext.to_ascii_lowercase().as_str() {
            "nex"|"nexus"|"nxs" => return FileFormat::Nexus,
            "phy"|"phylip"      => return FileFormat::Phylip,
            "msf"               => return FileFormat::Msf,
            "mase"              => return FileFormat::Mase,
            "clw"|"clustal"     => return FileFormat::Clustal,
            "fa"|"fasta"|"fna"|"faa" => return FileFormat::Fasta,
            _ => {}
        }
    }
    if let Ok(s) = fs::read_to_string(path) {
        let head = s.trim_start();
        let head_l = head.to_ascii_lowercase();
        if head_l.starts_with("#nexus")        { return FileFormat::Nexus; }
        if head_l.starts_with("clustal")       { return FileFormat::Clustal; }
        if head_l.starts_with("pileup") || s.contains("MSF:") { return FileFormat::Msf; }
        if head.starts_with(';')               { return FileFormat::Mase; }
        if head.starts_with('>')               { return FileFormat::Fasta; }
        if let Some(first) = head.lines().next() {
            let mut it = first.split_whitespace();
            if it.next().and_then(|s| s.parse::<usize>().ok()).is_some()
               && it.next().and_then(|s| s.parse::<usize>().ok()).is_some()
            {
                return FileFormat::Phylip;
            }
        }
    }
    FileFormat::Fasta
}

pub fn read_alignment(path: &PathBuf) -> anyhow::Result<(Alignment, FileFormat)> {
    let fmt = detect_format(path);
    let aln = match fmt {
        FileFormat::Fasta   => read_fasta(path)?,
        FileFormat::Phylip  => read_phylip(path)?,
        FileFormat::Nexus   => read_nexus(path)?,
        FileFormat::Clustal => read_clustal(path)?,
        FileFormat::Msf     => read_msf(path)?,
        FileFormat::Mase    => read_mase(path)?,
    };
    Ok((aln, fmt))
}

pub fn write_alignment(path: &PathBuf, aln: &Alignment) -> anyhow::Result<FileFormat> {
    let fmt = detect_format(path);
    match fmt {
        FileFormat::Fasta   => write_fasta(path, aln)?,
        FileFormat::Phylip  => write_phylip(path, aln)?,
        FileFormat::Nexus   => write_nexus(path, aln)?,
        FileFormat::Clustal => write_clustal(path, aln)?,
        FileFormat::Msf     => write_msf(path, aln)?,
        FileFormat::Mase    => write_mase(path, aln)?,
    }
    Ok(fmt)
}

// ────────── FASTA ──────────

fn read_fasta(path: &PathBuf) -> anyhow::Result<Alignment> {
    let text = fs::read_to_string(path)?;
    let mut aln = Alignment::default();
    let mut cur: Option<Sequence> = None;
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        if line.is_empty() { continue; }
        if let Some(rest) = line.strip_prefix('>') {
            if let Some(s) = cur.take() { aln.sequences.push(s); }
            let name = rest.split_whitespace().next().unwrap_or("").to_string();
            cur = Some(Sequence { name, residues: Vec::new() });
        } else if let Some(s) = cur.as_mut() {
            for b in line.bytes() {
                if !b.is_ascii_whitespace() { s.residues.push(b); }
            }
        }
    }
    if let Some(s) = cur.take() { aln.sequences.push(s); }
    aln.pad_to_equal_length();
    Ok(aln)
}

fn write_fasta(path: &PathBuf, aln: &Alignment) -> anyhow::Result<()> {
    use std::io::Write;
    let mut f = fs::File::create(path)?;
    for s in &aln.sequences {
        writeln!(f, ">{}", s.name)?;
        for chunk in s.residues.chunks(60) {
            f.write_all(chunk)?;
            writeln!(f)?;
        }
    }
    Ok(())
}

// ────────── PHYLIP ──────────

fn read_phylip(path: &PathBuf) -> anyhow::Result<Alignment> {
    let text = fs::read_to_string(path)?;
    let raw: Vec<&str> = text.lines().map(|l| l.trim_end_matches('\r')).collect();
    let mut i = 0;
    while i < raw.len() && raw[i].trim().is_empty() { i += 1; }
    if i >= raw.len() { anyhow::bail!("Empty PHYLIP file"); }
    let header = raw[i]; i += 1;
    let mut hp = header.split_whitespace();
    let ntax: usize = hp.next().and_then(|s| s.parse().ok())
        .ok_or_else(|| anyhow::anyhow!("Bad PHYLIP header"))?;
    let nchar: usize = hp.next().and_then(|s| s.parse().ok())
        .ok_or_else(|| anyhow::anyhow!("Bad PHYLIP header"))?;

    let mut seqs: Vec<Sequence> = Vec::with_capacity(ntax);
    let mut taken = 0;
    while taken < ntax && i < raw.len() {
        let line = raw[i]; i += 1;
        if line.trim().is_empty() { continue; }
        let (name, rest) = split_phylip_name(line);
        let mut residues = Vec::new();
        for b in rest.bytes() {
            if !b.is_ascii_whitespace() && !b.is_ascii_digit() { residues.push(b); }
        }
        seqs.push(Sequence { name, residues });
        taken += 1;
    }
    if seqs.len() != ntax {
        anyhow::bail!("PHYLIP: expected {ntax} sequences, found {}", seqs.len());
    }

    if seqs.iter().all(|s| s.residues.len() >= nchar) {
        for s in &mut seqs { s.residues.truncate(nchar); }
        let mut a = Alignment { sequences: seqs };
        a.pad_to_equal_length();
        return Ok(a);
    }

    let first_len = seqs[0].residues.len();
    let uniform = seqs.iter().all(|s| s.residues.len() == first_len);

    if uniform {
        let known: std::collections::HashSet<String> =
            seqs.iter().map(|s| s.name.clone()).collect();
        let mut row = 0;
        while i < raw.len() && seqs.iter().any(|s| s.residues.len() < nchar) {
            let line = raw[i]; i += 1;
            if line.trim().is_empty() { row = 0; continue; }

            let mut payload: &str = line;
            let trimmed = line.trim_start();
            if let Some(first_tok) = trimmed.split_whitespace().next() {
                if known.contains(first_tok) {
                    if let Some(idx) = seqs.iter().position(|s| s.name == first_tok) {
                        row = idx;
                    }
                    let off = (trimmed.as_ptr() as usize) - (line.as_ptr() as usize);
                    payload = &line[off + first_tok.len()..];
                }
            }
            for b in payload.bytes() {
                if !b.is_ascii_whitespace() && !b.is_ascii_digit() {
                    seqs[row].residues.push(b);
                }
            }
            row = (row + 1) % ntax;
        }
    } else {
        let mut row = 0;
        while row < ntax && i < raw.len() {
            while seqs[row].residues.len() < nchar && i < raw.len() {
                let line = raw[i]; i += 1;
                if line.trim().is_empty() { continue; }
                for b in line.bytes() {
                    if !b.is_ascii_whitespace() && !b.is_ascii_digit() {
                        seqs[row].residues.push(b);
                    }
                }
            }
            row += 1;
        }
    }
    for s in &mut seqs { s.residues.truncate(nchar); }
    let mut aln = Alignment { sequences: seqs };
    aln.pad_to_equal_length();
    Ok(aln)
}

fn split_phylip_name(line: &str) -> (String, &str) {
    if let Some(ws) = line.find(char::is_whitespace) {
        (line[..ws].to_string(), &line[ws..])
    } else if line.len() >= 10 {
        (line[..10].to_string(), &line[10..])
    } else {
        (line.to_string(), "")
    }
}

fn write_phylip(path: &PathBuf, aln: &Alignment) -> anyhow::Result<()> {
    use std::io::Write;
    let mut f = fs::File::create(path)?;
    writeln!(f, "{} {}", aln.nrows(), aln.ncols())?;
    for s in &aln.sequences {
        let safe: String = s.name.chars()
            .map(|c| if c.is_whitespace() { '_' } else { c }).collect();
        f.write_all(safe.as_bytes())?;
        f.write_all(b" ")?;
        f.write_all(&s.residues)?;
        writeln!(f)?;
    }
    Ok(())
}

// ────────── NEXUS ──────────

fn read_nexus(path: &PathBuf) -> anyhow::Result<Alignment> {
    let text = fs::read_to_string(path)?;
    let cleaned = strip_nexus_comments(&text);
    let lower = cleaned.to_ascii_lowercase();
    let start = match (lower.find("begin data"), lower.find("begin characters")) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None)    => Some(a),
        (None, Some(b))    => Some(b),
        (None, None)       => None,
    }.ok_or_else(|| anyhow::anyhow!("No DATA/CHARACTERS block"))?;
    let after = &cleaned[start..];
    let after_lower = &lower[start..];
    let end = after_lower.find("end;").ok_or_else(|| anyhow::anyhow!("No END;"))?;
    let block = &after[..end];

    let gap_char = nexus_kv(block, "gap").and_then(|s| s.chars().next()).unwrap_or('-');
    let match_char = nexus_kv(block, "matchchar").and_then(|s| s.chars().next());
    let block_l = block.to_ascii_lowercase();
    let mat_idx = block_l.find("matrix").ok_or_else(|| anyhow::anyhow!("No MATRIX"))?;
    let after_matrix = &block[mat_idx + "matrix".len()..];
    let mat_end = after_matrix.find(';').ok_or_else(|| anyhow::anyhow!("Unterminated MATRIX"))?;
    let matrix = &after_matrix[..mat_end];

    let mut order: Vec<String> = Vec::new();
    let mut seqs: Vec<Sequence> = Vec::new();
    for raw_line in matrix.lines() {
        let line = raw_line.trim();
        if line.is_empty() { continue; }
        let (name, rest) = parse_nexus_token(line);
        if name.is_empty() { continue; }
        let mut residues = Vec::new();
        for b in rest.bytes() { if !b.is_ascii_whitespace() { residues.push(b); } }
        if let Some(i) = order.iter().position(|n| n == &name) {
            seqs[i].residues.extend(residues);
        } else {
            order.push(name.clone());
            seqs.push(Sequence { name, residues });
        }
    }
    if let Some(mc) = match_char {
        let mc_b = mc as u8;
        if !seqs.is_empty() {
            let templ = seqs[0].residues.clone();
            for s in seqs.iter_mut().skip(1) {
                for (i, b) in s.residues.iter_mut().enumerate() {
                    if *b == mc_b && i < templ.len() { *b = templ[i]; }
                }
            }
        }
    }
    if gap_char != '-' {
        let g = gap_char as u8;
        for s in &mut seqs { for b in &mut s.residues { if *b == g { *b = b'-'; } } }
    }
    let mut aln = Alignment { sequences: seqs };
    aln.pad_to_equal_length();
    Ok(aln)
}

fn strip_nexus_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0i32;
    for c in s.chars() {
        match c {
            '[' => depth += 1,
            ']' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

fn nexus_kv(block: &str, key: &str) -> Option<String> {
    let lower = block.to_ascii_lowercase();
    let key_l = key.to_ascii_lowercase();
    let mut from = 0;
    while let Some(rel) = lower[from..].find(&key_l) {
        let abs = from + rel;
        let after = block[abs + key.len()..].trim_start();
        if let Some(rest) = after.strip_prefix('=') {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('\'') {
                if let Some(e) = rest.find('\'') { return Some(rest[..e].to_string()); }
            } else if let Some(rest) = rest.strip_prefix('"') {
                if let Some(e) = rest.find('"') { return Some(rest[..e].to_string()); }
            } else {
                let e = rest.find(|c: char| c.is_whitespace() || c == ';').unwrap_or(rest.len());
                return Some(rest[..e].to_string());
            }
        }
        from = abs + key.len();
    }
    None
}

fn parse_nexus_token(line: &str) -> (String, &str) {
    let s = line.trim_start();
    if let Some(rest) = s.strip_prefix('\'') {
        if let Some(e) = rest.find('\'') {
            return (rest[..e].to_string(), &rest[e + 1..]);
        }
    }
    if let Some(pos) = s.find(char::is_whitespace) { (s[..pos].to_string(), &s[pos..]) }
    else { (s.to_string(), "") }
}

fn write_nexus(path: &PathBuf, aln: &Alignment) -> anyhow::Result<()> {
    use std::io::Write;
    let mut f = fs::File::create(path)?;
    let dt = guess_datatype(aln);
    writeln!(f, "#NEXUS\n\nBEGIN DATA;")?;
    writeln!(f, "  DIMENSIONS NTAX={} NCHAR={};", aln.nrows(), aln.ncols())?;
    writeln!(f, "  FORMAT DATATYPE={} MISSING=? GAP=-;", dt)?;
    writeln!(f, "  MATRIX")?;
    let mx = aln.sequences.iter().map(|s| s.name.len()).max().unwrap_or(0);
    for s in &aln.sequences {
        let nm = if s.name.contains(char::is_whitespace) {
            format!("'{}'", s.name.replace('\'', "''"))
        } else { s.name.clone() };
        write!(f, "    {:width$}  ", nm, width = mx)?;
        f.write_all(&s.residues)?;
        writeln!(f)?;
    }
    writeln!(f, "  ;\nEND;")?;
    Ok(())
}

fn guess_datatype(aln: &Alignment) -> &'static str {
    let mut acgtu = 0usize;
    let mut total = 0usize;
    for s in &aln.sequences {
        for &b in &s.residues {
            let u = b.to_ascii_uppercase();
            if matches!(u, b'-'|b'.'|b'?'|b'N'|b'X') { continue; }
            total += 1;
            if matches!(u, b'A'|b'C'|b'G'|b'T'|b'U') { acgtu += 1; }
        }
    }
    if total > 0 && acgtu as f32 / total as f32 > 0.9 { "DNA" } else { "PROTEIN" }
}

// ────────── CLUSTAL ──────────

fn read_clustal(path: &PathBuf) -> anyhow::Result<Alignment> {
    let text = fs::read_to_string(path)?;
    let mut lines = text.lines();
    let header = lines.next().unwrap_or("");
    if !header.to_ascii_uppercase().contains("CLUSTAL") {
        anyhow::bail!("Not a CLUSTAL file (missing header)");
    }
    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, Vec<u8>> = HashMap::new();
    for line in lines {
        let line = line.trim_end_matches('\r');
        if line.is_empty() { continue; }
        if line.chars().all(|c| matches!(c, ' '|'*'|':'|'.'|'\t')) { continue; }
        let mut parts = line.split_whitespace();
        let name = match parts.next() { Some(n) => n.to_string(), None => continue };
        let seq = match parts.next() { Some(s) => s, None => continue };
        if !map.contains_key(&name) { order.push(name.clone()); }
        let entry = map.entry(name).or_default();
        for b in seq.bytes() {
            if !b.is_ascii_whitespace() && !b.is_ascii_digit() { entry.push(b); }
        }
    }
    let mut aln = Alignment::default();
    for name in order {
        let residues = map.remove(&name).unwrap_or_default();
        aln.sequences.push(Sequence { name, residues });
    }
    aln.pad_to_equal_length();
    Ok(aln)
}

fn write_clustal(path: &PathBuf, aln: &Alignment) -> anyhow::Result<()> {
    use std::io::Write;
    let mut f = fs::File::create(path)?;
    writeln!(f, "CLUSTAL W (1.83) multiple sequence alignment\n\n")?;
    let mx = aln.sequences.iter().map(|s| s.name.len()).max().unwrap_or(0).max(10);
    let n = aln.ncols();
    let mut start = 0;
    while start < n {
        let end = (start + 60).min(n);
        for s in &aln.sequences {
            let stop = end.min(s.residues.len());
            let slice = if start < stop { &s.residues[start..stop] } else { &[][..] };
            writeln!(f, "{:width$}  {}", s.name,
                std::str::from_utf8(slice).unwrap_or(""), width = mx)?;
        }
        writeln!(f, "{:width$}  ", "", width = mx)?;
        writeln!(f)?;
        start = end;
    }
    Ok(())
}

// ────────── MSF / GCG ──────────

fn read_msf(path: &PathBuf) -> anyhow::Result<Alignment> {
    let text = fs::read_to_string(path)?;
    let lines: Vec<&str> = text.lines().collect();
    let sep = lines.iter().position(|l| l.trim() == "//")
        .ok_or_else(|| anyhow::anyhow!("MSF: missing '//' separator"))?;
    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, Vec<u8>> = HashMap::new();
    for line in &lines[sep + 1..] {
        let line = line.trim_end_matches('\r').trim();
        if line.is_empty() { continue; }
        if line.chars().all(|c| c.is_ascii_digit() || c.is_whitespace()) { continue; }
        let mut parts = line.split_whitespace();
        let name = match parts.next() { Some(n) => n.to_string(), None => continue };
        if !map.contains_key(&name) { order.push(name.clone()); }
        let entry = map.entry(name).or_default();
        for chunk in parts {
            for b in chunk.bytes() {
                if b.is_ascii_whitespace() || b.is_ascii_digit() { continue; }
                let b = if b == b'.' || b == b'~' { b'-' } else { b };
                entry.push(b);
            }
        }
    }
    let mut aln = Alignment::default();
    for name in order {
        let residues = map.remove(&name).unwrap_or_default();
        aln.sequences.push(Sequence { name, residues });
    }
    aln.pad_to_equal_length();
    Ok(aln)
}

fn write_msf(path: &PathBuf, aln: &Alignment) -> anyhow::Result<()> {
    use std::io::Write;
    let mut f = fs::File::create(path)?;
    let n = aln.ncols();
    let t = if guess_datatype(aln) == "DNA" { "N" } else { "P" };
    writeln!(f, "PileUp\n")?;
    writeln!(f, "  MSF: {}  Type: {}  Check: 0  ..\n", n, t)?;
    for s in &aln.sequences {
        writeln!(f, " Name: {}  Len: {}  Check: 0  Weight: 1.00",
            s.name, s.residues.len())?;
    }
    writeln!(f, "\n//\n")?;
    let mx = aln.sequences.iter().map(|s| s.name.len()).max().unwrap_or(0).max(10);
    let mut start = 0;
    while start < n {
        let end = (start + 50).min(n);
        writeln!(f, "{:width$}  {:>5}", "", end, width = mx)?;
        for s in &aln.sequences {
            let stop = end.min(s.residues.len());
            let slice = if start < stop { &s.residues[start..stop] } else { &[][..] };
            let mut out = String::new();
            for (i, b) in slice.iter().enumerate() {
                if i > 0 && i % 10 == 0 { out.push(' '); }
                out.push(if *b == b'-' { '.' } else { *b as char });
            }
            writeln!(f, "{:width$}  {}", s.name, out, width = mx)?;
        }
        writeln!(f)?;
        start = end;
    }
    Ok(())
}

// ────────── MASE ──────────

fn read_mase(path: &PathBuf) -> anyhow::Result<Alignment> {
    let text = fs::read_to_string(path)?;
    let lines: Vec<&str> = text.lines().collect();
    let mut aln = Alignment::default();
    let mut i = 0;
    while i < lines.len() {
        while i < lines.len() && lines[i].starts_with(';') { i += 1; }
        if i >= lines.len() { break; }
        let name = lines[i].trim_end_matches('\r').trim().to_string();
        i += 1;
        let mut residues = Vec::new();
        while i < lines.len() && !lines[i].starts_with(';') {
            for b in lines[i].bytes() {
                if !b.is_ascii_whitespace() { residues.push(b); }
            }
            i += 1;
        }
        if !name.is_empty() { aln.sequences.push(Sequence { name, residues }); }
    }
    aln.pad_to_equal_length();
    Ok(aln)
}

fn write_mase(path: &PathBuf, aln: &Alignment) -> anyhow::Result<()> {
    use std::io::Write;
    let mut f = fs::File::create(path)?;
    writeln!(f, ";;Saved by alnview")?;
    for s in &aln.sequences {
        writeln!(f, ";")?;
        writeln!(f, "{}", s.name)?;
        for chunk in s.residues.chunks(60) {
            f.write_all(chunk)?;
            writeln!(f)?;
        }
    }
    Ok(())
}
