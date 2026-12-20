fn main() -> anyhow::Result<()> {
    botui::runtime::run(&std::env::args().skip(1).collect::<Vec<_>>())
}
