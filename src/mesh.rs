pub type V = [f32; 3];
pub fn load(path: &std::path::Path) -> Result<Vec<[V; 3]>, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let mut tris = Vec::new();
    let num = |s: &str| s.parse::<f32>().ok();
    if ext == "obj" {
        let mut vs: Vec<V> = Vec::new();
        for line in String::from_utf8_lossy(&data).lines() {
            let mut it = line.split_whitespace();
            match it.next() {
                Some("v") => { let p: Vec<f32> = it.filter_map(num).collect(); if p.len() >= 3 { vs.push([p[0], p[1], p[2]]); } }
                Some("f") => {
                    let ids: Vec<usize> = it.filter_map(|t| {
                        let i: i64 = t.split('/').next()?.parse().ok()?;
                        let i = if i < 0 { vs.len() as i64 + i } else { i - 1 };
                        (i >= 0 && (i as usize) < vs.len()).then_some(i as usize)
                    }).collect();
                    for k in 1..ids.len().saturating_sub(1) { tris.push([vs[ids[0]], vs[ids[k]], vs[ids[k + 1]]]); }
                }
                _ => {}
            }
        }
    } else {
        let n = if data.len() >= 84 { u32::from_le_bytes([data[80], data[81], data[82], data[83]]) as usize } else { 0 };
        if data.len() >= 84 && data.len() == 84 + n * 50 {
            for r in data[84..].chunks_exact(50) {
                let f = |o: usize| f32::from_le_bytes([r[o], r[o + 1], r[o + 2], r[o + 3]]);
                let v = |o: usize| [f(o), f(o + 4), f(o + 8)];
                tris.push([v(12), v(24), v(36)]);
            }
        } else {
            let text = String::from_utf8_lossy(&data);
            let mut it = text.split_whitespace();
            let mut p = Vec::new();
            while let Some(w) = it.next() {
                if w == "vertex" {
                    let c: Vec<f32> = it.by_ref().take(3).filter_map(num).collect();
                    if c.len() == 3 { p.push([c[0], c[1], c[2]]); }
                }
            }
            for t in p.chunks_exact(3) { tris.push([t[0], t[1], t[2]]); }
        }
    }
    if tris.is_empty() { Err("Tidak ada segitiga di file ini".into()) } else { Ok(tris) }
}

