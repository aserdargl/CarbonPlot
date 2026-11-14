#![forbid(unsafe_code)]
// The original global executor's API is supplied only in this standalone harness.
// An outer Rayon pool sets the requested worker count; primitive/band ordering
// and original worker_count()*2 selection remain in the hash-pinned oracle.
mod parallel {
    pub fn worker_count() -> usize {
        rayon::current_num_threads()
    }
    pub fn install<F: FnOnce() -> T + Send, T: Send>(f: F) -> T {
        f()
    }
}
#[path = "stage3b_original_units.rs"]
mod original_units;
mod graphcalc_worksheet {
    pub mod units {
        pub(crate) use crate::original_units::temperature_unit_kelvin_affine;
    }
}
#[path = "stage3b_original_axes.rs"]
mod carbon_plot_axes;
#[path = "stage3c1_original_scene.rs"]
mod original;
use carbonplot_core::{executor::Executor, gpu3d, scene3d::Scene3D};
use serde_json::{json, Value};

fn next(s: &mut u64) -> u64 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    *s
}
fn number(s: &mut u64) -> f64 {
    (next(s) % 20001) as f64 / 1000. - 10.
}
fn same_json(a: &str, b: &str) {
    assert_eq!(a.as_bytes(), b.as_bytes());
    fn walk(a: &Value, b: &Value) {
        match (a, b) {
            (Value::Number(a), Value::Number(b)) => {
                assert_eq!(a.as_f64().map(f64::to_bits), b.as_f64().map(f64::to_bits))
            }
            (Value::Array(a), Value::Array(b)) => {
                assert_eq!(a.len(), b.len());
                for (a, b) in a.iter().zip(b) {
                    walk(a, b);
                }
            }
            (Value::Object(a), Value::Object(b)) => {
                for (k, v) in a {
                    walk(v, &b[k]);
                }
            }
            _ => assert_eq!(a, b),
        }
    }
    walk(
        &serde_json::from_str(a).unwrap(),
        &serde_json::from_str(b).unwrap(),
    );
}
fn main() {
    let mut seed = 0x434152424f4e3c01;
    let mut frames = 0;
    let mut picks = 0;
    let mut payloads = 0;
    let mut errors = 0;
    let pools: Vec<_> = [1, 2, 4, 8]
        .into_iter()
        .map(|w| Executor::new(w).unwrap())
        .collect();
    for round in 0..32 {
        let n = if round == 0 {
            80
        } else {
            3 + next(&mut seed) as usize % 10
        };
        let mut matrix = Vec::new();
        for y in 0..n {
            let mut row = Vec::new();
            for x in 0..n {
                row.push(if round % 5 == 0 && (x + y) % 11 == 3 {
                    None
                } else {
                    Some(number(&mut seed))
                });
            }
            matrix.push(row);
        }
        let input=if round==30 {json!({"matrix":[[1,10],[10,100]],"x_labels":["2","1"],"y_labels":["1","2"],"log_axes":[false,false,true]})}
        else if round==31 {json!({"series":[{"id":"log","points":[[1,1,10],[0,2,20],[100,3,30]]}],"mode":"lines","log_axes":[true,false,false]})}
        else if round%2==0{json!({"matrix":matrix,"labels":["X ε","Y","Z σ"]})}else{
            let mut points=Vec::new();for i in 0..n*3{points.push(if i%7==2{None}else{Some([if round%3==0{1e12+i as f64*0.25}else{number(&mut seed)},number(&mut seed),number(&mut seed)])});}
            json!({"series":[{"id":"a","name":"Measured","points":points},{"id":"b","points":[[0,0,1],[1,1,2]]}],"mode":"line_points"})
        }.to_string();
        let camera=json!({"yaw":number(&mut seed)*15.,"pitch":number(&mut seed)*7.,"projection":if round%3==0{"perspective"}else{"orthographic"},"equal_scale":round%4==0,"pan":[number(&mut seed)*0.01,number(&mut seed)*0.01]}).to_string();
        let mut baseline = None;
        for executor in &pools {
            executor.install(||{
                let mut old=original::Scene3D::from_json(&input).unwrap();
                let mut new=Scene3D::with_executor(&input,executor.clone()).unwrap();
                same_json(&old.statistics_json(),&new.statistics_json());same_json(&old.camera_json(),&new.camera_json());
                let mut outputs=Vec::new();
                for mode in ["surface","surface_wire","wireframe","hidden_line","points","lines","line_points"] {
                    let style=json!({"mode":mode,"smooth":round%3!=1,"minor_grid":true,"grid":round%4!=1,"palette":[[0,10,200],[200,30,0]],"grid_config":if round%3==0{json!({"grid_x_count":5,"grid_y_count":6})}else{Value::Null}}).to_string();
                    let a=old.frame_json(&camera,211,157,&style,true).unwrap();let b=new.frame_json(&camera,211,157,&style,true).unwrap();same_json(&a,&b);outputs.extend(a.as_bytes());frames+=1;
                    let pixels=old.raster_frame().unwrap();assert_eq!(pixels,new.raster_frame().unwrap());outputs.extend(&pixels);
                    let packet:Value=serde_json::from_str(&a).unwrap();
                    for sample in packet["samples"].as_array().unwrap().iter().take(8){let x=sample["point"][0].as_f64().unwrap();let y=sample["point"][1].as_f64().unwrap();for radius in [0.,10.] {same_json(&old.pick_json(x,y,radius).unwrap(),&new.pick_json(x,y,radius).unwrap());picks+=1;}}
                    if let Some(face)=packet["triangles"].as_array().unwrap().first(){let xy:[f64;2]=std::array::from_fn(|a|face["points"].as_array().unwrap().iter().map(|v|v[a].as_f64().unwrap()).sum::<f64>()/3.);same_json(&old.pick_json(xy[0],xy[1],0.).unwrap(),&new.pick_json(xy[0],xy[1],0.).unwrap());picks+=1;}
                    let (a,bytes)=original::gpu3d::payload(&old,&style).unwrap();let (b,new_bytes)=gpu3d::payload(&new,&style).unwrap();same_json(&a,&b);assert_eq!(bytes,new_bytes);outputs.extend(a.as_bytes());outputs.extend(bytes);payloads+=1;
                    // Preserve CPU pattern/opacity/marker arithmetic as well as GPU material.
                    let mut patterned:Value=serde_json::from_str(&style).unwrap();patterned["dashes"]=json!([[6.,4.]]);patterned["pattern_colors"]=json!([[[255,0,0,128],[0,0,255,255]]]);patterned["shapes"]=json!(["triangle"]);
                    let patterned=patterned.to_string();same_json(&old.frame_json(&camera,211,157,&patterned,false).unwrap(),&new.frame_json(&camera,211,157,&patterned,false).unwrap());assert_eq!(old.raster_frame().unwrap(),new.raster_frame().unwrap());frames+=1;
                    assert_eq!(original::gpu3d::payload(&old,&patterned),gpu3d::payload(&new,&patterned));errors+=1;
                }
                // Retained transitions, labels, navigation, atomic failed updates and cache.
                for action in ["orbit","pan","zoom","fit","home","front","back","top","right","isometric"]{same_json(&old.navigate_json(action,0.1,0.2).unwrap(),&new.navigate_json(action,0.1,0.2).unwrap());}
                old.labels_json(r#"["A","B","C"]"#).unwrap();new.labels_json(r#"["A","B","C"]"#).unwrap();assert_eq!(old.depth_ready(),new.depth_ready());
                for c in [r#"{"zoom":-1}"#,r#"{"typo":1}"#,"["]{assert_eq!(old.gpu_camera_json(c),new.gpu_camera_json(c));errors+=1;}
                if let Some(ref b)=baseline{assert_eq!(&outputs,b,"worker parity round={round}");}else{baseline=Some(outputs);}
            });
        }
    }
    for input in [
        "{",
        r#"{"matrix":[[1]]}"#,
        r#"{"series":[]}"#,
        r#"{"mode":"bad"}"#,
        r#"{"series":[{"points":[[0,0,0]]}],"log_axes":[true,false,false]}"#,
    ] {
        assert_eq!(
            original::Scene3D::from_json(input).err(),
            Scene3D::from_json(input).err()
        );
        errors += 1;
    }
    for state in [
        json!({"camera":{},"material":"surface","lighting":true}),
        json!({"camera":{"zoom":-1},"lighting":false}),
        json!({"camera":{},"material":"bad","lighting":true}),
    ] {
        assert_eq!(
            original::validate_view(state.clone()),
            carbonplot_core::scene3d::validate_view(state)
        );
    }
    for dims in [
        [960., 600., 1., 4.],
        [12000., 9000., 3., 4.],
        [0., 600., 1., 1.],
        [1., 1., f64::NAN, 1.],
    ] {
        assert_eq!(
            original::raster_plan(dims[0], dims[1], dims[2], dims[3], true, false),
            carbonplot_core::scene3d::raster_plan(dims[0], dims[1], dims[2], dims[3], true, false)
        );
    }
    println!("PASS: seed=0x434152424f4e3c01; workers=1/2/4/8; 32 scenes; {frames} frames+RGBA; {picks} picks; {payloads} GPU metadata+payloads; {errors} errors; zero f64-bit/JSON-string/RGBA/payload mismatches");
}
