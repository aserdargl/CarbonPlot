//! Draw a chart that is described in JSON:
//! `chart <font.ttf> <chart.json> <output.png|svg|pdf> [scale]`.
use carbonplot_headless_2d::{encode_png, spec::PageSpec};
use std::{env, error::Error, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let mut next = |what| args.next().ok_or(format!("Provide {what}"));
    let font = fs::read(next("a TTF font path")?)?;
    let page = PageSpec::parse(&fs::read_to_string(next("a JSON path")?)?)?;
    let output = PathBuf::from(next("an output path")?);
    let scale = args.next().map_or(Ok(1.), |v| {
        v.to_string_lossy().parse::<f32>().map_err(Box::new)
    })?;
    let page = page.prepare(&font)?;
    match output.extension().and_then(|e| e.to_str()) {
        Some("svg") => page.write_svg(&mut fs::File::create(output)?)?,
        Some("pdf") => page.write_pdf(&mut fs::File::create(output)?)?,
        _ => {
            let image = page.render(scale)?;
            let density = (3780. * scale).round() as u32;
            let [width, height] = [image.width(), image.height()];
            encode_png(&output, image.data(), width, height, density, true)?;
        }
    }
    Ok(())
}
