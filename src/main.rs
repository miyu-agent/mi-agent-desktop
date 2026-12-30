mod acp;
mod flow;
mod look;
mod md;
mod page;
mod rich;
mod signs;
mod talk;
fn main() { if std::env::args().nth(1).as_deref() == Some("--settings") { print!("{}", look::reference()); } }
