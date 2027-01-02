use std::io::{Read, Write};
fn main() {
    let mut bytes = Vec::new();
    std::io::stdin().read_to_end(&mut bytes).unwrap();
    std::io::stdout()
        .write_all(&dt_web_local_engine::run_json(&bytes))
        .unwrap();
}
