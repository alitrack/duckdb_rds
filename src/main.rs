use std::{env, fs, io::Write};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [input, output] = args.as_slice() else {
        return Err("usage: duckdb_rds input.rds new.rds".into());
    };
    let object = rds2rust::read_rds(&fs::read(input)?)?.object;
    let bytes = rds2rust::write_rds(&object)?;
    let check = rds2rust::read_rds(&bytes)?.object;
    if object.variant_name() != check.variant_name() {
        return Err("root type changed".into());
    }
    let parent = std::path::Path::new(output)
        .parent()
        .ok_or("invalid output")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(&bytes)?;
    temp.persist_noclobber(output)?;
    Ok(())
}
