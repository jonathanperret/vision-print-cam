//! The commands of the library on their own; the project's tool is `vpc` (../vpc).
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = args.split_first().and_then(|(command, rest)| vpc_usb::run(command, rest));
    std::process::exit(code.unwrap_or_else(|| {
        eprintln!("{}", vpc_usb::USAGE);
        2
    }));
}
