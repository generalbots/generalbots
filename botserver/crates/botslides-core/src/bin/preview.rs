//! Native parity probe; accepts the exact JSON envelope used by the worker.
use std::io::{Read, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = Vec::new();
    std::io::stdin()
        .take(botslides_core::MAX_MESSAGE_BYTES as u64 + 1)
        .read_to_end(&mut input)?;
    let output = botslides_core::process(&input).map_err(std::io::Error::other)?;
    std::io::stdout().write_all(&output)?;
    Ok(())
}
