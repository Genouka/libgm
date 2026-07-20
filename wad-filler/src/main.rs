// SPDX-License-Identifier: GPL-3.0-only
//! CLI entry point for wad-filler.

mod ast;
mod codegen;
mod filler;
mod lexer;
mod parser;

use std::path::PathBuf;

use libgm::prelude::*;

/// CLI argument structure.
struct Args {
    data_win: PathBuf,
    gml_dir: PathBuf,
    output: PathBuf,
}

fn parse_args() -> Result<Args> {
    let mut args = std::env::args().skip(1);
    let data_win = args
        .next()
        .ok_or("Missing argument: path to YYC data.win")?;
    let mut gml_dir = None;
    let mut output = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--gml-dir" => {
                gml_dir = Some(
                    args.next()
                        .ok_or("Missing argument: --gml-dir <path>")?,
                );
            }
            "--output" => {
                output = Some(
                    args.next()
                        .ok_or("Missing argument: --output <path>")?,
                );
            }
            other => {
                return Err(err!("Unknown argument: {other}"));
            }
        }
    }

    Ok(Args {
        data_win: PathBuf::from(data_win),
        gml_dir: PathBuf::from(
            gml_dir.ok_or("Missing required argument: --gml-dir <path>")?,
        ),
        output: PathBuf::from(
            output.ok_or("Missing required argument: --output <path>")?,
        ),
    })
}

fn main() -> Result<()> {
    env_logger::init();

    let args = parse_args().ctx("parsing command-line arguments")?;

    // Validate inputs
    if !args.data_win.exists() {
        bail!(
            "Input data.win does not exist: {}",
            args.data_win.display()
        );
    }
    if !args.gml_dir.exists() {
        bail!("GML directory does not exist: {}", args.gml_dir.display());
    }

    log::info!("wad-filler: YYC → VM data.win converter");
    log::info!("  Input:    {}", args.data_win.display());
    log::info!("  GML dir:  {}", args.gml_dir.display());
    log::info!("  Output:   {}", args.output.display());

    filler::fill_wad(&args.data_win, &args.gml_dir, &args.output)
        .ctx("filling WAD with compiled GML bytecode")
}
