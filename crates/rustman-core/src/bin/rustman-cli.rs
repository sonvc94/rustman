//! Console build of the headless load runner (`rustman-cli run ...`).
//!
//! The desktop binary accepts the same `run` command, but on Windows it is
//! a GUI-subsystem program, so shells do not wait for it; scripts and CI
//! should use this console binary there.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("run") => rustman_core::load::cli::main(&args[1..]),
        _ => {
            print!(
                "{}",
                rustman_core::load::cli::USAGE.replacen("rustman run", "rustman-cli run", 1)
            );
            if args.iter().any(|a| a == "-h" || a == "--help") {
                0
            } else {
                1
            }
        }
    };
    std::process::exit(code);
}
