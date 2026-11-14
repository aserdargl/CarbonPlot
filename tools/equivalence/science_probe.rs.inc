// Harness only, identical observer in original and flattened production copy.
// Raw values are observed before serde turns nonfinite numbers into null.
pub fn raw_probe(xs: &[f64], ys: &[f64], request: &Value) -> Vec<u64> {
    let mut out = Vec::new();
    for n in [0, 1, 16, 56] {
        for p in pchip_eval(xs, ys, n) { out.extend(p); }
    }
    for df in [0, 1, 2, 29, 30, 31, 100, 10000] { out.push(student_t_95(df)); }
    let (r2, rmse) = r2_and_rmse(ys, ys);
    out.extend([r2, rmse]);
    out.push(sum_slice(ys));
    if !xs.is_empty() && xs.len() == ys.len() {
        if let Some((a,b))=solve_exp_normalized(xs,ys) { out.extend([a,b]); }
    }
    let raw=parse_raw_series(request);
    for mode in ["sd", "se", "ci95"] {
        let (series,_,_,_)=aggregate_replicates(&raw,mode,true,&HashSet::new(),false);
        for s in series { for p in s.points { out.extend([p.x,p.y,p.raw_y,p.share_pct]); } }
    }
    if let Some((rl,cl,raw,_))=parse_heatmap_grid(request) {
        if let Some(m)=fill_missing_matrix(&raw,rl.len(),cl.len()) {
            for row in &m { out.extend(row); }
            for u in [0.0,0.1,0.5,0.9,1.0] {
                for v in [0.0,0.2,0.5,0.8,1.0] {out.push(sample_bicubic_clamped(&m,u,v));}
            }
        }
    }
    out.into_iter().map(f64::to_bits).collect()
}
